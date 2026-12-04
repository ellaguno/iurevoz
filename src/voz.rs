//! Síntesis de voz local (TTS) con sherpa-onnx y reproducción con cpal.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Sender, unbounded};
use sherpa_onnx::{GenerationConfig, LinearResampler, OfflineTts, OfflineTtsConfig};

use crate::config::dir_datos;

const URL_BASE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/";

/// Voces disponibles: (clave, archivo del modelo, descripción).
pub const VOCES: &[(&str, &str, &str)] = &[
    ("piper-ald", "vits-piper-es_MX-ald-medium", "Piper · México, hombre (rápida)"),
    ("piper-claude", "vits-piper-es_MX-claude-high", "Piper · México, mujer"),
    ("piper-daniela", "vits-piper-es_AR-daniela-high", "Piper · Argentina, mujer"),
    ("kokoro-dora", "kokoro-int8-multi-lang-v1_0", "Kokoro · mujer (más natural)"),
    ("kokoro-alex", "kokoro-int8-multi-lang-v1_0", "Kokoro · hombre"),
    ("supertonic", "sherpa-onnx-supertonic-3-tts-int8-2026-05-11", "Supertonic 3 · multilingüe"),
    ("piper-davefx", "vits-piper-es_ES-davefx-medium-int8", "Piper · España, hombre"),
    ("piper-sharvard", "vits-piper-es_ES-sharvard-medium-int8", "Piper · España, dos voces"),
    ("piper-carlfm", "vits-piper-es_ES-carlfm-x_low-int8", "Piper · España, hombre (ligera)"),
];

fn dirs_busqueda() -> Vec<PathBuf> {
    let mut v = vec![dir_datos().join("voces")];
    if let Some(c) = dirs::cache_dir() {
        v.push(c.join("stt-bench").join("tts"));
    }
    v
}

fn modelo_de(clave: &str) -> Result<&'static str> {
    VOCES.iter().find(|v| v.0 == clave).map(|v| v.1).with_context(|| format!("voz desconocida: {clave}"))
}

pub fn falta(clave: &str) -> Option<&'static str> {
    let m = modelo_de(clave).ok()?;
    dirs_busqueda().iter().all(|d| !d.join(m).exists()).then_some(m)
}

pub fn descargar(clave: &str, progreso: impl Fn(f32)) -> Result<()> {
    let Some(m) = falta(clave) else { return Ok(()) };
    let destino = dir_datos().join("voces");
    std::fs::create_dir_all(&destino)?;
    let resp = ureq::get(&format!("{URL_BASE}{m}.tar.bz2")).call()?;
    let total: f32 = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0.0);
    let mut leido = 0u64;
    let lector = resp.into_body().into_reader();
    let lector = Contador { r: lector, leido: &mut leido, total, cb: &progreso };
    let tmp = destino.join(format!(".{m}.parcial"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    tar::Archive::new(bzip2::read::BzDecoder::new(lector)).unpack(&tmp)?;
    std::fs::rename(tmp.join(m), destino.join(m))?;
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

struct Contador<'a, R, F: Fn(f32)> {
    r: R,
    leido: &'a mut u64,
    total: f32,
    cb: &'a F,
}

impl<R: std::io::Read, F: Fn(f32)> std::io::Read for Contador<'_, R, F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.r.read(buf)?;
        let antes = *self.leido;
        *self.leido += n as u64;
        if self.total > 0.0 && *self.leido >> 22 != antes >> 22 {
            (self.cb)(*self.leido as f32 / self.total);
        }
        Ok(n)
    }
}

fn archivo(dir: &Path, pred: impl Fn(&str) -> bool) -> Result<String> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if pred(&p.file_name().unwrap_or_default().to_string_lossy()) {
            return Ok(p.to_string_lossy().into_owned());
        }
    }
    bail!("archivo no encontrado en {}", dir.display())
}

pub struct Sintetizador {
    tts: OfflineTts,
    generacion: GenerationConfig,
}

