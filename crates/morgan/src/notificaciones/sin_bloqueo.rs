//! El aviso de que algo salió mal al suspender (`idle::Falla`).

use super::modelo::{Imagen, Notificacion, Urgencia};
use crate::idle::Falla;

pub fn notificacion(f: Falla, llegada: i64) -> Notificacion {
    let (resumen, cuerpo) = match f {
        Falla::NoSuspendio => (
            tr!("La PC no se suspendió"),
            tr!("La pantalla de bloqueo no arrancó, así que quedó prendida y sin bloquear.")
                .to_owned(),
        ),
        Falla::SuspendioSinBloquear => (
            tr!("Se suspendió sin bloquear"),
            tr!("La pantalla de bloqueo no llegó a tiempo. Se volvió a pedir al despertar.")
                .to_owned(),
        ),
        Falla::NoDurmio(n) => (
            tr!("La PC no se suspendió"),
            trf!(
                "El sistema rechazó la suspensión (intentos: {}) y quedó prendida.",
                n
            ),
        ),
    };
    Notificacion {
        id: 0,
        app: "morgan".into(),
        entrada: None,
        nombre_app: None,
        icono_app: None,
        resumen: resumen.into(),
        cuerpo,
        acciones: Vec::new(),
        urgencia: Urgencia::Critica,
        categoria: None,
        imagen: Some(Imagen::Nombre("dialog-warning-symbolic".into())),
        residente: false,
        transitoria: false,
        progreso: None,
        vence_ms: 0,
        llegada,
        vista: None,
        pid: None,
        origen: Vec::new(),
        sonido: Default::default(),
    }
}
