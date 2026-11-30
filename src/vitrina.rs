//! Las demás apps de escritorio de Iurefficient, para el panel «Apps» de la ventana: si están
//! instaladas se abren; si no, se instalan con iureapps (o se descarga iureapps).

use std::path::PathBuf;

use anyhow::{Context, Result};
use iurefficient_connect::apps::{self, AppId};

use crate::iconos::Icono;

pub struct AppIure {
    pub nombre: &'static str,
    pub lema: &'static str,
    pub descripcion: &'static str,
    pub icono: Icono,
    /// Las que connect conoce se buscan y se abren con él.
    connect: Option<AppId>,
    /// Ejecutable en Linux y macOS, y nombre del producto (carpeta, `.exe`, `.app` y AppImage).
    bin: &'static str,
    producto: &'static str,
}

pub const APPS: &[AppIure] = &[
    AppIure {
        nombre: "IureDesk",
        lema: "Correo y agenda",
        descripcion: "Correo, calendario, contactos, notas y tareas. IureVoz busca y lee tu correo y te deja dictar correos en él.",
        icono: Icono::Sobre,
        connect: None,
        bin: "iuredesk",
        producto: "IureDesk",
    },
    AppIure {
        nombre: "IureEditor",
        lema: "Editor de Markdown",
        descripcion: "Markdown con diagramas, fórmulas y exportación a PDF y DOCX. IureVoz dicta directo en sus documentos.",
        icono: Icono::Documento,
        connect: Some(AppId::Editor),
        bin: "iureditor",
        producto: "iureditor",
    },
    AppIure {
        nombre: "IureTranscribe",
        lema: "Transcripción y minutas",
        descripcion: "Graba y transcribe juntas en tu equipo y arma resúmenes y minutas. «Graba la junta» la empieza desde IureVoz.",
        icono: Icono::Microfono,
        connect: Some(AppId::Transcribe),
        bin: "iuretranscribe",
        producto: "IureTranscribe",
    },
    AppIure {
        nombre: "IureOCR",
        lema: "OCR de documentos",
        descripcion: "Reconoce el texto de escaneos y fotos y deja PDF buscables. IureVoz le pide OCR y lee sus páginas.",
        icono: Icono::Lupa,
        connect: Some(AppId::Ocr),
        bin: "iureocr",
        producto: "IureOCR",
    },
    AppIure {
        nombre: "IureDav",
        lema: "Unidad de documentos",
        descripcion: "Monta los documentos de Iurefficient como una carpeta más. IureVoz busca, abre y resume sus archivos.",
        icono: Icono::Unidad,
        connect: Some(AppId::Dav),
        bin: "iuredav-app",
        producto: "IureDav",
    },
    AppIure {
        nombre: "IureProject",
        lema: "Gestión de proyectos",
        descripcion: "Planes y diagramas de Gantt, compatible con archivos de Microsoft Project.",
        icono: Icono::Gantt,
        connect: None,
        bin: "iureproject",
        producto: "IureProject",
    },
];

/// iureapps nombra las AppImage con su nombre de catálogo: «iureDesk», «iureProject»…
fn nombre_appimage(producto: &str) -> String {
    let mut n: Vec<char> = producto.chars().collect();
    if let Some(c) = n.get_mut(0) {
        *c = 'i';
    }
    if let Some(c) = n.get_mut(4) {
        *c = c.to_ascii_uppercase();
    }
    n.into_iter().collect()
}

/// Donde iureapps deja las AppImage en Linux.
fn appimage(producto: &str) -> Option<PathBuf> {
    let dir = dirs::home_dir()?.join(".local/share/iureapps/apps");
    [nombre_appimage(producto), producto.to_string(), producto.to_lowercase()]
        .iter()
        .map(|n| dir.join(format!("{n}.AppImage")))
        .find(|p| p.is_file())
}

/// Busca un programa en el PATH y en los lugares donde lo dejan los instaladores.
fn buscar(bin: &str, producto: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{producto}.exe") } else { bin.to_string() };
    let mut c: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join(&exe)).collect()).unwrap_or_default();
    if let Some(h) = dirs::home_dir() {
        c.push(h.join(".local/bin").join(bin));
        c.push(h.join(format!("Applications/{producto}.app/Contents/MacOS/{bin}")));
    }
    c.push(PathBuf::from(format!("/usr/bin/{bin}")));
    c.push(PathBuf::from(format!("/Applications/{producto}.app/Contents/MacOS/{bin}")));
    for var in ["LOCALAPPDATA", "ProgramFiles"] {
        if let Some(b) = std::env::var_os(var).map(PathBuf::from) {
            c.push(b.join("Programs").join(producto).join(&exe));
            c.push(b.join(producto).join(&exe));
        }
    }
    c.into_iter().find(|p| p.is_file()).or_else(|| appimage(producto))
}

impl AppIure {
    /// Dónde está instalada (o `None`).
    pub fn ruta(&self) -> Option<PathBuf> {
        if let Some(id) = self.connect {
            if let Some(p) = apps::locate(apps::def(id)) {
                return Some(p);
            }
        }
        if self.bin == "iuredesk" {
            return crate::desk::localizar();
        }
        buscar(self.bin, self.producto)
    }

    pub fn abrir(&self) -> Result<()> {
        if let Some(id) = self.connect {
            return apps::launch(id, &[]);
        }
        let p = self.ruta().with_context(|| format!("{} no está instalada", self.nombre))?;
        lanzar(p)
    }
}

fn lanzar(p: PathBuf) -> Result<()> {
    let mut cmd = std::process::Command::new(&p);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    cmd.spawn().with_context(|| format!("no pude abrir {}", p.display()))?;
    Ok(())
}

/// iureapps, el lanzador que instala y actualiza las apps de la suite.
pub fn iureapps() -> Option<PathBuf> {
    buscar("iureapps", "iureapps")
}

/// Abre iureapps para instalar una app; sin iureapps, su página de descarga.
pub fn instalar() -> Result<()> {
    match iureapps() {
        Some(p) => lanzar(p),
        None => crate::plataforma::abrir(URL_IUREAPPS),
    }
}

pub const URL_IUREAPPS: &str = "https://github.com/ellaguno/iureapps/releases/latest";

/// Notas de esta versión de IureVoz.
pub fn url_novedades() -> String {
    format!("https://github.com/ellaguno/iurevoz/releases/tag/v{}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn nombres_de_appimage() {
        assert_eq!(super::nombre_appimage("IureDesk"), "iureDesk");
        assert_eq!(super::nombre_appimage("IureProject"), "iureProject");
        assert_eq!(super::nombre_appimage("IureOCR"), "iureOCR");
    }
}
