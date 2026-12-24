//! La foto de datos del bloqueo (etapa 3 de las tarjetas): morgan la escribe en
//! `$XDG_RUNTIME_DIR` mientras arranca `morgan-lock`, que la lee cuando está (`ESPERA`). Lo
//! único que el bloqueo sigue por su cuenta es el reproductor, que cambia con la pantalla
//! bloqueada (el greeter no tiene sesión). Lo que falta
//! en la foto es una tarjeta o una fila que no aparece.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

/// Una foto más vieja que esto es de un bloqueo anterior: no se muestra.
pub const CADUCA: Duration = Duration::from_secs(120);
/// Cuánto después de empezar se sigue mostrando un evento (la agenda no trae cuándo termina).
pub const EN_CURSO: i64 = 10 * 60;
/// Cuánto la busca el bloqueo, ya en pantalla: un poco más de lo que morgan tarda como mucho.
pub const ESPERA: Duration = Duration::from_secs(2);
const ARCHIVO: &str = "morgan-lock-foto.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Foto {
    pub red: Option<Red>,
    pub bateria: Option<Bateria>,
    /// La distribución del teclado, como la da el sistema («latam»).
    pub teclado: Option<String>,
    pub clima: Option<Clima>,
    pub reproduccion: Option<Reproduccion>,
    /// Cuántas notificaciones hay por app, sin su contenido: en el bloqueo no se lee nada.
    pub avisos: Vec<Aviso>,
    /// Los próximos eventos de la agenda, en orden. El bloqueo dice «mañana» o la hora según
    /// cuándo se mira, y deja de mostrar el que ya pasó.
    pub agenda: Vec<Evento>,
    /// Quiénes frenan la suspensión por inactividad (vacío: se suspende como siempre).
    pub sin_suspender: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evento {
    /// Segundos desde la época.
    pub inicio: i64,
    pub dia_entero: bool,
    /// Vacío si el usuario no quiere que se lean en el bloqueo.
    pub titulo: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Red {
    pub nombre: String,
    pub wifi: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bateria {
    pub porcentaje: u8,
    pub cargando: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clima {
    pub glifo: String,
    pub descripcion: String,
    /// Con la unidad, «24°»; vacía si no hay dato de esta hora.
    pub temperatura: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reproduccion {
    pub titulo: String,
    pub artista: String,
    pub reproduciendo: bool,
    #[serde(default)]
    pub puede_anterior: bool,
    #[serde(default)]
    pub puede_siguiente: bool,
    /// La ruta local de la carátula, si el reproductor publica una.
    #[serde(default)]
    pub caratula: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aviso {
    pub app: String,
    pub cuantas: u32,
}

pub fn ruta() -> Option<PathBuf> {
    ruta_en(std::env::var_os("XDG_RUNTIME_DIR")?.into())
}

fn ruta_en(dir: PathBuf) -> Option<PathBuf> {
    (!dir.as_os_str().is_empty()).then(|| dir.join(ARCHIVO))
}

/// Con permiso 0600 y por un temporal: el bloqueo nunca lee una foto a medias.
pub fn escribir(foto: &Foto, ruta: &Path) -> std::io::Result<()> {
    let tmp = ruta.with_extension("tmp");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(serde_json::to_string(foto)?.as_bytes())?;
    drop(f);
    std::fs::rename(tmp, ruta)
}

/// `None` si no hay, si es vieja o si no se entiende.
pub fn leer(ruta: &Path) -> Option<Foto> {
    let edad = SystemTime::now().duration_since(std::fs::metadata(ruta).ok()?.modified().ok()?);
    if edad.is_ok_and(|e| e > CADUCA) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(ruta).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn completa() -> Foto {
        Foto {
            red: Some(Red {
                nombre: "casa".into(),
                wifi: true,
            }),
            bateria: Some(Bateria {
                porcentaje: 82,
                cargando: false,
            }),
            teclado: Some("latam".into()),
            clima: Some(Clima {
                glifo: "x".into(),
                descripcion: "Nublado".into(),
                temperatura: "24°".into(),
            }),
            reproduccion: Some(Reproduccion {
                titulo: "a".into(),
                artista: "b".into(),
                reproduciendo: true,
                puede_anterior: true,
                puede_siguiente: false,
                caratula: Some("/tmp/c.png".into()),
            }),
            avisos: vec![Aviso {
                app: "Discord".into(),
                cuantas: 3,
            }],
            agenda: vec![Evento {
                inicio: 1_800_000_000,
                dia_entero: false,
                titulo: "Reunión".into(),
            }],
            sin_suspender: vec!["Caffeine".into()],
        }
    }

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("morgan-foto-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn va_y_vuelve_con_permiso_privado() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("ida");
        let r = ruta_en(d.clone()).unwrap();
        escribir(&completa(), &r).unwrap();
        assert_eq!(leer(&r), Some(completa()));
        assert_eq!(
            std::fs::metadata(&r).unwrap().permissions().mode() & 0o777,
            0o600
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn una_foto_vacia_o_con_campos_nuevos_se_lee() {
        let d = dir("vacia");
        let r = d.join(ARCHIVO);
        std::fs::write(&r, "{}").unwrap();
        assert_eq!(leer(&r), Some(Foto::default()));
        std::fs::write(&r, r#"{"teclado":"es","algo_futuro":1}"#).unwrap();
        assert_eq!(leer(&r).unwrap().teclado.as_deref(), Some("es"));
        std::fs::write(&r, "no es json").unwrap();
        assert_eq!(leer(&r), None);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn una_foto_vieja_no_se_muestra() {
        let d = dir("vieja");
        let r = d.join(ARCHIVO);
        escribir(&completa(), &r).unwrap();
        let vieja = SystemTime::now() - CADUCA - Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&r)
            .unwrap()
            .set_modified(vieja)
            .unwrap();
        assert_eq!(leer(&r), None);
        std::fs::remove_dir_all(d).unwrap();
    }
}
