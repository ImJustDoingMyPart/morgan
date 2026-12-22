//! Que una falla nunca deje la sesión bloqueada con una pantalla muerta. Si entra en pánico un
//! hilo sin el que no se puede desbloquear, el proceso entero aborta; si alguno se traba, deja
//! de latir y lo mata systemd (`WatchdogSec`). En los dos casos la unidad lo relanza
//! (`Restart=on-abnormal`) y el compositor mantiene la sesión bloqueada mientras tanto.

use std::ffi::OsStr;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram};
use std::time::Duration;

pub const RENDER: &str = "morgan-lock-render";
pub const VERIFICADOR: &str = "morgan-lock-verificador";

/// Los demás (el fondo, la foto, logind) pueden caerse: la pantalla sigue sirviendo.
fn vital(hilo: Option<&str>) -> bool {
    matches!(hilo, Some("main" | RENDER | VERIFICADOR))
}

/// Al principio de `main`. No alcanza con salir con error: `on-abnormal` pide una señal.
pub fn abortar_en_panico() {
    let previo = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previo(info);
        if vital(std::thread::current().name()) {
            std::process::abort();
        }
    }));
}

/// El vigía de systemd, si la unidad lo pide.
pub struct Vigia {
    socket: UnixDatagram,
    destino: SocketAddr,
    /// Cada cuánto latir: un tercio de lo que systemd espera.
    pub cada: Duration,
}

impl Vigia {
    pub fn del_entorno() -> Option<Self> {
        let us: u64 = std::env::var("WATCHDOG_USEC").ok()?.parse().ok()?;
        let ruta = std::env::var_os("NOTIFY_SOCKET")?;
        Self::nuevo(&ruta, us)
    }

    fn nuevo(ruta: &OsStr, us: u64) -> Option<Self> {
        let destino = match ruta.as_bytes() {
            // Un `@` al principio es un socket abstracto (sd_notify(3)).
            [b'@', nombre @ ..] => SocketAddr::from_abstract_name(nombre),
            _ => SocketAddr::from_pathname(ruta),
        }
        .ok()?;
        Some(Vigia {
            socket: UnixDatagram::unbound().ok()?,
            destino,
            cada: Duration::from_micros(us / 3).max(Duration::from_secs(1)),
        })
    }

    pub fn latir(&self) {
        if let Err(e) = self.socket.send_to_addr(b"WATCHDOG=1", &self.destino) {
            eprintln!("morgan-lock: NOTIFY_SOCKET: {e}");
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    const HIJO: &str = "MORGAN_LOCK_PRUEBA_HILO";

    /// Se vuelve a correr a sí mismo como proceso aparte, que es el que aborta.
    fn con_panico_en(hilo: &str) -> std::process::ExitStatus {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture", "vigia::pruebas::hijo"])
            .env(HIJO, hilo)
            .output()
            .unwrap()
            .status
    }

    #[test]
    fn hijo() {
        let Some(hilo) = std::env::var_os(HIJO) else {
            return;
        };
        crate::volcado::impedir();
        abortar_en_panico();
        let _ = std::thread::Builder::new()
            .name(hilo.into_string().unwrap())
            .spawn(|| panic!("a propósito"))
            .unwrap()
            .join();
    }

    #[test]
    fn un_panico_en_un_hilo_vital_aborta() {
        assert_eq!(con_panico_en(RENDER).signal(), Some(libc::SIGABRT));
        assert_eq!(con_panico_en(VERIFICADOR).signal(), Some(libc::SIGABRT));
    }

    #[test]
    fn un_panico_en_otro_hilo_no() {
        assert!(con_panico_en("fondo").success());
    }

    #[test]
    fn late_por_el_socket() {
        let nombre = format!("morgan-lock-prueba-{}", std::process::id());
        let addr = SocketAddr::from_abstract_name(&nombre).unwrap();
        let s = UnixDatagram::bind_addr(&addr).unwrap();
        let v = Vigia::nuevo(OsStr::new(&format!("@{nombre}")), 30_000_000).unwrap();
        assert_eq!(v.cada, Duration::from_secs(10));
        v.latir();
        let mut b = [0; 32];
        let n = s.recv(&mut b).unwrap();
        assert_eq!(&b[..n], b"WATCHDOG=1");
    }
}
