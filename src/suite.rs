//! Apps de escritorio de la suite Iurefficient: IureDav (archivos), IureOCR (PDF),
//! IureTranscribe (grabar y transcribir) e IureEditor (abrir documentos).
//!
//! Dos vías:
//! - MCP por stdio (`<app> --mcp`): trabajo en segundo plano, sin ventana. El proceso se
//!   conserva para no recargar modelos en cada llamada.
//! - Ventana abierta: enlaces propios de cada app (`iuretranscribe://record/start`…), que le
//!   llegan a la instancia ya abierta.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use iurefficient_connect::apps::{self, AppId};
use serde_json::{Value, json};

// ── cliente MCP por stdio ────────────────────────────────────────────────────

struct ClienteMcp {
    hijo: Child,
    entrada: ChildStdin,
    salida: BufReader<ChildStdout>,
    siguiente: u64,
}

impl ClienteMcp {
    fn arrancar(bin: &Path, nombre: &str) -> Result<Self> {
        let mut cmd = Command::new(bin);
        cmd.arg("--mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // si IureVoz muere, el servidor también
        let mut hijo = crate::procesos::lanzar(cmd).with_context(|| format!("no pude arrancar {nombre} --mcp"))?;
        let entrada = hijo.stdin.take().unwrap();
        let salida = BufReader::new(hijo.stdout.take().unwrap());
        let mut c = Self { hijo, entrada, salida, siguiente: 1 };
        c.pedir(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "iurevoz", "version": env!("CARGO_PKG_VERSION")}}),
            Duration::from_secs(30),
        )?;
        c.notificar("notifications/initialized")?;
        Ok(c)
    }

    fn notificar(&mut self, metodo: &str) -> Result<()> {
        writeln!(self.entrada, "{}", json!({"jsonrpc": "2.0", "method": metodo}))?;
        self.entrada.flush()?;
        Ok(())
    }

    /// Envía una petición y espera su respuesta (las notificaciones de progreso se ignoran).
    fn pedir(&mut self, metodo: &str, params: Value, espera: Duration) -> Result<Value> {
        let id = self.siguiente;
        self.siguiente += 1;
        writeln!(self.entrada, "{}", json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": params}))?;
        self.entrada.flush()?;
        let t = Instant::now();
        let mut linea = String::new();
        loop {
            linea.clear();
            if self.salida.read_line(&mut linea)? == 0 {
                bail!("el servidor MCP terminó");
            }
            let Ok(v) = serde_json::from_str::<Value>(&linea) else { continue };
            if v.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(e) = v.get("error") {
                    bail!("{}", e["message"].as_str().unwrap_or("error del servidor MCP"));
                }
                return Ok(v["result"].clone());
            }
            if t.elapsed() > espera {
                bail!("el servidor MCP no respondió a tiempo");
            }
        }
    }

    /// Llama una herramienta y devuelve su contenido de texto (como JSON si lo es).
    fn llamar(&mut self, nombre: &str, args: Value, espera: Duration) -> Result<Value> {
        let r = self.pedir("tools/call", json!({"name": nombre, "arguments": args}), espera)?;
        let texto: String = r["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if r["isError"].as_bool() == Some(true) {
            bail!("{}", texto);
        }
        Ok(serde_json::from_str(&texto).unwrap_or(Value::String(texto)))
    }
}

static CLIENTES: Mutex<Option<HashMap<&'static str, ClienteMcp>>> = Mutex::new(None);

fn clave(app: AppId) -> &'static str {
    match app {
        AppId::Transcribe => "transcribe",
        AppId::Ocr => "ocr",
        AppId::Editor => "editor",
        AppId::Dav => "dav",
    }
}

/// Llama una herramienta MCP de una app de la suite, arrancando su servidor si hace falta.
fn mcp(app: AppId, herramienta: &str, args: Value, espera: Duration) -> Result<Value> {
    let def = apps::def(app);
    mcp_de(clave(app), def.name, || apps::locate(def).with_context(|| format!("{} no está instalada", def.name)), |c| {
        c.llamar(herramienta, args, espera)
    })
}

/// Igual que `mcp`, para un programa que connect no conoce (p. ej. IureDesk): `k` identifica el
/// proceso que se conserva y `bin` lo localiza solo si hay que arrancarlo.
pub fn mcp_programa(k: &'static str, nombre: &str, bin: impl FnOnce() -> Result<PathBuf>, herramienta: &str, args: Value, espera: Duration) -> Result<Value> {
    mcp_de(k, nombre, bin, |c| c.llamar(herramienta, args, espera))
}

/// Las herramientas que anuncia el servidor (`tools/list`).
pub fn mcp_herramientas(k: &'static str, nombre: &str, bin: impl FnOnce() -> Result<PathBuf>) -> Result<Value> {
    mcp_de(k, nombre, bin, |c| Ok(c.pedir("tools/list", json!({}), Duration::from_secs(30))?["tools"].clone()))
}

fn mcp_de(
    k: &'static str,
    nombre: &str,
    bin: impl FnOnce() -> Result<PathBuf>,
    f: impl FnOnce(&mut ClienteMcp) -> Result<Value>,
) -> Result<Value> {
    let mut g = CLIENTES.lock().unwrap();
    let mapa = g.get_or_insert_with(HashMap::new);
    // proceso muerto: se vuelve a arrancar
    if mapa.get_mut(k).is_some_and(|c| c.hijo.try_wait().ok().flatten().is_some()) {
        mapa.remove(k);
    }
    if !mapa.contains_key(k) {
        mapa.insert(k, ClienteMcp::arrancar(&bin()?, nombre)?);
    }
    let r = f(mapa.get_mut(k).unwrap());
    if r.is_err() {
        // ante un error de transporte, el siguiente intento arranca limpio
        if let Some(mut c) = mapa.remove(k) {
            let _ = c.hijo.kill();
        }
    }
    r
}

