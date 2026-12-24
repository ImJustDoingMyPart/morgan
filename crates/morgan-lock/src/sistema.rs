//! Los datos de estado del greeter (red, batería, teclado), que se piden al bus del sistema por
//! su cuenta: antes del login no hay morgan ni sesión que le deje una foto, y estos tres servicios
//! (NetworkManager, UPower, systemd-localed) contestan a cualquier usuario. El clima, la
//! reproducción y los avisos son de una sesión y acá no existen.
//! Lo del reproductor de este módulo es del bloqueo, por el bus de la sesión. Lo que no contesta (una PC sin
//! batería, un servicio caído) queda fuera de la foto y su fila no aparece.

use std::collections::HashMap;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use futures_lite::StreamExt;
use morgan_ipc::foto::{Bateria, Foto, Red, Reproduccion};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream, Proxy};

const UPOWER: &str = "org.freedesktop.UPower";
const NM: &str = "org.freedesktop.NetworkManager";
const LOCALED: &str = "org.freedesktop.locale1";

/// `Type` de UPower para una batería de la máquina (no la de un mouse o un UPS).
const TIPO_BATERIA: u32 = 2;
/// `State` de una conexión activa de NetworkManager: activada.
const ACTIVADA: u32 = 2;

/// La foto del sistema. Bloquea hasta que contesten los servicios: el greeter la pide desde un
/// hilo aparte y su primera pantalla no la espera.
pub fn tomar() -> Foto {
    futures_lite::future::block_on(foto())
}

async fn foto() -> Foto {
    let conn = match Connection::system().await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("morgan-greet: estado del sistema: {e}");
            return Foto::default();
        }
    };
    let (red, (bateria, teclado)) = futures_lite::future::zip(
        red(&conn),
        futures_lite::future::zip(bateria(&conn), teclado(&conn)),
    )
    .await;
    Foto {
        red,
        bateria,
        teclado,
        ..Foto::default()
    }
}

const MPRIS: &str = "org.mpris.MediaPlayer2.";
const RUTA_MPRIS: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

/// Llama a `metodo` en el reproductor que muestra la tarjeta. Bloquea hasta que contesta; se
/// llama desde un hilo aparte. Solo el bus de la sesión: en el greeter no hay.
pub fn reproductor(metodo: &str) {
    let r: zbus::Result<()> = futures_lite::future::block_on(async {
        let c = Connection::session().await?;
        if let Some((nombre, _)) = actual(&c).await? {
            jugador(&c, &nombre).await?.call_method(metodo, &()).await?;
        }
        Ok(())
    });
    if let Err(e) = r {
        eprintln!("morgan-lock: reproductor: {metodo}: {e}");
    }
}

/// Avisa lo que suena cada vez que cambia, hasta que `avisar` devuelve `false`. No vuelve: es
/// para un hilo propio.
pub fn seguir_reproductor(mut avisar: impl FnMut(Option<Reproduccion>) -> bool) {
    let r: zbus::Result<()> = futures_lite::future::block_on(async {
        let c = Connection::session().await?;
        // Las propiedades de cualquier reproductor y los que aparecen o se van.
        let props = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .path(RUTA_MPRIS)?
            .interface("org.freedesktop.DBus.Properties")?
            .build();
        let duenos = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg0ns("org.mpris.MediaPlayer2")?
            .build();
        let mut senales = MessageStream::for_match_rule(props, &c, Some(64))
            .await?
            .or(MessageStream::for_match_rule(duenos, &c, Some(64)).await?);
        let mut previo = None;
        loop {
            let nuevo = actual(&c).await?.map(|(_, r)| r);
            if previo.as_ref() != Some(&nuevo) {
                if !avisar(nuevo.clone()) {
                    return Ok(());
                }
                previo = Some(nuevo);
            }
            if senales.next().await.is_none() {
                return Ok(());
            }
            // Un cambio de tema llega en varias señales: se lee una vez.
            std::thread::sleep(std::time::Duration::from_millis(30));
            while let Some(Some(_)) = futures_lite::future::poll_once(senales.next()).await {}
        }
    });
    if let Err(e) = r {
        eprintln!("morgan-lock: reproductor: {e}");
    }
}

async fn jugador<'a>(c: &Connection, nombre: &'a str) -> zbus::Result<Proxy<'a>> {
    zbus::proxy::Builder::<Proxy>::new(c)
        .destination(nombre)?
        .path(RUTA_MPRIS)?
        .interface(PLAYER)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

