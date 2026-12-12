//! El motor de temas de morgan.
//!
//! Un tema es un `palette.toml` (curado) o el wallpaper pasado por matugen (`matugen`). Los
//! dos caminos terminan en el mismo `matugen json` con las mismas plantillas, así un tema
//! sale completo para todas las apps por construcción. Se renderiza solo el tema activo, en
//! un directorio fijo (`render`); las apps miran ahí por las integraciones (`integraciones`).
//!
//! Dónde está cada cosa (la primera que exista gana, por nombre):
//!
//! | Qué | Del usuario | Del paquete |
//! |---|---|---|
//! | temas curados | `~/.config/morgan/themes/<tema>/palette.toml` | `<datos>/morgan/themes/…` |
//! | plantillas | `~/.config/morgan/templates/<archivo>` | `<datos>/morgan/templates/…` |
//! | integraciones propias | `~/.config/morgan/themes.toml` | las de `integraciones::PROPIAS` |
//!
//! Los nombres de antes de 0.1.2 (`temas/`, `plantillas/`, `paleta.toml`, `temas.toml`) los
//! renombra `migrar` al arrancar morgan.
//!
//! `<datos>` es `$XDG_DATA_HOME` y después cada `$XDG_DATA_DIRS`. Lo renderizado y el tema
//! activo van en `$XDG_STATE_HOME/morgan/`.

#[macro_use]
extern crate morgan_idioma;

mod integraciones;
pub mod paleta;
mod render;
pub mod revision;

use std::collections::BTreeSet;
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MATUGEN: &str = "matugen";

/// La versión de morgan que renderiza: las plantillas del paquete cambian con ella.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// La paleta del tema propio, embebida: morgan tiene colores aunque no haya nada renderizado.
const PALETA_POR_DEFECTO: &str = include_str!("../../../dist/share/morgan/themes/morgan/palette.toml");

const ROLES_MORGAN: [&str; 9] = [
    "surface_container_low",
    "primary",
    "tertiary",
    "on_surface",
    "on_surface_variant",
    "outline_variant",
    "error",
    "surface",
    "surface_container",
];

/// No se aplica sola a las demás apps: eso les reemplaza archivos de su config.
pub fn colores_por_defecto() -> String {
    let roles = paleta::roles_curado(PALETA_POR_DEFECTO).unwrap_or_default();
    ROLES_MORGAN
        .iter()
        .filter_map(|r| Some(format!("@define-color {r} {};\n", roles.get(*r)?)))
        .collect()
}

#[derive(Clone, Debug)]
pub struct Rutas {
    pub home: PathBuf,
    pub config: PathBuf,
    pub estado: PathBuf,
    pub cache: PathBuf,
    pub datos: Vec<PathBuf>,
}

impl Rutas {
    pub fn del_entorno() -> Rutas {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let var = |v: &str, def: &str| match std::env::var_os(v) {
            Some(p) if Path::new(&p).is_absolute() => PathBuf::from(p),
            _ => home.join(def),
        };
        let mut datos = vec![var("XDG_DATA_HOME", ".local/share")];
        let dirs = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        datos.extend(dirs.split(':').filter(|d| d.starts_with('/')).map(PathBuf::from));
        Rutas {
            config: var("XDG_CONFIG_HOME", ".config"),
            estado: var("XDG_STATE_HOME", ".local/state"),
            cache: var("XDG_CACHE_HOME", ".cache"),
            home,
            datos,
        }
    }

    fn fuentes(&self, sub: &str) -> Vec<PathBuf> {
        let mut v = vec![self.config.join("morgan").join(sub)];
        v.extend(self.datos.iter().map(|d| d.join("morgan").join(sub)));
        v
    }

    /// Fijo: las integraciones apuntan acá para siempre.
    pub fn render(&self) -> PathBuf {
        self.estado.join("morgan/tema")
    }

    fn archivo_activo(&self) -> PathBuf {
        self.estado.join("morgan/tema-activo")
    }

    /// La versión de morgan que renderizó el tema activo.
    fn archivo_version(&self) -> PathBuf {
        self.estado.join("morgan/tema-version")
    }

    fn expandir(&self, ruta: &str) -> PathBuf {
        match ruta.strip_prefix("~/") {
            Some(r) => self.home.join(r),
            None => PathBuf::from(ruta),
        }
    }
}

pub fn catalogo(r: &Rutas) -> Vec<String> {
    let mut v = BTreeSet::new();
    for dir in r.fuentes("themes") {
        let Ok(it) = std::fs::read_dir(&dir) else { continue };
        for e in it.flatten() {
            if e.path().join("palette.toml").is_file()
                && let Some(n) = e.file_name().to_str()
            {
                v.insert(n.to_owned());
            }
        }
    }
    if hay_programa(MATUGEN) {
        v.insert(MATUGEN.to_owned());
    }
    v.into_iter().collect()
}