// ── rutas ────────────────────────────────────────────────────────────────────

/// Unidades de IureDav montadas en este equipo.
pub fn unidades() -> Vec<apps::DavMount> {
    apps::iuredav_mounts().into_iter().filter(|m| m.mounted).collect()
}

/// Resuelve una ruta dicha por el usuario: absoluta, con «~», o relativa a la unidad de
/// IureDav. Solo se permite dentro de la carpeta personal o de una unidad de IureDav.
pub fn resolver(ruta: &str) -> Result<PathBuf> {
    let ruta = ruta.trim().trim_matches(['"', '\'']);
    let home = dirs::home_dir().context("sin carpeta personal")?;
    let candidata = if let Some(r) = ruta.strip_prefix("~/").or_else(|| ruta.strip_prefix("~\\")) {
        home.join(r)
    } else if Path::new(ruta).is_absolute() {
        PathBuf::from(ruta)
    } else {
        // relativa: primero en la unidad de IureDav, luego en la carpeta personal
        unidades().iter().map(|m| Path::new(&m.mount_point).join(ruta)).find(|p| p.exists()).unwrap_or_else(|| home.join(ruta))
    };
    let real = crate::plataforma::canonica(&candidata).with_context(|| format!("no existe «{ruta}»"))?;
    let canon = |p: &Path| crate::plataforma::canonica(p).unwrap_or_else(|_| p.to_path_buf());
    let permitido =
        real.starts_with(canon(&home)) || unidades().iter().any(|m| real.starts_with(canon(Path::new(&m.mount_point))));
    if !permitido {
        bail!("solo puedo usar archivos de tu carpeta personal o de las unidades de IureDav");
    }
    Ok(real)
}

fn normalizar(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

// ── IureDav ──────────────────────────────────────────────────────────────────

/// Lista una carpeta de la unidad o busca archivos por nombre (todas las palabras) en la
/// unidad y en Documentos, Descargas y Escritorio. Si nada contiene las palabras tal cual, se
/// buscan nombres que suenen como lo dicho («Cepeda» encuentra «Zepeda»).
pub fn archivos(carpeta: Option<&str>, buscar: Option<&str>) -> Result<String> {
    let raiz = unidades().first().map(|m| PathBuf::from(&m.mount_point));
    let base = match carpeta.filter(|c| !c.trim().is_empty()) {
        Some(c) => Some(resolver(c)?),
        None => raiz.clone(),
    };
    let home = dirs::home_dir().unwrap_or_default();
    // en la unidad, relativa a ella; en la carpeta personal, con «~»
    let relativa = |p: &Path| match (&raiz, p.strip_prefix(&home)) {
        (Some(r), _) if p.starts_with(r) => p.strip_prefix(r).unwrap_or(p).display().to_string(),
        (_, Ok(r)) => format!("~/{}", r.display()),
        _ => p.display().to_string(),
    };
    if let Some(q) = buscar.filter(|q| !q.trim().is_empty()) {
        let mut idx = raiz.as_deref().map(indice).unwrap_or_default();
        if carpeta.is_none_or(|c| c.trim().is_empty()) {
            idx.extend(locales());
        }
        let base_txt = base.as_ref().filter(|_| carpeta.is_some_and(|c| !c.trim().is_empty())).map(|b| b.to_string_lossy().into_owned());
        let idx: Vec<PathBuf> = idx.into_iter().filter(|p| base_txt.as_ref().is_none_or(|b| p.to_string_lossy().starts_with(b.as_str()))).collect();
        let mut hallados = buscar_nombres(&idx, q);
        // primero las carpetas reales; «Vistas» repite los mismos archivos ordenados de otra forma
        hallados.sort_by_key(|p| p.to_string_lossy().contains("/Vistas (solo navegar)/"));
        let mut vistos = std::collections::HashSet::new();
        hallados.retain(|p| vistos.insert(p.file_name().map(|n| n.to_os_string())));
        hallados.truncate(15);
        if hallados.is_empty() {
            return Ok(format!("no encontré archivos con «{q}»"));
        }
        return Ok(format!("encontré: {}", hallados.iter().map(|p| relativa(p)).collect::<Vec<_>>().join("; ")));
    }
    let Some(base) = base else {
        bail!("IureDav no tiene ninguna unidad montada: ábrela y monta la unidad, o dime qué archivo buscar");
    };
    let mut v: Vec<String> = std::fs::read_dir(&base)?
        .flatten()
        .map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|f| f.is_dir()) { format!("{n}/") } else { n }
        })
        .filter(|n| !n.starts_with('.'))
        .collect();
    v.sort();
    let total = v.len();
    v.truncate(40);
    Ok(format!("{} ({total} elementos): {}", relativa(&base), v.join("; ")))
}

