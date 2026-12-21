//! Los datos de estado del greeter (red, batería, teclado), que se piden al bus del sistema por
//! su cuenta: antes del login no hay morgan ni sesión que le deje una foto, y estos tres servicios
//! (NetworkManager, UPower, systemd-localed) contestan a cualquier usuario. El clima, la
//! reproducción y los avisos son de una sesión y acá no existen. Lo que no contesta (una PC sin
//! batería, un servicio caído) queda fuera de la foto y su fila no aparece.

use std::sync::mpsc;
use std::time::Duration;

use morgan_ipc::foto::{Bateria, Foto, Red};
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, Proxy};

/// Lo más que el greeter espera por los datos: la pantalla de ingreso no se demora por un
/// servicio lento.
const TOPE: Duration = Duration::from_millis(1500);

const UPOWER: &str = "org.freedesktop.UPower";
const NM: &str = "org.freedesktop.NetworkManager";
const LOCALED: &str = "org.freedesktop.locale1";

/// `Type` de UPower para una batería de la máquina (no la de un mouse o un UPS).
const TIPO_BATERIA: u32 = 2;
/// `State` de una conexión activa de NetworkManager: activada.
const ACTIVADA: u32 = 2;

/// La foto del sistema, con tope de tiempo; vacía si se pasa.
pub fn tomar() -> Foto {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(futures_lite::future::block_on(foto()));
    });
    rx.recv_timeout(TOPE).unwrap_or_else(|_| {
        eprintln!("morgan-greet: estado del sistema: tardó más de {TOPE:?}; sigue sin datos");
        Foto::default()
    })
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
        p.get_property("Type").await.ok()?,
        p.get_property("State").await.ok()?,
        p.get_property("Percentage").await.ok()?,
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
            a.get_property::<u32>("State").await,
            a.get_property::<String>("Type").await,
            a.get_property::<String>("Id").await,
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
