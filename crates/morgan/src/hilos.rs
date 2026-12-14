//! La salida de morgan cuando muere un hilo que dibuja (centro, barra, dock u OSD). Sin esto el
//! proceso sigue a medias y `morganctl` contesta que todo bien; saliendo con error, systemd lo
//! levanta entero.
//!
//! Que un hilo no llegue a armarse (un compositor sin layer-shell) no pasa por acá: ahí morgan
//! sigue sin esa pieza.

/// Primera variable de todo hilo que dibuja: si el hilo entra en pánico, se sale.
pub struct Guardia(pub &'static str);

impl Drop for Guardia {
    fn drop(&mut self) {
        if std::thread::panicking() {
            salir(self.0);
        }
    }
}

/// El bucle de un hilo que ya estaba andando terminó con error (se cortó Wayland).
pub fn caido(nombre: &str, error: impl std::fmt::Display) -> ! {
    eprintln!("morgan: {nombre}: {error}");
    salir(nombre)
}

fn salir(nombre: &str) -> ! {
    eprintln!("morgan: se cayó el hilo «{nombre}»; se sale para que systemd lo reinicie"); // no-tr
    // `_exit` y no `process::exit`: los `atexit` del driver de video, con los otros hilos
    // todavía dibujando, pueden colgar la salida.
    // SAFETY: `_exit` no tiene precondiciones.
    unsafe { libc::_exit(1) }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const HIJO: &str = "MORGAN_PRUEBA_HILO";

    /// Se vuelve a correr a sí mismo como proceso aparte, que es el que sale.
    #[test]
    fn un_panico_en_un_hilo_que_dibuja_sale_con_error() {
        if std::env::var_os(HIJO).is_some() {
            let _ = std::thread::spawn(|| {
                let _guardia = Guardia("prueba");
                panic!("a propósito"); // no-tr
            })
            .join();
            // Solo se llega si la guardia no sacó al proceso.
            return;
        }
        let salida = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "--nocapture",
                "hilos::pruebas::un_panico_en_un_hilo_que_dibuja_sale_con_error",
            ])
            .env(HIJO, "1")
            .output()
            .unwrap();
        assert_eq!(salida.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&salida.stderr).contains("se cayó el hilo «prueba»"));
    }

    #[test]
    fn un_hilo_que_termina_bien_no_sale() {
        std::thread::spawn(|| drop(Guardia("prueba")))
            .join()
            .unwrap();
    }
}