/// Índice de nombres de la unidad. Recorrerla es lento (es de red: ~90 s para 800
/// archivos), así que se arma en segundo plano, se guarda en disco y se renueva cada 20 min.
static INDICE: Mutex<Option<(Instant, Vec<PathBuf>)>> = Mutex::new(None);
static INDEXANDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const INDICE_DURA: Duration = Duration::from_secs(20 * 60);

fn ruta_indice() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("iurevoz").join("iuredav-indice.json")
}

fn recorrer(raiz: &Path) -> Vec<PathBuf> {
    recorrer_hasta(raiz, 8, usize::MAX)
}

/// Recorre `raiz` a lo ancho, hasta `niveles` de profundidad y `tope` entradas.
fn recorrer_hasta(raiz: &Path, niveles: usize, tope: usize) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut cola = std::collections::VecDeque::from([(raiz.to_path_buf(), 0usize)]);
    while let Some((dir, nivel)) = cola.pop_front() {
        if v.len() >= tope {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if nivel < niveles && e.file_type().is_ok_and(|f| f.is_dir()) {
                cola.push_back((p.clone(), nivel + 1));
            }
            v.push(p);
        }
    }
    v
}

/// Archivos de Documentos, Descargas y Escritorio (son locales: se recorren en cada búsqueda).
fn locales() -> Vec<PathBuf> {
    let mut dirs_: Vec<PathBuf> = [dirs::document_dir(), dirs::download_dir(), dirs::desktop_dir()].into_iter().flatten().collect();
    dirs_.dedup();
    let mut v: Vec<PathBuf> = dirs_.iter().flat_map(|d| recorrer_hasta(d, 5, 20_000)).collect();
    // los escritos recientes de IureEditor pueden estar en otro lado (p. ej. las minutas de IureTranscribe)
    v.extend(recientes_editor());
    v
}

/// Rutas cuyo nombre contiene todas las palabras de `q`; si ninguna, las que suenan como `q`,
/// de la más parecida a la menos.
fn buscar_nombres(idx: &[PathBuf], q: &str) -> Vec<PathBuf> {
    // «contrato_zepeda-2024.pdf» → «contrato zepeda 2024 pdf»
    let nombre = |p: &Path| normalizar(&p.file_name().unwrap_or_default().to_string_lossy()).replace(['_', '-', '.', '(', ')', ','], " ");
    let palabras: Vec<String> = normalizar(q).split_whitespace().map(str::to_string).collect();
    let tal_cual: Vec<PathBuf> = idx.iter().filter(|p| palabras.iter().all(|w| nombre(p).contains(w.as_str()))).cloned().collect();
    if !tal_cual.is_empty() || !palabras.iter().any(|w| w.chars().count() >= 3) {
        return tal_cual;
    }
    // las palabras de relleno no son parte del nombre
    const RELLENO: &[&str] = &["del", "los", "las", "una", "uno", "que", "para", "con", "por", "archivo", "documento", "escrito"];
    let q: String = palabras.iter().filter(|w| !RELLENO.contains(&w.as_str())).cloned().collect::<Vec<_>>().join(" ");
    if !q.split_whitespace().any(|w| w.chars().count() >= 3) {
        return tal_cual;
    }
    let mut parecidos: Vec<(usize, &PathBuf)> = idx.iter().filter_map(|p| Some((crate::desk::lejania(&q, &nombre(p))?, p))).collect();
    parecidos.sort_by_key(|(d, _)| *d);
    parecidos.into_iter().map(|(_, p)| p.clone()).collect()
}

/// Ruta del archivo copiado en el explorador (o de una ruta copiada como texto).
pub fn archivo_copiado() -> Result<String> {
    let t = crate::escritorio::archivos_copiados().or_else(|_| crate::escritorio::seleccion())?;
    for l in t.lines().map(str::trim) {
        let ruta = match l.strip_prefix("file://") {
            Some(r) => decodificar(r),
            None => l.to_string(),
        };
        if Path::new(&ruta).is_absolute() && Path::new(&ruta).is_file() {
            let p = resolver(&ruta)?;
            crate::iure::recordar(crate::iure::Referencia::Archivo(p.clone()));
            return Ok(p.display().to_string());
        }
    }
    bail!("no hay ningún archivo copiado: selecciónalo en el explorador y cópialo con Ctrl+C")
}

/// `%20` → espacio, etc. (rutas de `file://`).
fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(n) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Arma (o renueva) el índice en segundo plano.
pub fn indexar_en_fondo() {
    let Some(raiz) = unidades().first().map(|m| PathBuf::from(&m.mount_point)) else { return };
    if INDEXANDO.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let v = recorrer(&raiz);
        if let Some(d) = ruta_indice().parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(ruta_indice(), serde_json::to_string(&v).unwrap_or_default());
        *INDICE.lock().unwrap() = Some((Instant::now(), v));
        INDEXANDO.store(false, std::sync::atomic::Ordering::Relaxed);
    });
}

/// Índice actual: el de memoria, o el guardado en disco; si está viejo se renueva aparte.
fn indice(raiz: &Path) -> Vec<PathBuf> {
    let mut g = INDICE.lock().unwrap();
    if g.is_none() {
        if let Some(v) = std::fs::read_to_string(ruta_indice()).ok().and_then(|t| serde_json::from_str::<Vec<PathBuf>>(&t).ok()) {
            // del disco: sirve ya, pero se considera viejo
            *g = Some((Instant::now() - INDICE_DURA, v));
        }
    }
    match g.as_ref() {
        Some((t, v)) => {
            if t.elapsed() > INDICE_DURA {
                // el hilo de renovación toma el candado cuando este se suelta
                indexar_en_fondo();
            }
            v.clone()
        }
        None => {
            // primera vez sin índice: se recorre ahora (lento) y se guarda
            drop(g);
            let v = recorrer(raiz);
            let _ = std::fs::create_dir_all(ruta_indice().parent().unwrap());
            let _ = std::fs::write(ruta_indice(), serde_json::to_string(&v).unwrap_or_default());
            *INDICE.lock().unwrap() = Some((Instant::now(), v.clone()));
            v
        }
    }
}

