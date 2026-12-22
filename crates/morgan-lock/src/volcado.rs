//! El bloqueo y el greeter tienen la clave en memoria: si se caen, no dejan un volcado con ella
//! en disco, y otro proceso del mismo usuario no puede leerles la memoria.

/// Al principio de `main`. Lo que se lanza con `exec` vuelve al valor de siempre.
pub fn impedir() {
    // SAFETY: `prctl` con un entero; no toca memoria.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
        eprintln!(
            "morgan-lock: PR_SET_DUMPABLE: {}",
            std::io::Error::last_os_error()
        );
    }
}