/// El `palette.toml` de un tema curado, de la primera carpeta de temas que lo tenga.
fn texto_paleta(r: &Rutas, tema: &str) -> Result<String, String> {
    let paleta = r
        .fuentes("themes")
        .into_iter()
        .map(|d| d.join(tema).join("palette.toml"))
        .find(|p| p.is_file())
        .ok_or_else(|| trf!("no existe el tema '{}'", tema))?;
    std::fs::read_to_string(&paleta).map_err(|e| format!("{}: {e}", paleta.display()))
}

/// Lo que el selector de temas necesita saber de cada uno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tema {
    pub nombre: String,
    /// Un tema curado es oscuro o claro por la luminancia de su fondo. Matugen sigue al modo
    /// que se le pide: ahí el campo vale lo que diga la configuración.
    pub oscuro: bool,
    /// El tema del otro modo que lo acompaña (`par` en su `palette.toml`): Everforest oscuro y
    /// Everforest claro, por ejemplo.
    pub par: Option<String>,
}

/// El catálogo con el modo y el par de cada tema; los que no se pueden leer quedan afuera.
pub fn temas(r: &Rutas) -> Vec<Tema> {
    catalogo(r)
        .into_iter()
        .filter_map(|nombre| {
            if nombre == MATUGEN {
                let oscuro = render::modo_matugen(r) != "light";
                return Some(Tema { nombre, oscuro, par: None });
            }
            let texto = texto_paleta(r, &nombre).ok()?;
            let oscuro = paleta::es_oscura(&paleta::roles_curado(&texto).ok()?);
            let par = texto
                .parse::<toml::Table>()
                .ok()?
                .get("par")
                .and_then(toml::Value::as_str)
                .map(str::to_owned);
            Some(Tema { nombre, oscuro, par })
        })
        .collect()
}

/// A qué tema pasar cuando se elige un modo. Matugen sigue siendo Matugen (se regenera en el
/// modo nuevo); un curado pasa a su par; sin par, a Matugen si hay, y si no, al primero del
/// modo pedido. `None` si ya está en ese modo o no hay a dónde ir.
pub fn tema_para_modo(temas: &[Tema], activo: &str, oscuro: bool) -> Option<String> {
    let actual = temas.iter().find(|t| t.nombre == activo);
    match actual {
        Some(t) if t.nombre == MATUGEN => return Some(MATUGEN.to_owned()),
        Some(t) if t.oscuro == oscuro => return None,
        _ => {}
    }
    let par = actual
        .and_then(|t| t.par.as_deref())
        .and_then(|p| temas.iter().find(|t| t.nombre == p && t.oscuro == oscuro));
    par.or_else(|| temas.iter().find(|t| t.nombre == MATUGEN))
        .or_else(|| temas.iter().find(|t| t.oscuro == oscuro))
        .map(|t| t.nombre.clone())
}

pub fn activo(r: &Rutas) -> String {
    std::fs::read_to_string(r.archivo_activo())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

#[derive(Debug, Default)]
pub struct Informe {
    pub avisos: Vec<String>,
}

pub fn aplicar(r: &Rutas, tema: &str, imagen: Option<&Path>) -> Result<Informe, String> {
    let _lock = Lock::tomar(r)?;
    let (datos, oscuro) = if tema == MATUGEN {
        (render::datos_matugen(r, imagen)?, render::modo_matugen(r) != "light")
    } else {
        let texto = texto_paleta(r, tema)?;
        let roles = paleta::roles_curado(&texto).map_err(|e| format!("{tema}: {e}"))?; // no-tr
        (paleta::json_curado(&roles), paleta::es_oscura(&roles))
    };
    let plantillas = render::plantillas(r);
    if plantillas.is_empty() {
        return Err(tr!("no hay plantillas (~/.config/morgan/templates)").into());
    }
    render::renderizar(r, &plantillas, &datos)?;
    escribir(&r.archivo_activo(), &format!("{tema}\n"))?;
    escribir(&r.archivo_version(), &format!("{VERSION}\n"))?;
    let base = integraciones::base_gtk(r, oscuro);
    let mut inf = integraciones::desplegar(r);
    if let Err(e) = base {
        inf.avisos.push(e);
    }
    integraciones::esquema(r, oscuro, &mut inf);
    if !oscuro {
        revisar_propias(r, &plantillas, &mut inf);
    }
    Ok(inf)
}

/// Con un tema claro, las plantillas del usuario que escriben con un color que no tiene piso
/// (`revision.rs`): las del paquete las controla un test; las propias, este aviso.
fn revisar_propias(r: &Rutas, plantillas: &std::collections::BTreeMap<String, PathBuf>, inf: &mut Informe) {
    let propias = r.fuentes("templates").swap_remove(0);
    for ruta in plantillas.values() {
        if !ruta.starts_with(&propias) {
            continue;
        }
        let problemas = std::fs::read_to_string(ruta).map(|t| revision::problemas(&t)).unwrap_or_default();
        if let Some(primero) = problemas.first() {
            inf.avisos.push(trf!(
                "{}: puede no leerse con un tema claro (línea {}; {} en total)",
                ruta.display(),
                primero,
                problemas.len()
            ));
        }
    }
}

pub fn recargar(r: &Rutas) -> Result<Informe, String> {
    match activo(r).as_str() {
        "" => Err(tr!("no hay un tema activo").into()),
        t => aplicar(r, t, None),
    }
}

/// Al arrancar: vuelve a renderizar el tema activo si lo renderizó otra versión de morgan.
/// Lo que cambia en una plantilla del paquete (un color nuevo para Umbriel, por ejemplo)
/// llega así con la actualización, sin esperar a que el usuario cambie de fondo o de tema.
pub fn al_dia(r: &Rutas) -> Result<Option<Informe>, String> {
    let renderizada = std::fs::read_to_string(r.archivo_version()).unwrap_or_default();
    if !hay_que_renderizar(&activo(r), renderizada.trim()) {
        return Ok(None);
    }
    recargar(r).map(Some)
}

/// Sin tema activo no se renderiza nada: el primero lo elige el usuario. Sin versión
/// anotada (lo renderizó una versión de antes de anotarla) se renderiza.
fn hay_que_renderizar(activo: &str, renderizada: &str) -> bool {
    !activo.is_empty() && renderizada != VERSION
}

pub fn wallpaper(r: &Rutas, imagen: Option<&Path>) -> Result<Option<Informe>, String> {
    if activo(r) != MATUGEN {
        return Ok(None);
    }
    aplicar(r, MATUGEN, imagen).map(Some)
}

fn hay_programa(nombre: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(nombre).is_file()))
}

