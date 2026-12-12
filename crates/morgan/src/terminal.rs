//! La transparencia de kitty sigue al control de opacidad (Apariencia › Opacidad). kitty no
//! se transparenta entera como las demás ventanas: con `background_opacity` solo el fondo se
//! vuelve translúcido y el texto queda nítido, así que su regla en el compositor la deja opaca
//! y la opacidad se la pone morgan en `~/.config/kitty/morgan-opacity.conf`. `kitty.conf` lo
//! incluye al final (`include morgan-opacity.conf`), como incluye el tema. kitty cambia la
//! transparencia al releer la config solo si arrancó con `dynamic_background_opacity`
//! (`man 5 kitty.conf`), que va en el mismo archivo: las ventanas abiertas antes de agregar el
//! include la toman al reabrirse.

pub const ARCHIVO: &str = "morgan-opacity.conf"; // no-tr

/// Con la opacidad que se ve (`tema::opacidad_efectiva`). Sin carpeta de kitty no hace nada.
pub fn poner_opacidad(opacidad: f64) {
    if crate::apariencia::seco() {
        return;
    }
    let dir = glib::user_config_dir().join("kitty");
    if !dir.is_dir() {
        return;
    }
    let ruta = dir.join(ARCHIVO);
    let texto = conf(opacidad);
    if std::fs::read_to_string(&ruta).ok().as_deref() == Some(texto.as_str()) {
        return;
    }
    if let Err(e) = std::fs::write(&ruta, &texto) {
        eprintln!("morgan: {}: {e}", ruta.display());
        return;
    }
    // SIGUSR1: kitty relee la config (lo mismo que hace morgan-temas al cambiar el tema).
    let _ = std::process::Command::new("pkill").args(["-USR1", "-x", "kitty"]).status(); // no-tr
}

fn conf(opacidad: f64) -> String {
    format!(
        "# Lo escribe morgan (Apariencia › Opacidad). kitty.conf lo incluye al final:\n\
         #   include morgan-opacity.conf\n\
         dynamic_background_opacity yes\n\
         background_opacity {:.2}\n",
        opacidad
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_opacidad_de_kitty() {
        let t = conf(0.9166);
        assert!(t.contains("\ndynamic_background_opacity yes\n"));
        assert!(t.ends_with("\nbackground_opacity 0.92\n"), "{t}");
        assert!(conf(1.0).ends_with("background_opacity 1.00\n"));
    }
}