impl Sintetizador {
    pub fn cargar(clave: &str, velocidad: f32) -> Result<Self> {
        let m = modelo_de(clave)?;
        let dir = dirs_busqueda().into_iter().map(|d| d.join(m)).find(|d| d.exists()).with_context(|| format!("falta la voz {m}"))?;
        let s = |p: &Path| Some(p.to_string_lossy().into_owned());
        let mut c = OfflineTtsConfig::default();
        c.model.num_threads = 2;
        let mut generacion = GenerationConfig { speed: velocidad, ..Default::default() };
        if clave.starts_with("piper") {
            c.model.vits.model = Some(archivo(&dir, |n| n.ends_with(".onnx"))?);
            c.model.vits.tokens = s(&dir.join("tokens.txt"));
            c.model.vits.data_dir = s(&dir.join("espeak-ng-data"));
        } else if clave.starts_with("kokoro") {
            c.model.kokoro.model = s(&dir.join("model.int8.onnx"));
            c.model.kokoro.voices = s(&dir.join("voices.bin"));
            c.model.kokoro.tokens = s(&dir.join("tokens.txt"));
            c.model.kokoro.data_dir = s(&dir.join("espeak-ng-data"));
            c.model.kokoro.lang = Some("es".into());
            // ids de Kokoro v1.0: ef_dora = 28, em_alex = 29
            generacion.sid = if clave == "kokoro-alex" { 29 } else { 28 };
        } else {
            let t = &mut c.model.supertonic;
            t.duration_predictor = Some(archivo(&dir, |n| n.starts_with("duration_predictor"))?);
            t.text_encoder = Some(archivo(&dir, |n| n.starts_with("text_encoder"))?);
            t.vector_estimator = Some(archivo(&dir, |n| n.starts_with("vector_estimator"))?);
            t.vocoder = Some(archivo(&dir, |n| n.starts_with("vocoder"))?);
            t.tts_json = s(&dir.join("tts.json"));
            t.unicode_indexer = s(&dir.join("unicode_indexer.bin"));
            t.voice_style = s(&dir.join("voice.bin"));
            generacion.extra = Some(HashMap::from([("lang".to_string(), serde_json::json!("es"))]));
        }
        let tts = OfflineTts::create(&c).context("no pude cargar la voz")?;
        Ok(Self { tts, generacion })
    }

    pub fn hablantes(&self) -> i32 {
        self.tts.num_speakers().max(1)
    }

    /// Texto con un hablante y velocidad concretos (para generar datos de entrenamiento).
    pub fn generar_con(&self, texto: &str, hablante: i32, velocidad: f32) -> Result<(Vec<f32>, i32)> {
        let mut g = GenerationConfig { speed: velocidad, ..Default::default() };
        g.sid = if self.generacion.sid > 0 && hablante == 0 { self.generacion.sid } else { hablante };
        g.extra = self.generacion.extra.clone();
        let a = self.tts.generate_with_config(texto, &g, None::<fn(&[f32], f32) -> bool>).context("la voz no generó audio")?;
        Ok((a.samples().to_vec(), a.sample_rate()))
    }

    /// Texto → (muestras, tasa).
    pub fn generar(&self, texto: &str) -> Result<(Vec<f32>, i32)> {
        let a = self
            .tts
            .generate_with_config(texto, &self.generacion, None::<fn(&[f32], f32) -> bool>)
            .context("la voz no generó audio")?;
        Ok((a.samples().to_vec(), a.sample_rate()))
    }
}

/// Deja el texto apto para leerse en voz alta: sin código, símbolos ni rutas completas.
pub fn para_voz(texto: &str) -> String {
    limpiar_palabras(&sin_codigo(texto))
}

/// Como `para_voz`, y además cifras, montos, fechas, abreviaturas y siglas a palabras.
/// Es lo que llega al TTS; `para_voz` sirve para mostrar texto (notificaciones).
pub fn para_hablar(texto: &str) -> String {
    limpiar_palabras(&crate::normalizar::normalizar(&sin_codigo(texto)))
}

