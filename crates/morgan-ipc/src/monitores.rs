//! Los monitores de una cuenta, como los tiene en su sesión, para que el greeter los ponga
//! igual (resolución, frecuencia, escala, lugar, giro y los apagados, como la TV). morgan los
//! escribe en `/var/lib/morgan-greet/usuarios/<cuenta>/monitores.toml` y `morgan-greet` los
//! lee al armar la config de su compositor. Idea de Noctalia Greeter ("Sync").

use serde::{Deserialize, Serialize};

pub const ARCHIVO: &str = "monitores.toml";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Monitor {
    /// El conector (`DP-3`): el mismo en Hyprland y en Umbriel.
    pub nombre: String,
    #[serde(default)]
    pub apagado: bool,
    pub ancho: u32,
    pub alto: u32,
    pub hz: f64,
    pub escala: f64,
    pub x: i32,
    pub y: i32,
    /// En cuartos de vuelta, como `transform` de Hyprland (0 a 3).
    #[serde(default)]
    pub rotacion: u8,
}

impl Monitor {
    /// `2560x1440@299.99`: lo entienden Hyprland (`mode`) y Umbriel (`output.X.mode`).
    pub fn modo(&self) -> String {
        format!("{}x{}@{:.2}", self.ancho, self.alto, self.hz)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Monitores {
    #[serde(default, rename = "monitor")]
    pub lista: Vec<Monitor>,
}

impl Monitores {
    pub fn a_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Uno roto vale como ninguno: el greeter sigue con lo de fábrica.
    pub fn de_toml(texto: &str) -> Self {
        toml::from_str(texto).unwrap_or_default()
    }

    /// Lo que vale con estos conectores enchufados. Si ninguno de los prendidos de la lista está
    /// enchufado (otra máquina, otro escritorio), nada: copiar los apagados dejaría al greeter
    /// sin pantalla.
    pub fn para(&self, conectado: impl Fn(&str) -> bool) -> Vec<Monitor> {
        if self
            .lista
            .iter()
            .any(|m| !m.apagado && conectado(&m.nombre))
        {
            self.lista.clone()
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(nombre: &str, apagado: bool) -> Monitor {
        Monitor {
            nombre: nombre.into(),
            apagado,
            ancho: 2560,
            alto: 1440,
            hz: 299.999,
            escala: 1.0,
            x: 0,
            y: 0,
            rotacion: 0,
        }
    }

    #[test]
    fn ida_y_vuelta() {
        let v = Monitores {
            lista: vec![m("DP-3", false), m("HDMI-A-1", true)],
        };
        assert_eq!(Monitores::de_toml(&v.a_toml()), v);
        assert_eq!(v.lista[0].modo(), "2560x1440@300.00");
        assert_eq!(
            Monitores::de_toml("esto no es toml ["),
            Monitores::default()
        );
    }

    #[test]
    fn sin_ninguno_prendido_enchufado_no_se_copia_nada() {
        let v = Monitores {
            lista: vec![m("DP-3", false), m("HDMI-A-1", true)],
        };
        assert_eq!(v.para(|n| n == "DP-3").len(), 2);
        // Solo la TV enchufada: estaba apagada en la sesión, el greeter la prende igual.
        assert!(v.para(|n| n == "HDMI-A-1").is_empty());
        assert!(v.para(|_| false).is_empty());
    }
}