// ── abrir ────────────────────────────────────────────────────────────────────

pub fn abrir(ruta: &str, con_editor: bool) -> Result<String> {
    let p = resolver(ruta)?;
    crate::iure::recordar(crate::iure::Referencia::Archivo(p.clone()));
    if con_editor {
        apps::open_with(AppId::Editor, &p)?;
        return Ok(format!("abrí {} en IureEditor", p.file_name().unwrap_or_default().to_string_lossy()));
    }
    crate::plataforma::abrir(&p)?;
    Ok(format!("abrí {}", p.file_name().unwrap_or_default().to_string_lossy()))
}

/// ¿El IureEditor instalado acepta `iureditor://insert`? (después de la 1.11.2). La versión
/// sale del paquete; `IUREVOZ_EDITOR_INSERTA=1` lo fuerza para probar una compilación propia.
pub fn editor_inserta() -> bool {
    if std::env::var_os("IUREVOZ_EDITOR_INSERTA").is_some() {
        return true;
    }
    version_editor().is_some_and(|v| v > (1, 11, 2))
}

/// Versión del IureEditor instalado (del paquete), p. ej. (1, 12, 1). En Windows y macOS no
/// hay paquete que consultar.
#[cfg(not(target_os = "linux"))]
fn version_editor() -> Option<(u32, u32, u32)> {
    None
}

#[cfg(target_os = "linux")]
fn version_editor() -> Option<(u32, u32, u32)> {
    let out = Command::new("dpkg-query").args(["-W", "-f=${Version}", "iureditor"]).output().ok()?;
    let v: Vec<u32> = String::from_utf8_lossy(&out.stdout).split(['.', '-', '~']).take(3).filter_map(|x| x.parse().ok()).collect();
    (v.len() == 3).then(|| (v[0], v[1], v[2]))
}

/// Edición mínima en `doc` (enlace `iureditor://edit`, desde la 1.13.0).
pub fn editar_en_editor(doc: &Path, e: crate::puntuacion::Edicion) -> Result<()> {
    if std::env::var_os("IUREVOZ_EDITOR_INSERTA").is_none() && version_editor().is_some_and(|v| v < (1, 13, 0)) {
        bail!("para borrar o deshacer por voz hace falta IureEditor 1.13.0 o posterior");
    }
    let exe = apps::locate(apps::def(AppId::Editor)).context("IureEditor no está instalado")?;
    let enlace = format!("iureditor://edit?path={}&action={}", codificar(&doc.to_string_lossy()), e.accion());
    let st = crate::plataforma::sin_consola(&mut Command::new(exe)).arg(enlace).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
    if !st.success() {
        bail!("no aceptó la orden ({st})");
    }
    Ok(())
}

/// Inserta texto en el cursor de `doc` en IureEditor ya abierto (enlace `iureditor://insert`).
/// Se espera a que el proceso que pasa el enlace termine: así las frases llegan en orden.
pub fn insertar_en_editor(doc: &Path, texto: &str) -> Result<()> {
    let exe = apps::locate(apps::def(AppId::Editor)).context("IureEditor no está instalado")?;
    let enlace = format!("iureditor://insert?path={}&text={}", codificar(&doc.to_string_lossy()), codificar(texto));
    let st = crate::plataforma::sin_consola(&mut Command::new(exe)).arg(enlace).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
    if !st.success() {
        bail!("no aceptó el texto ({st})");
    }
    Ok(())
}

/// Crea un Markdown vacío en Documentos y lo abre en IureEditor: así el dictado tiene
/// dónde caer y el archivo existe aunque el editor no se guarde solo.
pub fn nuevo_documento(titulo: Option<&str>) -> Result<String> {
    let dir = dirs::document_dir().or_else(dirs::home_dir).context("no encuentro la carpeta Documentos")?;
    let base = titulo
        .map(|t| t.trim().chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect::<String>())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| format!("Dictado {}", chrono::Local::now().format("%Y-%m-%d %H.%M")));
    let mut ruta = dir.join(format!("{base}.md"));
    let mut n = 2;
    while ruta.exists() {
        ruta = dir.join(format!("{base} ({n}).md"));
        n += 1;
    }
    std::fs::write(&ruta, "")?;
    crate::iure::recordar(crate::iure::Referencia::Archivo(ruta.clone()));
    apps::open_with(AppId::Editor, &ruta)?;
    Ok(format!("creé «{}» en Documentos y lo abrí en IureEditor", ruta.file_name().unwrap_or_default().to_string_lossy()))
}

// ── leer ─────────────────────────────────────────────────────────────────────

const MAX_TEXTO: usize = 6000;

/// Lo más que se lee en voz alta de un archivo (unas 300 páginas).
const MAX_LECTURA: usize = 1_000_000;

