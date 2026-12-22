//! Mientras hay una clave en pantalla, el proceso no deja volcado de memoria si se cae
//! (`PR_SET_DUMPABLE`): el de systemd-coredump queda en disco, con la clave adentro. El resto
//! del tiempo sí, que es con lo que se diagnostica un crash. `morgan-lock` y `morgan-greet` no
//! dejan ninguno nunca (`morgan_lock::volcado`).

use std::cell::Cell;
use std::time::Duration;

thread_local! {
    static CLAVES: Cell<u32> = const { Cell::new(0) };
}

/// El hilo que dibuja pisa lo escrito al recibir el cierre, un instante después de que se suelta
/// el pedido.
const MARGEN: Duration = Duration::from_secs(1);

/// Vive lo que el pedido de clave. Solo en el hilo principal.
pub struct SinVolcado(());

impl SinVolcado {
    pub fn nuevo() -> Self {
        CLAVES.set(CLAVES.get() + 1);
        permitir(false);
        SinVolcado(())
    }
}

impl Drop for SinVolcado {
    fn drop(&mut self) {
        glib::timeout_add_local_once(MARGEN, soltar);
    }
}

fn soltar() {
    CLAVES.set(CLAVES.get() - 1);
    if CLAVES.get() == 0 {
        permitir(true);
    }
}

fn permitir(si: bool) {
    // SAFETY: `prctl` con un entero; no toca memoria.
    unsafe { libc::prctl(libc::PR_SET_DUMPABLE, libc::c_ulong::from(si), 0, 0, 0) };
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn permitido() -> bool {
        // SAFETY: igual que arriba.
        unsafe { libc::prctl(libc::PR_GET_DUMPABLE, 0, 0, 0, 0) == 1 }
    }

    #[test]
    fn con_dos_claves_vuelve_al_soltar_la_ultima() {
        assert!(permitido());
        let (a, b) = (SinVolcado::nuevo(), SinVolcado::nuevo());
        assert!(!permitido());
        // Sin bucle de glib en la prueba, lo que haría el temporizador.
        std::mem::forget((a, b));
        soltar();
        assert!(!permitido(), "queda una clave abierta");
        soltar();
        assert!(permitido());
    }
}