/// El reproductor que se muestra, con el criterio de morgan: el que está sonando, si no el
/// pausado, si no el primero por nombre de bus; uno sin título ni artista no cuenta.
async fn actual(c: &Connection) -> zbus::Result<Option<(String, Reproduccion)>> {
    let bus = Proxy::new(
        c,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .await?;
    let mut nombres: Vec<String> = bus.call("ListNames", &()).await?;
    nombres.sort();
    let mut mejor: Option<(u8, String, Reproduccion)> = None;
    for n in nombres {
        if !n.starts_with(MPRIS) || n == "org.mpris.MediaPlayer2.playerctld" {
            continue;
        }
        let Ok(p) = jugador(c, &n).await else {
            continue;
        };
        let meta: HashMap<String, OwnedValue> =
            p.get_property("Metadata").await.unwrap_or_default(); // no-tr
        let Some((titulo, artista)) = textos(&meta) else {
            continue;
        };
        let estado: String = p.get_property("PlaybackStatus").await.unwrap_or_default();
        let orden = match estado.as_str() {
            "Playing" => 0, // no-tr
            "Paused" => 1,  // no-tr
            _ => 2,
        };
        if mejor.as_ref().is_some_and(|m| m.0 <= orden) {
            continue;
        }
        let r = Reproduccion {
            titulo,
            artista,
            reproduciendo: orden == 0,
            puede_anterior: p.get_property("CanGoPrevious").await.unwrap_or(false),
            puede_siguiente: p.get_property("CanGoNext").await.unwrap_or(false),
            caratula: caratula(&meta),
        };
        drop(p);
        mejor = Some((orden, n, r));
    }
    Ok(mejor.map(|(_, n, r)| (n, r)))
}

fn texto<'a>(meta: &'a HashMap<String, OwnedValue>, clave: &str) -> Option<&'a str> {
    let v = meta.get(clave)?;
    <&str>::try_from(&**v).ok().map(str::trim).filter(|t| !t.is_empty())
}

/// Título y «artista - álbum», como el centro de control.
fn textos(meta: &HashMap<String, OwnedValue>) -> Option<(String, String)> {
    let primero = |k: &str| {
        let v = Value::from(meta.get(k)?.try_clone().ok()?);
        <Vec<String>>::try_from(v)
            .ok()?
            .into_iter()
            .map(|a| a.trim().to_owned())
            .find(|a| !a.is_empty())
    };
    let artista = primero("xesam:artist").or_else(|| primero("xesam:albumArtist"));
    let Some(titulo) = texto(meta, "xesam:title") else {
        return artista.map(|a| (a, String::new()));
    };
    let subtitulo = match (artista, texto(meta, "xesam:album")) {
        (Some(a), Some(al)) => format!("{a} - {al}"), // no-tr
        (a, al) => a.or(al.map(str::to_owned)).unwrap_or_default(),
    };
    Some((titulo.to_owned(), subtitulo))
}

/// Solo las locales: una dirección de internet no se baja desde el bloqueo.
fn caratula(meta: &HashMap<String, OwnedValue>) -> Option<PathBuf> {
    ruta_de(texto(meta, "mpris:artUrl")?)
}

/// `file:///a%20b` es `/a b`.
fn ruta_de(url: &str) -> Option<PathBuf> {
    let mut b = url.strip_prefix("file://")?.bytes();
    let mut fuera = Vec::new();
    while let Some(c) = b.next() {
        if c != b'%' {
            fuera.push(c);
            continue;
        }
        let hex = [b.next()?, b.next()?];
        fuera.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(fuera)))
}

async fn proxy<'a>(
    c: &'a Connection,
    dest: &'a str,
    ruta: &'a str,
    i: &'a str,
) -> Option<Proxy<'a>> {
    Proxy::new(c, dest, ruta, i).await.ok()
}

async fn bateria(c: &Connection) -> Option<Bateria> {
    let p = proxy(
        c,
        UPOWER,
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
    )
    .await?;
    bateria_de(
        p.get_property("IsPresent").await.ok()?,
        p.get_property("Type").await.ok()?,       // no-tr
        p.get_property("State").await.ok()?,      // no-tr
        p.get_property("Percentage").await.ok()?, // no-tr
    )
}