/// Texto de un archivo (hasta `MAX_TEXTO` caracteres), para resumirlo o responder sobre él.
pub fn texto(ruta: &str, desde: Option<u64>, hasta: Option<u64>) -> Result<String> {
    let p = resolver(ruta)?;
    crate::iure::recordar(crate::iure::Referencia::Archivo(p.clone()));
    let (t, _) = extraer(&p, desde, hasta, MAX_TEXTO)?;
    Ok(t.chars().take(MAX_TEXTO).collect())
}

/// Texto completo de un archivo para leerlo en voz alta, y una descripción de lo que se va a
/// leer («contrato.pdf, 12 páginas, unas 3400 palabras, unos 25 minutos»).
pub fn lectura(ruta: &str, desde: Option<u64>, hasta: Option<u64>) -> Result<(String, String)> {
    let p = resolver(ruta)?;
    crate::iure::recordar(crate::iure::Referencia::Archivo(p.clone()));
    let (t, paginas) = extraer(&p, desde, hasta, MAX_LECTURA)?;
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let t = if matches!(ext.as_str(), "md" | "markdown") { texto_de_markdown(&t) } else { t };
    // IureOCR separa las páginas con «--- página 3 ---»: no se lee
    let t: String = t
        .chars()
        .take(MAX_LECTURA)
        .collect::<String>()
        .lines()
        .filter(|l| !(l.trim().starts_with("--- página") && l.trim().ends_with("---")))
        .collect::<Vec<_>>()
        .join("\n");
    let t = unir_lineas(&t);
    let palabras = t.split_whitespace().count();
    let mut d = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if let Some(n) = paginas {
        d += &format!(", {n} {}", if n == 1 { "página" } else { "páginas" });
    }
    d += &format!(", unas {palabras} palabras, {}", duracion(palabras));
    Ok((t, d))
}

/// Cuánto tarda en leerse, a unas 150 palabras por minuto: «un minuto», «unos 7 minutos».
pub(crate) fn duracion(palabras: usize) -> String {
    match palabras / 150 {
        0 | 1 => "un minuto".into(),
        n => format!("unos {n} minutos"),
    }
}

/// Texto de `p` y, si es PDF, cuántas páginas tiene. PDF con IureOCR si está instalada (o con
/// pdf-extract si no); docx y odt de su XML; texto plano tal cual.
fn extraer(p: &Path, desde: Option<u64>, hasta: Option<u64>, max: usize) -> Result<(String, Option<u64>)> {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (t, paginas) = match ext.as_str() {
        "pdf" => {
            let (t, n) = if apps::locate(apps::def(AppId::Ocr)).is_some() {
                let mut a = json!({"path": p, "max_chars": max});
                if let Some(d) = desde {
                    a["start_page"] = json!(d);
                }
                if let Some(h) = hasta {
                    a["end_page"] = json!(h);
                }
                let r = mcp(AppId::Ocr, "extract_text", a, Duration::from_secs(120))?;
                let n = mcp(AppId::Ocr, "pdf_info", json!({"path": p}), Duration::from_secs(60)).ok().and_then(|i| i["pages"].as_u64());
                (r["text"].as_str().unwrap_or("").to_string(), n)
            } else {
                texto_pdf(p, desde, hasta)?
            };
            if t.trim().is_empty() {
                bail!("el PDF no tiene texto (está escaneado): pásale OCR primero");
            }
            (t, n)
        }
        "docx" => (texto_de_xml(&de_zip(p, "word/document.xml")?, &["</w:p>", "<w:br/>", "<w:cr/>"], &["<w:tab/>"]), None),
        "odt" => (texto_de_xml(&de_zip(p, "content.xml")?, &["</text:p>", "</text:h>", "<text:line-break/>"], &["<text:tab/>", "<text:s/>"]), None),
        // si está abierto en IureEditor con cambios sin guardar, lo que se ve en el editor
        "txt" | "md" | "markdown" | "csv" | "srt" | "vtt" | "text" => (borrador_editor(p).map_or_else(|| std::fs::read_to_string(p), Ok)?, None),
        "doc" => bail!("no sé leer el formato .doc antiguo; guárdalo como .docx o PDF"),
        e => bail!("no sé leer archivos .{e}"),
    };
    if t.trim().is_empty() {
        bail!("el archivo no tiene texto");
    }
    Ok((t, paginas))
}

/// PDF sin IureOCR. pdf-extract puede entrar en pánico con PDF raros: se atrapa.
fn texto_pdf(p: &Path, desde: Option<u64>, hasta: Option<u64>) -> Result<(String, Option<u64>)> {
    let ruta = p.to_path_buf();
    let paginas = std::panic::catch_unwind(move || pdf_extract::extract_text_by_pages(&ruta))
        .map_err(|_| anyhow::anyhow!("no pude leer el PDF"))?
        .context("no pude leer el PDF")?;
    let n = paginas.len() as u64;
    let (d, h) = (desde.unwrap_or(1).max(1), hasta.unwrap_or(n).min(n));
    let t = paginas.iter().enumerate().filter(|(i, _)| (d..=h).contains(&(*i as u64 + 1))).map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n\n");
    Ok((t, Some(n)))
}

/// Un archivo de dentro de un zip (docx, odt), como texto.
fn de_zip(p: &Path, interno: &str) -> Result<String> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(p)?).context("el archivo está dañado")?;
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name(interno).context("el archivo está dañado")?, &mut s)?;
    Ok(s)
}

