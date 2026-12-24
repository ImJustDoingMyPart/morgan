//! Los datos de estado del greeter (red, batería, teclado), que se piden al bus del sistema por
//! su cuenta: antes del login no hay morgan ni sesión que le deje una foto, y estos tres servicios
//! (NetworkManager, UPower, systemd-localed) contestan a cualquier usuario. El clima, la
//! reproducción y los avisos son de una sesión y acá no existen. Lo que no contesta (una PC sin
//! batería, un servicio caído) queda fuera de la foto y su fila no aparece.

use morgan_ipc::foto::{Bateria, Foto, Red};
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, Proxy};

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

/// Play o pausa en el reproductor que muestra la tarjeta: el que está sonando, si no el
/// pausado, si no el primero (el mismo criterio de morgan, por nombre de bus). Bloquea hasta
/// que contesta; se llama desde un hilo aparte. Solo el bus de la sesión: en el greeter no hay.
pub fn play_pausa() {
    if let Err(e) = futures_lite::future::block_on(play_pausa_async()) {
        eprintln!("morgan-lock: reproductor: {e}");
    }
}

async fn play_pausa_async() -> zbus::Result<()> {
    const PREFIJO: &str = "org.mpris.MediaPlayer2.";
    let c = Connection::session().await?;
    let bus = Proxy::new(
        &c,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .await?;
    let nombres: Vec<String> = bus.call("ListNames", &()).await?;
    let mut candidatos: Vec<(String, String)> = Vec::new();
    for n in nombres
        .into_iter()
        .filter(|n| n.starts_with(PREFIJO) && n != "org.mpris.MediaPlayer2.playerctld")
    {
        let p = Proxy::new(
            &c,
            n.as_str(),
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
        )
        .await?;
        let estado = p
            .get_property::<String>("PlaybackStatus")
            .await
            .unwrap_or_default();
        candidatos.push((n, estado));
    }
    candidatos.sort();
    let con = |e: &str| candidatos.iter().find(|c| c.1 == e);
    let Some((nombre, _)) = con("Playing") // no-tr
        .or_else(|| con("Paused")) // no-tr
        .or(candidatos.first())
    else {
        return Ok(());
    };
    let p = Proxy::new(
        &c,
        nombre.as_str(),
        "/org/mpris/MediaPlayer2",
        "org.mpris.MediaPlayer2.Player",
    )
    .await?;
    p.call_method("PlayPause", &()).await?;
    Ok(())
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
