//! Si la máquina durmió de verdad. logind avisa que volvió (`PrepareForSleep(false)`) también
//! cuando el kernel rechazó la suspensión (un controlador que contesta con error), así que se
//! mira el reloj: `CLOCK_BOOTTIME` corre dormida y `CLOCK_MONOTONIC` no.

use std::time::Duration;

/// Cuánto se espera para volver a intentar una suspensión por inactividad que falló.
pub const REINTENTO: Duration = Duration::from_secs(120);

/// Cuántas veces se intenta en total antes de dejarla prendida.
pub const INTENTOS: u32 = 3;

/// Los dos relojes se leen uno después del otro: menos que esto es ruido.
const MINIMO: Duration = Duration::from_millis(100);

/// Lo que esta máquina lleva dormido desde que arrancó.
pub fn dormido() -> Duration {
    reloj(libc::CLOCK_BOOTTIME).saturating_sub(reloj(libc::CLOCK_MONOTONIC))
}

pub fn durmio(antes: Duration, ahora: Duration) -> bool {
    ahora.saturating_sub(antes) >= MINIMO
}

fn reloj(cual: libc::clockid_t) -> Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` es una `timespec` válida; los dos relojes existen en cualquier Linux actual.
    unsafe { libc::clock_gettime(cual, &mut t) };
    Duration::new(t.tv_sec.max(0) as u64, t.tv_nsec.max(0) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn despierta_no_suma() {
        let antes = dormido();
        std::thread::sleep(Duration::from_millis(150));
        assert!(!durmio(antes, dormido()));
    }

    #[test]
    fn dormir_suma() {
        let s = Duration::from_secs;
        assert!(durmio(s(10), s(12)));
        assert!(!durmio(s(10), s(10) + Duration::from_millis(3)));
        assert!(!durmio(s(10), s(9)));
    }
}