/// Texto de un XML de documento: las etiquetas de `saltos` son fin de párrafo, las de
/// `espacios` un espacio; las demás se quitan.
fn texto_de_xml(xml: &str, saltos: &[&str], espacios: &[&str]) -> String {
    let mut x = xml.to_string();
    for e in saltos {
        x = x.replace(e, "\n");
    }
    for e in espacios {
        x = x.replace(e, " ");
    }
    let mut out = String::with_capacity(x.len() / 2);
    let mut dentro = false;
    for c in x.chars() {
        match c {
            '<' => dentro = true,
            '>' => dentro = false,
            c if !dentro => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Markdown a texto para leerlo: sin marcas de título, énfasis, enlaces, citas, viñetas ni
/// tablas (el limpiador de la voz descartaría «**palabra**» como si fuera código).
fn texto_de_markdown(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    for l in md.lines() {
        let mut l = l.trim();
        // separadores de tabla y líneas horizontales
        if !l.is_empty() && l.chars().all(|c| matches!(c, '-' | '*' | '_' | '=' | '|' | ':' | ' ')) {
            continue;
        }
        let titulo = l.starts_with('#');
        l = l.trim_start_matches('#').trim_start_matches('>').trim();
        for v in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "+ "] {
            if let Some(r) = l.strip_prefix(v) {
                l = r;
                break;
            }
        }
        let mut t = String::new();
        let c: Vec<char> = l.chars().collect();
        let mut i = 0;
        while i < c.len() {
            match c[i] {
                // ![alt](url) → nada; [texto](url) → texto
                '!' if c.get(i + 1) == Some(&'[') => {
                    i = c[i..].iter().position(|&x| x == ')').map_or(c.len(), |j| i + j + 1);
                    continue;
                }
                '[' => {
                    if let Some(j) = c[i..].iter().position(|&x| x == ']') {
                        let fin = i + j;
                        t.extend(&c[i + 1..fin]);
                        i = if c.get(fin + 1) == Some(&'(') { c[fin..].iter().position(|&x| x == ')').map_or(c.len(), |k| fin + k + 1) } else { fin + 1 };
                        continue;
                    }
                }
                '*' | '~' => {}
                // «_» de énfasis, no el de en_medio_de_palabras
                '_' if !(i > 0 && c[i - 1].is_alphanumeric() && c.get(i + 1).is_some_and(|x| x.is_alphanumeric())) => {}
                '|' => t.push_str(", "),
                x => t.push(x),
            }
            i += 1;
        }
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",");
        let t = t.trim_matches([',', ' ']);
        out.push_str(t);
        // pausa tras un título sin puntuación
        if titulo && !t.ends_with(['.', ':', '?', '!']) && !t.is_empty() {
            out.push('.');
        }
        out.push('\n');
    }
    out
}

/// Los PDF cortan las líneas a media oración: se unen las líneas de un mismo párrafo (y las
/// palabras partidas con guion) para que la voz no haga pausas donde no van.
pub(crate) fn unir_lineas(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let lineas: Vec<&str> = t.lines().map(str::trim).collect();
    for (i, l) in lineas.iter().enumerate() {
        if l.is_empty() {
            if !out.ends_with('\n') && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        if let Some(sin) = l.strip_suffix('-').filter(|s| s.ends_with(char::is_alphabetic)) {
            out.push_str(sin);
            continue;
        }
        out.push_str(l);
        let sig = lineas.get(i + 1).copied().unwrap_or("");
        // fin de párrafo: punto final, línea siguiente vacía, o un título corto sin punto
        let cierra = l.ends_with(['.', ':', '?', '!', ';'])
            || sig.is_empty()
            || (l.chars().count() < 60 && !l.ends_with(',') && sig.starts_with(char::is_uppercase));
        out.push(if cierra { '\n' } else { ' ' });
    }
    out
}

// ── IureEditor: el escrito abierto ──────────────────────────────────────────

/// Carpeta de datos de IureEditor (la misma regla que la app: `drafts::data_dir`).
fn datos_editor() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("IUREDITOR_DATA_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("iureditor2"))
}

fn json_de(p: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// Escritos recientes de IureEditor que existen; el primero es el último que se abrió o guardó.
fn recientes_editor() -> Vec<PathBuf> {
    let Some(prefs) = datos_editor().and_then(|d| json_de(&d.join("preferencias.json"))) else { return Vec::new() };
    prefs["recent"].as_array().into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).filter(|p| p.is_file()).collect()
}

/// El escrito que se tiene en IureEditor: el último que se abrió o guardó; si después se cerró
/// la app, el que quedó activo al cerrarla (`sesion.json` solo se escribe al cerrar).
pub fn escrito_del_editor() -> Result<String> {
    let d = datos_editor().context("no encuentro los datos de IureEditor")?;
    let cambio = |n: &str| std::fs::metadata(d.join(n)).and_then(|m| m.modified()).ok();
    let de_sesion = || {
        let s = json_de(&d.join("sesion.json"))?;
        let rutas: Vec<PathBuf> = s["paths"].as_array()?.iter().filter_map(Value::as_str).map(PathBuf::from).collect();
        let activo = (s["active"].as_u64()? as usize).min(rutas.len().checked_sub(1)?);
        Some(rutas[activo].clone()).filter(|p| p.is_file())
    };
    let p = if cambio("sesion.json") > cambio("preferencias.json") { de_sesion() } else { None }
        .or_else(|| recientes_editor().into_iter().next())
        .or_else(de_sesion)
        .context("no hay ningún escrito reciente en IureEditor")?;
    let p = resolver(&p.to_string_lossy())?;
    crate::iure::recordar(crate::iure::Referencia::Archivo(p.clone()));
    let pendiente = if borrador_editor(&p).is_some() { " (con cambios sin guardar)" } else { "" };
    Ok(format!("{}{pendiente}", p.display()))
}

/// El texto sin guardar de `p` en IureEditor (su borrador), si es más nuevo que el archivo.
fn borrador_editor(p: &Path) -> Option<String> {
    let dir = datos_editor()?.join("borradores");
    let guardado = std::fs::metadata(p).and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
        .filter_map(|e| json_de(&e.path()))
        .filter(|b| b["path"].as_str().is_some_and(|r| Path::new(r) == p) && b["saved_at"].as_u64().is_some_and(|t| t >= guardado))
        .max_by_key(|b| b["saved_at"].as_u64())
        .and_then(|b| b["text"].as_str().map(str::to_string))
}

// ── IureOCR ──────────────────────────────────────────────────────────────────

pub fn ocr(ruta: &str, idiomas: Option<&str>) -> Result<String> {
    let p = resolver(ruta)?;
    let mut a = json!({"path": p, "include_text": false});
    if let Some(i) = idiomas {
        a["languages"] = json!(i);
    }
    // un PDF largo puede tardar varios minutos
    let r = mcp(AppId::Ocr, "ocr_file", a, Duration::from_secs(1800))?;
    if r["skipped"].as_bool() == Some(true) {
        return Ok(format!("no hizo falta: {}", r["note"].as_str().unwrap_or("el PDF ya tiene texto")));
    }
    Ok(format!(
        "listo: {} ({} páginas) en {:.0} s",
        r["pdf_path"].as_str().map(|s| Path::new(s).file_name().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_default(),
        r["pages"],
        r["elapsed_secs"].as_f64().unwrap_or(0.0)
    ))
}

pub fn info_pdf(ruta: &str) -> Result<String> {
    let p = resolver(ruta)?;
    crate::iure::recordar(crate::iure::Referencia::Archivo(p.clone()));
    let r = mcp(AppId::Ocr, "pdf_info", json!({"path": p}), Duration::from_secs(60))?;
    Ok(format!(
        "{} páginas, {}",
        r["pages"],
        if r["hasTextLayer"].as_bool() == Some(true) { "con texto" } else { "escaneado (sin texto)" }
    ))
}

/// Describe una edición de páginas (para pedir confirmación) sin hacerla.
pub fn describir_edicion(ruta: &str, operacion: &str, paginas: &[u64], grados: Option<i64>) -> String {
    let nombre = Path::new(ruta).file_name().map_or(ruta.to_string(), |n| n.to_string_lossy().into_owned());
    let lista = paginas.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
    match operacion {
        "delete" => format!("quitar las páginas {lista} de {nombre} (en una copia)"),
        "keep" => format!("dejar solo las páginas {lista} de {nombre} (en una copia)"),
        "rotate" => format!("girar {} grados las páginas {lista} de {nombre} (en una copia)", grados.unwrap_or(90)),
        "reorder" => format!("reordenar {nombre} como {lista} (en una copia)"),
        o => format!("{o} en {nombre}"),
    }
}

pub fn editar_pdf(ruta: &str, operacion: &str, paginas: &[u64], grados: Option<i64>) -> Result<String> {
    let p = resolver(ruta)?;
    let mut a = json!({"path": p, "operation": operacion, "pages": paginas});
    if let Some(g) = grados {
        a["degrees"] = json!(g);
    }
    let r = mcp(AppId::Ocr, "edit_pdf_pages", a, Duration::from_secs(300))?;
    let nuevo = r["path"].as_str().map(|s| Path::new(s).file_name().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_default();
    Ok(format!("guardé {nuevo} ({} páginas)", r["pages"]))
}

// ── IureTranscribe ───────────────────────────────────────────────────────────

pub fn codificar(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// Empieza a grabar en la ventana de IureTranscribe (requiere la versión con `record/start`).
pub fn grabar(participantes: Option<&str>, lugar: Option<&str>, notas: Option<&str>) -> Result<String> {
    let mut q = Vec::new();
    if let Some(p) = participantes.filter(|s| !s.trim().is_empty()) {
        q.push(format!("participants={}", codificar(p)));
    }
    if let Some(l) = lugar.filter(|s| !s.trim().is_empty()) {
        q.push(format!("place={}", codificar(l)));
    }
    if let Some(n) = notas.filter(|s| !s.trim().is_empty()) {
        q.push(format!("notes={}", codificar(n)));
    }
    let url = format!("iuretranscribe://record/start{}{}", if q.is_empty() { "" } else { "?" }, q.join("&"));
    apps::launch(AppId::Transcribe, &[url])?;
    Ok("pedí a IureTranscribe que empiece a grabar".into())
}

pub fn detener_grabacion() -> Result<String> {
    apps::launch(AppId::Transcribe, &["iuretranscribe://record/stop".to_string()])?;
    Ok("pedí a IureTranscribe que detenga y guarde la grabación".into())
}

pub fn grabaciones(limite: u64) -> Result<String> {
    let r = mcp(AppId::Transcribe, "list_recordings", json!({"limit": limite.clamp(1, 20)}), Duration::from_secs(30))?;
    Ok(r.to_string().chars().take(3000).collect())
}

/// Transcribe un archivo; si tarda, sigue preguntando hasta 10 min.
pub fn transcribir(ruta: &str) -> Result<String> {
    let p = resolver(ruta)?;
    let mut r = mcp(AppId::Transcribe, "transcribe_file", json!({"path": p, "wait_seconds": 100, "max_chars": MAX_TEXTO}), Duration::from_secs(130))?;
    let t = Instant::now();
    while let Some(job) = r["jobId"].as_str().map(str::to_string) {
        if t.elapsed() > Duration::from_secs(600) {
            bail!("la transcripción sigue en curso; pregúntame más tarde");
        }
        r = mcp(AppId::Transcribe, "transcription_status", json!({"job_id": job, "wait_seconds": 100, "max_chars": MAX_TEXTO}), Duration::from_secs(130))?;
    }
    let texto = r["text"].as_str().map(str::to_string).unwrap_or_else(|| r.to_string());
    Ok(texto.chars().take(MAX_TEXTO).collect())
}

pub fn leer_transcripcion(ruta: &str) -> Result<String> {
    let p = resolver(ruta)?;
    let r = mcp(AppId::Transcribe, "read_transcript", json!({"path": p, "max_chars": MAX_TEXTO}), Duration::from_secs(60))?;
    Ok(r["text"].as_str().map(str::to_string).unwrap_or_else(|| r.to_string()).chars().take(MAX_TEXTO).collect())
}

/// Apaga los servidores MCP (al cerrar la app).
pub fn apagar() {
    if let Some(mapa) = CLIENTES.lock().unwrap().take() {
        for (_, mut c) in mapa {
            let _ = c.hijo.kill();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn markdown_para_leer() {
        let md = "# Contrato\n\nEl **arrendador** entrega [el inmueble](https://x.mx) a_b.\n\n| Nombre | Cargo |\n|---|---|\n| Ana | Socia |\n- primero\n> cita _importante_\n![logo](a.png)";
        assert_eq!(
            texto_de_markdown(md),
            "Contrato.\n\nEl arrendador entrega el inmueble a_b.\n\nNombre, Cargo\nAna, Socia\nprimero\ncita importante\n\n"
        );
    }

    #[test]
    fn lineas_de_pdf_se_unen() {
        let t = "PRIMERO\nEl arrendador entrega el in-\nmueble al arrendatario el día\nprimero de enero.\n\nSegundo párrafo.";
        assert_eq!(unir_lineas(t), "PRIMERO\nEl arrendador entrega el inmueble al arrendatario el día primero de enero.\nSegundo párrafo.\n");
    }

    #[test]
    fn texto_de_docx() {
        let x = r#"<w:document><w:body><w:p><w:r><w:t>Hola</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve">Juan &amp; Ana</w:t></w:r></w:p><w:p><w:r><w:t>Fin</w:t></w:r></w:p></w:body></w:document>"#;
        assert_eq!(texto_de_xml(x, &["</w:p>"], &["<w:tab/>"]), "Hola Juan & Ana\nFin\n");
    }

    #[test]
    fn rutas_de_file_uri() {
        assert_eq!(decodificar("/home/x/Mis%20documentos/contrato%C3%B1.pdf"), "/home/x/Mis documentos/contratoñ.pdf");
        assert_eq!(decodificar("/a/b%2"), "/a/b%2");
    }

    #[test]
    fn nombres_que_suenan_igual() {
        let idx: Vec<PathBuf> =
            ["/d/Contrato_Zepeda_2024.pdf", "/d/Demanda Hernández.docx", "/d/notas.txt"].iter().map(PathBuf::from).collect();
        assert_eq!(buscar_nombres(&idx, "contrato zepeda"), vec![PathBuf::from("/d/Contrato_Zepeda_2024.pdf")]);
        assert_eq!(buscar_nombres(&idx, "el contrato de Cepeda"), vec![PathBuf::from("/d/Contrato_Zepeda_2024.pdf")]);
        assert_eq!(buscar_nombres(&idx, "demanda de Ernandes"), vec![PathBuf::from("/d/Demanda Hernández.docx")]);
        assert!(buscar_nombres(&idx, "factura").is_empty());
    }

    #[test]
    fn rutas_fuera_de_casa_no() {
        assert!(resolver("/etc/passwd").is_err());
        assert!(resolver("~/").is_ok());
    }

    #[test]
    fn busqueda_con_indice() {
        // necesita la unidad de IureDav montada; si no está, no prueba nada
        if unidades().is_empty() {
            return;
        }
        let r = archivos(None, Some("flujo despacho heralva")).unwrap();
        assert!(r.contains("Flujo_despacho_Heralva"), "{r}");
        assert!(!r.starts_with("encontré: Vistas"), "las carpetas reales van primero: {r}");
    }

    #[test]
    fn enlaces_codificados() {
        assert_eq!(codificar("Pérez, García"), "P%C3%A9rez,%20Garc%C3%ADa");
    }
}

#[cfg(test)]
mod pruebas_editor {
    #[test]
    fn codifica_enlaces() {
        assert_eq!(super::codificar("Hola, mundo.\n"), "Hola,%20mundo.%0A");
        assert_eq!(super::codificar("/home/a/Dictado 1.md"), "%2Fhome%2Fa%2FDictado%201.md");
        assert_eq!(super::codificar("año"), "a%C3%B1o");
    }
}
