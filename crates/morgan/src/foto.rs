//! La foto de datos del bloqueo (`morgan_ipc::foto`): se toma al llegar la señal `Lock`,
//! mientras `morgan-lock` arranca: el bloqueo no la espera, y la muestra cuando llega. Cada dato sale de lo que morgan ya sabe leer; lo
//! que no hay (una PC sin batería, un clima sin ciudad) queda fuera y su fila no aparece.

use std::time::Duration;

use morgan_ipc::foto::{self, Aviso, Bateria, Clima, Foto, Red, Reproduccion};

use crate::bateria::{self, Carga};
use crate::{clima, comando, config, mpris, notificaciones::modelo::Notificacion};

/// Lo más que se espera por los datos; el bloqueo los busca hasta `foto::ESPERA`.
const TOPE: Duration = Duration::from_millis(1500);

pub async fn escribir(config_clima: &config::Clima, avisos: Vec<Aviso>) {
    let Some(ruta) = foto::ruta() else { return };
    // Antes del primer `await`, o sea antes de que arranque el bloqueo: no lee la vieja.
    let _ = std::fs::remove_file(&ruta);
    let datos = futures_lite::future::or(tomar(config_clima, avisos), async {
        glib::timeout_future(TOPE).await;
        None
    })
    .await;
    let Some(f) = datos else {
        eprintln!("morgan: foto del bloqueo: tardó más de {TOPE:?}; el bloqueo sale sin datos");
        return;
    };
    if let Err(e) = foto::escribir(&f, &ruta) {
        eprintln!("morgan: foto del bloqueo: {e}");
    }
}

async fn tomar(config_clima: &config::Clima, avisos: Vec<Aviso>) -> Option<Foto> {
    let ((red, teclado), (bateria, reproduccion)) = futures_lite::future::zip(
        futures_lite::future::zip(red(), teclado()),
        futures_lite::future::zip(bateria::ahora(), mpris::ahora()),
    )
    .await;
    Some(Foto {
        red,
        bateria: bateria.map(|b| Bateria {
            porcentaje: b.porcentaje.round().clamp(0.0, 100.0) as u8,
            cargando: b.carga == Carga::Cargando,
        }),
        teclado,
        clima: clima_de(config_clima),
        reproduccion: reproduccion.map(|r| Reproduccion {
            titulo: r.titulo,
            artista: r.subtitulo,
            reproduciendo: r.estado == Some(crate::reproductor::Estado::Reproduciendo),
        }),
        avisos,
    })
}

fn clima_de(c: &config::Clima) -> Option<Clima> {
    let p = clima::pronostico_en_cache(c);
    let hoy = p.dias.first()?;
    Some(Clima {
        glifo: hoy.glifo.clone(),
        descripcion: hoy.descripcion.clone(),
        temperatura: p.ahora.unwrap_or_default(),
    })
}

/// La conexión activa: la primera de Wi-Fi o cable con su nombre. `LC_ALL=C` para que el
/// estado venga como «connected» y no traducido.
async fn red() -> Option<Red> {
    let t = comando::salida(&[
        "env",
        "LC_ALL=C",
        "nmcli",
        "-t",
        "-f",
        "TYPE,STATE,CONNECTION",
        "dev",
    ])
    .await
    .ok()?;
    parsear_red(&t)
}

fn parsear_red(t: &str) -> Option<Red> {
    t.lines().find_map(|l| {
        let mut c = l.splitn(3, ':');
        let (tipo, estado, nombre) = (c.next()?, c.next()?, c.next()?);
        let wifi = match tipo {
            "wifi" => true,
            "ethernet" => false,
            _ => return None,
        };
        (estado == "connected" && !nombre.is_empty()).then(|| Red {
            nombre: nombre.replace("\\:", ":"),
            wifi,
        })
    })
}

/// La distribución de `localectl` («X11 Layout: latam»), con la variante si la hay.
async fn teclado() -> Option<String> {
    let t = comando::salida(&["env", "LC_ALL=C", "localectl", "status"])
        .await
        .ok()?;
    parsear_teclado(&t)
}

fn parsear_teclado(t: &str) -> Option<String> {
    let valor = |k: &str| {
        t.lines()
            .find_map(|l| l.trim().strip_prefix(k))
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty() && v != "n/a" && !v.starts_with('('))
    };
    let layout = valor("X11 Layout:")?;
    Some(match valor("X11 Variant:") {
        Some(v) => format!("{layout}-{v}"),
        None => layout,
    })
}

/// Cuántas notificaciones hay por app, de la que más tiene a la que menos; sin su contenido.
pub fn avisos(lista: &[Notificacion]) -> Vec<Aviso> {
    let mut v: Vec<Aviso> = Vec::new();
    for n in lista {
        let app = n.nombre_app.clone().unwrap_or_else(|| n.app.clone());
        match v.iter_mut().find(|a| a.app == app) {
            Some(a) => a.cuantas += 1,
            None => v.push(Aviso { app, cuantas: 1 }),
        }
    }
    v.sort_by(|a, b| b.cuantas.cmp(&a.cuantas).then_with(|| a.app.cmp(&b.app)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notificaciones::modelo::prueba;

    #[test]
    fn la_red_es_la_primera_conectada_que_no_es_loopback() {
        let t = "ethernet:connected:Conexión cableada 1\nloopback:connected (externally):lo\nwifi:unavailable:\n";
        assert_eq!(
            parsear_red(t),
            Some(Red {
                nombre: "Conexión cableada 1".into(),
                wifi: false
            })
        );
        let w = "wifi:connected:casa\\:5G\nethernet:connected:cable\n";
        assert_eq!(
            parsear_red(w),
            Some(Red {
                nombre: "casa:5G".into(),
                wifi: true
            })
        );
        assert_eq!(
            parsear_red("loopback:connected (externally):lo\nwifi:unavailable:\n"),
            None
        );
    }

    #[test]
    fn el_teclado_sale_de_localectl() {
        let t = "   System Locale: LANG=es_AR.UTF-8\n       VC Keymap: la-latin1\n      X11 Layout: latam\n";
        assert_eq!(parsear_teclado(t).as_deref(), Some("latam"));
        let v = "X11 Layout: us\nX11 Variant: intl\n";
        assert_eq!(parsear_teclado(v).as_deref(), Some("us-intl"));
        assert_eq!(parsear_teclado("X11 Layout: (unset)\n"), None);
    }

    #[test]
    fn los_avisos_se_cuentan_por_app_sin_contenido() {
        let lista = vec![
            prueba(1, "discord"),
            prueba(2, "discord"),
            prueba(3, "correo"),
        ];
        let a = avisos(&lista);
        assert_eq!(
            a[0],
            Aviso {
                app: "discord".into(),
                cuantas: 2
            }
        );
        assert_eq!(a.len(), 2);
    }
}