fn sin_codigo(texto: &str) -> String {
    // bloques de código: no se leen
    let mut t = String::new();
    for (i, parte) in texto.split("```").enumerate() {
        if i % 2 == 0 {
            t.push_str(parte);
        } else {
            t.push_str(" ");
        }
    }
    // código en línea: de un comando solo interesa el archivo que menciona, si hay
    let mut sin_codigo = String::new();
    for (i, parte) in t.split('`').enumerate() {
        if i % 2 == 0 {
            sin_codigo.push_str(parte);
            continue;
        }
        let es_comando = parte.contains(['$', '|', '&', '>', '<', '{', '=', ';']) || parte.split_whitespace().count() > 2;
        if !es_comando {
            sin_codigo.push_str(parte);
        } else if let Some(ruta) = parte.split_whitespace().find(|w| w.contains('/')) {
            sin_codigo.push_str(ruta);
        }
    }
    sin_codigo
}

fn limpiar_palabras(t: &str) -> String {
    let palabras: Vec<String> = t
        .split_whitespace()
        .filter_map(|p| {
            let limpio = p.trim_matches(|c: char| matches!(c, '`' | '"' | '\'' | '(' | ')' | ',' | ';' | ':' | '.' | '«' | '»'));
            let fin = &p[p.trim_end_matches(['.', ',', ';', ':', ')']).len()..];
            if limpio.starts_with("http://") || limpio.starts_with("https://") {
                let dominio = limpio.split('/').nth(2).unwrap_or("").trim_start_matches("www.");
                return Some(format!("un enlace a {dominio}{fin}"));
            }
            // rutas: solo el último nombre («/home/u/notas.txt» → «notas.txt»)
            if limpio.matches('/').count() >= 1 && (limpio.starts_with('/') || limpio.starts_with("~/") || limpio.matches('/').count() >= 2) {
                let ultimo = limpio.trim_end_matches('/').rsplit('/').next().unwrap_or("");
                return Some(if ultimo.is_empty() || ultimo == "~" { format!("una carpeta{fin}") } else { format!("{}{fin}", ultimo.replace(['_', '-'], " ")) });
            }
            // rutas de Windows («C:\Users\u\notas.txt», «\\servidor\carpeta»), igual
            let unidad = limpio.as_bytes().get(1..3) == Some(b":\\") && limpio.as_bytes()[0].is_ascii_alphabetic();
            if unidad || limpio.starts_with("\\\\") || limpio.matches('\\').count() >= 2 {
                let ultimo = limpio.trim_end_matches('\\').rsplit('\\').next().unwrap_or("");
                return Some(if ultimo.is_empty() || ultimo.ends_with(':') { format!("una carpeta{fin}") } else { format!("{}{fin}", ultimo.replace(['_', '-'], " ")) });
            }
            // fragmentos de shell o código: sin letras suficientes para leerse
            let letras = limpio.chars().filter(|c| c.is_alphabetic()).count();
            let raros = limpio.chars().filter(|c| matches!(c, '$' | '|' | '>' | '<' | '{' | '}' | '[' | ']' | '=' | '\\' | '^' | '~' | '*' | '#' | '`')).count();
            if raros > 0 && (raros * 2 >= letras || limpio.starts_with('$') || limpio.starts_with('-')) {
                return None;
            }
            // las marcas de formato se quitan; los demás símbolos separan palabras
            let p = p.replace('&', " y ").replace(['`', '*', '#'], "").replace(['|', '_', '<', '>', '{', '}', '[', ']', '\\', '$', '^', '~'], " ").replace('→', " a ").replace('•', " ");
            let p = p.trim().to_string();
            (!p.is_empty()).then_some(p)
        })
        .collect();
    palabras.join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Divide en oraciones para empezar a hablar pronto y poder interrumpir entre ellas.
pub fn oraciones(texto: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut actual = String::new();
    for c in texto.chars() {
        actual.push(c);
        if matches!(c, '.' | '?' | '!' | '\n' | ';') && actual.trim().chars().count() > 1 {
            v.push(std::mem::take(&mut actual).trim().to_string());
        }
    }
    if !actual.trim().is_empty() {
        v.push(actual.trim().to_string());
    }
    v.retain(|s| s.chars().any(char::is_alphanumeric));
    v
}

enum Orden {
    /// Texto y la «generación» en que se pidió: callar sube la generación y así se
    /// descarta todo lo que estaba en cola, no solo la frase en curso.
    Decir(String, u64),
    /// Seguir con la lectura en curso (las oraciones que faltan de `Voz::lectura`).
    Leer(u64),
    Pitido,
    Configurar { voz: String, velocidad: f32 },
}

/// Voz en un hilo propio: sintetiza oración por oración y reproduce. `hablando` sirve
/// para que el micrófono ignore lo que dice la propia app.
#[derive(Clone)]
pub struct Voz {
    tx: Sender<Orden>,
    pub hablando: Arc<AtomicBool>,
    callar: Arc<AtomicBool>,
    generacion: Arc<std::sync::atomic::AtomicU64>,
    /// Lo último que se mandó a decir: si el micrófono oye «silencio» y la app lo estaba
    /// diciendo, no es el usuario pidiendo que calle.
    pub dicho: Arc<std::sync::Mutex<String>>,
    /// Lectura larga (un archivo, una página): las oraciones que faltan. Callar la deja en la
    /// oración que iba y «sigue leyendo» la retoma desde ahí.
    lectura: Arc<Mutex<VecDeque<String>>>,
    /// La lectura espera a que se diga la respuesta del asistente para empezar.
    lectura_lista: Arc<AtomicBool>,
}

/// Carga el sintetizador si hace falta (bajando la voz la primera vez). `false` si no se pudo.
fn asegurar(sint: &mut Option<Sintetizador>, clave: &str, vel: f32, avisar: &impl Fn(String)) -> bool {
    if sint.is_some() {
        return true;
    }
    if let Some(m) = falta(clave) {
        avisar(format!("Descargando la voz {m}…"));
        if let Err(e) = descargar(clave, |_| {}) {
            avisar(format!("no pude bajar la voz: {e:#}"));
            return false;
        }
    }
    match Sintetizador::cargar(clave, vel) {
        Ok(s) => {
            *sint = Some(s);
            true
        }
        Err(e) => {
            avisar(format!("voz: {e:#}"));
            false
        }
    }
}

impl Voz {
    pub fn iniciar(voz: String, velocidad: f32, avisar: impl Fn(String) + Send + 'static) -> Self {
        let (tx, rx) = unbounded::<Orden>();
        let hablando = Arc::new(AtomicBool::new(false));
        let callar = Arc::new(AtomicBool::new(false));
        let generacion = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let dicho: Arc<Mutex<String>> = Default::default();
        let lectura: Arc<Mutex<VecDeque<String>>> = Default::default();
        let (h, c, gen_hilo) = (hablando.clone(), callar.clone(), generacion.clone());
        let (dicho_hilo, lectura_hilo) = (dicho.clone(), lectura.clone());
        std::thread::Builder::new()
            .name("voz".into())
            .spawn(move || {
                let mut clave = voz;
                let mut vel = velocidad;
                let mut sint: Option<Sintetizador> = None;
                for orden in rx {
                    match orden {
                        Orden::Configurar { voz, velocidad } => {
                            if voz != clave || velocidad != vel {
                                sint = None;
                            }
                            clave = voz;
                            vel = velocidad;
                        }
                        Orden::Pitido => {
                            // dos tonos cortos, sin TTS: respuesta inmediata al despertar
                            let sr = 16000;
                            let mut m = Vec::new();
                            for (f, ms) in [(880.0f32, 90), (1320.0, 110)] {
                                let n = sr * ms / 1000;
                                m.extend((0..n).map(|i| {
                                    let env = (i.min(n - i) as f32 / 160.0).min(1.0);
                                    0.25 * env * (2.0 * std::f32::consts::PI * f * i as f32 / sr as f32).sin()
                                }));
                            }
                            h.store(true, Ordering::Relaxed);
                            let _ = reproducir(&m, sr as i32, &c);
                            h.store(false, Ordering::Relaxed);
                        }
                        Orden::Decir(texto, g) => {
                            if g != gen_hilo.load(Ordering::Relaxed) {
                                continue; // se pidió callar después de encolarlo
                            }
                            if !asegurar(&mut sint, &clave, vel, &avisar) {
                                continue;
                            }
                            c.store(false, Ordering::Relaxed);
                            h.store(true, Ordering::Relaxed);
                            for o in oraciones(&texto) {
                                if c.load(Ordering::Relaxed) || g != gen_hilo.load(Ordering::Relaxed) {
                                    break;
                                }
                                match sint.as_ref().unwrap().generar(&o) {
                                    Ok((m, sr)) => {
                                        if let Err(e) = reproducir(&m, sr, &c) {
                                            avisar(format!("altavoz: {e:#}"));
                                            break;
                                        }
                                    }
                                    Err(e) => avisar(format!("voz: {e:#}")),
                                }
                            }
                            h.store(false, Ordering::Relaxed);
                        }
                        Orden::Leer(g) => {
                            if g != gen_hilo.load(Ordering::Relaxed) || !asegurar(&mut sint, &clave, vel, &avisar) {
                                continue;
                            }
                            c.store(false, Ordering::Relaxed);
                            h.store(true, Ordering::Relaxed);
                            loop {
                                let Some(o) = lectura_hilo.lock().unwrap().front().cloned() else { break };
                                if c.load(Ordering::Relaxed) || g != gen_hilo.load(Ordering::Relaxed) {
                                    break;
                                }
                                // lo que se va leyendo, para no tomar por «cállate» una palabra del texto
                                {
                                    let mut d = dicho_hilo.lock().unwrap();
                                    d.push(' ');
                                    d.push_str(&o.to_lowercase());
                                    let sobra = d.chars().count().saturating_sub(4000);
                                    if sobra > 0 {
                                        *d = d.chars().skip(sobra).collect();
                                    }
                                }
                                match sint.as_ref().unwrap().generar(&o) {
                                    Ok((m, sr)) => {
                                        if let Err(e) = reproducir(&m, sr, &c) {
                                            avisar(format!("altavoz: {e:#}"));
                                            break;
                                        }
                                    }
                                    Err(e) => avisar(format!("voz: {e:#}")),
                                }
                                // interrumpida a media oración: se queda para retomarla completa
                                if c.load(Ordering::Relaxed) || g != gen_hilo.load(Ordering::Relaxed) {
                                    break;
                                }
                                lectura_hilo.lock().unwrap().pop_front();
                            }
                            h.store(false, Ordering::Relaxed);
                        }
                    }
                }
            })
            .expect("hilo de voz");
        Self { tx, hablando, callar, generacion, dicho, lectura, lectura_lista: Default::default() }
    }

    pub fn decir(&self, texto: impl Into<String>) {
        let t = para_hablar(&texto.into());
        if !t.trim().is_empty() {
            let mut d = self.dicho.lock().unwrap();
            d.push(' ');
            d.push_str(&t.to_lowercase());
            let sobra = d.chars().count().saturating_sub(4000);
            if sobra > 0 {
                *d = d.chars().skip(sobra).collect();
            }
            drop(d);
            let _ = self.tx.send(Orden::Decir(t, self.generacion.load(Ordering::Relaxed)));
        }
    }

    /// Deja lista una lectura larga; empieza con `empezar_lectura`, después de que el asistente
    /// diga su respuesta (si no, la respuesta se oiría al final del documento).
    pub fn preparar_lectura(&self, texto: &str) {
        let v: VecDeque<String> = oraciones(texto).iter().map(|o| para_hablar(o)).filter(|o| o.chars().any(char::is_alphanumeric)).collect();
        *self.lectura.lock().unwrap() = v;
        self.lectura_lista.store(true, Ordering::Relaxed);
    }

    /// Empieza (o retoma) la lectura preparada, si hay una.
    pub fn empezar_lectura(&self) {
        if self.lectura_lista.swap(false, Ordering::Relaxed) && !self.lectura.lock().unwrap().is_empty() {
            let _ = self.tx.send(Orden::Leer(self.generacion.load(Ordering::Relaxed)));
        }
    }

    /// «Sigue leyendo»: prepara la lectura interrumpida para retomarla. `false` si no quedaba nada.
    pub fn seguir_lectura(&self) -> bool {
        let hay = !self.lectura.lock().unwrap().is_empty();
        if hay {
            self.lectura_lista.store(true, Ordering::Relaxed);
        }
        hay
    }

    pub fn pitido(&self) {
        let _ = self.tx.send(Orden::Pitido);
    }

    /// Calla lo que esté diciendo y descarta todo lo pendiente.
    pub fn callar(&self) {
        self.generacion.fetch_add(1, Ordering::Relaxed);
        self.callar.store(true, Ordering::Relaxed);
    }

    pub fn configurar(&self, voz: &str, velocidad: f32) {
        let _ = self.tx.send(Orden::Configurar { voz: voz.to_string(), velocidad });
    }
}

/// Reproduce y bloquea hasta terminar (o hasta que `callar` se active).
pub fn reproducir(muestras: &[f32], sr: i32, callar: &AtomicBool) -> Result<()> {
    let dev = cpal::default_host().default_output_device().context("no hay altavoz")?;
    let sup = dev.default_output_config()?;
    let cfg = sup.config();
    let tasa = cfg.sample_rate as i32;
    let canales = cfg.channels as usize;
    let datos: Vec<f32> = if tasa == sr {
        muestras.to_vec()
    } else {
        LinearResampler::create(sr, tasa).context("remuestreo")?.resample(muestras, true)
    };
    let total = datos.len();
    let datos = Arc::new(datos);
    let pos = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (d, p) = (datos.clone(), pos.clone());
    let escribir = move |out: &mut [f32]| {
        for marco in out.chunks_mut(canales) {
            let i = p.fetch_add(1, Ordering::Relaxed);
            let v = d.get(i).copied().unwrap_or(0.0);
            marco.iter_mut().for_each(|s| *s = v);
        }
    };
    let stream = match sup.sample_format() {
        cpal::SampleFormat::F32 => dev.build_output_stream::<f32, _, _>(cfg, move |o, _| escribir(o), |e| eprintln!("altavoz: {e}"), None)?,
        cpal::SampleFormat::I16 => {
            let mut tmp = Vec::new();
            dev.build_output_stream::<i16, _, _>(
                cfg,
                move |o, _| {
                    tmp.resize(o.len(), 0.0);
                    escribir(&mut tmp);
                    o.iter_mut().zip(&tmp).for_each(|(s, v)| *s = (v.clamp(-1.0, 1.0) * 32767.0) as i16);
                },
                |e| eprintln!("altavoz: {e}"),
                None,
            )?
        }
        f => bail!("formato de salida no soportado: {f:?}"),
    };
    stream.play()?;
    while pos.load(Ordering::Relaxed) < total + tasa as usize / 10 {
        if callar.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::para_voz;

    #[test]
    fn limpia_para_voz() {
        assert_eq!(para_voz("Guardé el script en /home/ellaguno/ultimos_accesos.sh y lo probé."), "Guardé el script en ultimos accesos.sh y lo probé.");
        assert_eq!(para_voz(r"Guardé el script en C:\Users\eduardo\ultimos_accesos.ps1 y lo probé."), "Guardé el script en ultimos accesos.ps1 y lo probé.");
        assert_eq!(para_voz("Ejecuta `~/ultimos_accesos.sh 2 | head -50` para verlo."), "Ejecuta ultimos accesos.sh para verlo.");
        assert_eq!(para_voz("Mira https://es.wikipedia.org/wiki/Amparo, ahí está."), "Mira un enlace a es.wikipedia.org, ahí está.");
        assert_eq!(para_voz("Hecho:\n```bash\nls -la $HOME\n```\nListo."), "Hecho: Listo.");
        assert_eq!(para_voz("**Importante**: el paso → siguiente"), "Importante: el paso a siguiente");
        assert_eq!(para_voz("Juárez & Díaz"), "Juárez y Díaz");
    }
}