/// Escribe sin reemplazar el archivo: si es un symlink, sigue siéndolo.
fn escribir(ruta: &Path, texto: &str) -> Result<(), String> {
    if let Some(d) = ruta.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(ruta, texto).map_err(|e| format!("{}: {e}", ruta.display()))
}

/// Lanza un comando sin esperarlo ni heredarle la salida: el aviso sigue aunque quien
/// aplicó ya haya terminado.
fn lanzar(args: &[impl AsRef<std::ffi::OsStr>]) -> io::Result<()> {
    let (prog, resto) = args.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    Command::new(prog)
        .args(resto)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
}

/// Un cambio de tema a la vez: un wallpaper que cambia mientras se elige un tema no deja
/// las apps a medias entre los dos.
struct Lock(#[allow(dead_code)] std::fs::File);

impl Lock {
    fn tomar(r: &Rutas) -> Result<Lock, String> {
        let ruta = r.estado.join("morgan/tema.lock");
        let _ = std::fs::create_dir_all(r.estado.join("morgan"));
        let f = std::fs::File::create(&ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
        // SAFETY: flock sobre un descriptor abierto que vive lo que vive `Lock`.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(format!("{}: {}", ruta.display(), io::Error::last_os_error()));
        }
        Ok(Lock(f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_renderiza_de_nuevo_solo_con_otra_version() {
        assert!(!hay_que_renderizar("", "0.0.1"), "sin tema activo no");
        assert!(!hay_que_renderizar("matugen", VERSION), "misma versión no");
        assert!(hay_que_renderizar("matugen", "0.0.1"), "otra versión sí");
        assert!(hay_que_renderizar("morgan", ""), "sin versión anotada sí");
    }

    #[test]
    fn los_colores_por_defecto_cubren_la_plantilla_de_morgan() {
        let css = colores_por_defecto();
        assert_eq!(css.lines().count(), ROLES_MORGAN.len(), "la paleta resuelve todo");
        let plantilla = include_str!("../../../dist/share/morgan/templates/morgan.css");
        let pedidos: Vec<&str> = plantilla
            .split("{{colors.")
            .skip(1)
            .filter_map(|t| t.split('.').next())
            .collect();
        assert!(!pedidos.is_empty());
        for r in pedidos {
            assert!(css.contains(&format!("@define-color {r} #")), "falta {r}");
        }
    }
    #[test]
    fn el_modo_lleva_al_par_o_a_matugen() {
        let t = |n: &str, oscuro, par: Option<&str>| Tema { nombre: n.into(), oscuro, par: par.map(Into::into) };
        let temas = [
            t("everforest", true, Some("everforest-light")),
            t("everforest-light", false, Some("everforest")),
            t("nord", true, None),
            t("solarized-light", false, None),
            t(MATUGEN, true, None),
        ];
        let a = |activo, oscuro| tema_para_modo(&temas, activo, oscuro);
        assert_eq!(a("everforest", false).as_deref(), Some("everforest-light"));
        assert_eq!(a("everforest-light", true).as_deref(), Some("everforest"));
        // Sin par: Matugen, que se genera en el modo pedido.
        assert_eq!(a("nord", false).as_deref(), Some(MATUGEN));
        assert_eq!(a("solarized-light", true).as_deref(), Some(MATUGEN));
        // Matugen se queda en Matugen, y un curado ya en ese modo no se toca.
        assert_eq!(a(MATUGEN, false).as_deref(), Some(MATUGEN));
        assert_eq!(a("nord", true), None);
        // Sin Matugen instalado, el primero del modo.
        assert_eq!(tema_para_modo(&temas[..4], "nord", false).as_deref(), Some("everforest-light"));
        // Sin tema activo, a Matugen.
        assert_eq!(a("", false).as_deref(), Some(MATUGEN));
    }
}