/// El resumen de UPower como lo muestra el bloqueo: presente, de batería de la máquina, y
/// «cargando» solo con `State` 1.
fn bateria_de(presente: bool, tipo: u32, estado: u32, porcentaje: f64) -> Option<Bateria> {
    (presente && tipo == TIPO_BATERIA).then(|| Bateria {
        porcentaje: porcentaje.round().clamp(0.0, 100.0) as u8,
        cargando: estado == 1,
    })
}

/// La primera conexión activa de Wi-Fi o cable, con su nombre.
async fn red(c: &Connection) -> Option<Red> {
    let nm = proxy(c, NM, "/org/freedesktop/NetworkManager", NM).await?;
    let activas: Vec<OwnedObjectPath> = nm.get_property("ActiveConnections").await.ok()?;
    for ruta in activas {
        let Some(a) = proxy(
            c,
            NM,
            ruta.as_str(),
            "org.freedesktop.NetworkManager.Connection.Active",
        )
        .await
        else {
            continue;
        };
        let (Ok(estado), Ok(tipo), Ok(nombre)) = (
            a.get_property::<u32>("State").await,   // no-tr
            a.get_property::<String>("Type").await, // no-tr
            a.get_property::<String>("Id").await,   // no-tr
        ) else {
            continue;
        };
        if let Some(r) = red_de(estado, &tipo, nombre) {
            return Some(r);
        }
    }
    None
}

fn red_de(estado: u32, tipo: &str, nombre: String) -> Option<Red> {
    let wifi = match tipo {
        "802-11-wireless" => true,
        "802-3-ethernet" => false,
        _ => return None,
    };
    (estado == ACTIVADA && !nombre.is_empty()).then_some(Red { nombre, wifi })
}

/// La distribución de `systemd-localed` («latam»), con la variante si la hay.
async fn teclado(c: &Connection) -> Option<String> {
    let p = proxy(c, LOCALED, "/org/freedesktop/locale1", LOCALED).await?;
    teclado_de(
        &p.get_property::<String>("X11Layout").await.ok()?,
        &p.get_property::<String>("X11Variant")
            .await
            .unwrap_or_default(),
    )
}

fn teclado_de(layout: &str, variante: &str) -> Option<String> {
    let layout = layout.trim();
    if layout.is_empty() {
        return None;
    }
    let variante = variante.trim();
    Some(if variante.is_empty() {
        layout.to_owned()
    } else {
        format!("{layout}-{variante}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_caratula_es_local_y_sin_escapes() {
        assert_eq!(ruta_de("file:///tmp/con%20espacio.jpg"), Some("/tmp/con espacio.jpg".into()));
        assert_eq!(ruta_de("https://x/y.jpg"), None);
    }

    #[test]
    fn la_bateria_es_la_de_la_maquina_y_cargando_es_el_estado_1() {
        assert_eq!(
            bateria_de(true, 2, 1, 69.6),
            Some(Bateria {
                porcentaje: 70,
                cargando: true
            })
        );
        assert_eq!(bateria_de(true, 2, 2, 120.0).unwrap().porcentaje, 100);
        assert!(!bateria_de(true, 2, 4, 100.0).unwrap().cargando);
        // Una PC de escritorio, o el DisplayDevice de un mouse.
        assert_eq!(bateria_de(false, 2, 2, 0.0), None);
        assert_eq!(bateria_de(true, 3, 2, 50.0), None);
    }

    #[test]
    fn la_red_es_wifi_o_cable_y_activada() {
        let r = |e, t: &str| red_de(e, t, "casa".into());
        assert_eq!(
            r(2, "802-11-wireless"),
            Some(Red {
                nombre: "casa".into(),
                wifi: true
            })
        );
        assert_eq!(r(2, "802-3-ethernet").map(|r| r.wifi), Some(false));
        assert_eq!(r(1, "802-3-ethernet"), None);
        assert_eq!(r(2, "wireguard"), None);
        assert_eq!(red_de(2, "802-3-ethernet", String::new()), None);
    }

    #[test]
    fn el_teclado_lleva_la_variante_si_la_hay() {
        assert_eq!(teclado_de("latam", "").as_deref(), Some("latam"));
        assert_eq!(teclado_de("us", "intl").as_deref(), Some("us-intl"));
        assert_eq!(teclado_de("", "intl"), None);
    }

    /// Contra el bus real de esta máquina: `cargo test -p morgan-lock -- --ignored sistema --nocapture`.
    #[test]
    #[ignore]
    fn el_bus_real_contesta() {
        let f = tomar();
        eprintln!("{f:?}");
        assert!(f.teclado.is_some());
    }
}
