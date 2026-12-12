//! Lo que una plantilla no puede hacer para que un tema claro se lea. Los pisos de contraste
//! (`paleta.rs`) valen para los roles que tienen piso; una plantilla que escribe con otro se
//! los saltea:
//!
//! - **Roles "fixed"** (`primary_fixed`, `secondary_fixed_dim`…): Material los deja claros en
//!   los dos modos. Con un tema claro, escrito con ellos casi no se ve (el rosa de la status
//!   line de Claude Code). Una plantilla que separa los modos (`.light` y `.dark`, como la de
//!   Obsidian) lo declara con `morgan: modos-aparte` en un comentario.
//! - **Un contenedor como color de texto** (`fg`/`foreground` con `tertiary_container`…): es
//!   un fondo, y en un tema claro es claro.
//! - **Un color con matiz escrito a mano** (`#94e2d5`): no sigue al tema. Los grises (los
//!   biseles de Qt, el negro de una sombra) quedan permitidos.

use morgan_idioma::trf;

/// Lo que está mal en `texto`, una línea por problema, con su número.
pub fn problemas(texto: &str) -> Vec<String> {
    let modos_aparte = texto.contains("morgan: modos-aparte"); // no-tr
    let mut v = Vec::new();
    for (n, linea) in texto.lines().enumerate() {
        let l = linea.trim_start();
        if ["#", "//", "/*", "*", "--", "<!--"].iter().any(|c| l.starts_with(c)) && !l.starts_with("#{") { // no-tr
            continue;
        }
        let n = n + 1;
        for (rol, variante) in roles(linea) {
            if variante != "default" {
                continue;
            }
            if rol.contains("_fixed") && !modos_aparte {
                v.push(trf!("{}: {} es claro también en un tema claro", n, rol));
            }
            if es_contenedor(rol) && es_texto(linea) {
                v.push(trf!("{}: {} es un fondo, no un color de texto", n, rol));
            }
        }
        for hex in hexas(linea) {
            if tiene_matiz(hex) {
                v.push(trf!("{}: #{} está escrito a mano y no sigue al tema", n, hex));
            }
        }
    }
    v
}

/// Los `colors.<rol>.<variante>` de la línea.
fn roles(linea: &str) -> Vec<(&str, &str)> {
    let mut v = Vec::new();
    let mut resto = linea;
    while let Some(i) = resto.find("colors.") {
        resto = &resto[i + 7..];
        let fin = |s: &str| s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(s.len());
        let rol = &resto[..fin(resto)];
        let tras = &resto[rol.len()..];
        let variante = tras.strip_prefix('.').map_or("", |t| &t[..fin(t)]);
        v.push((rol, variante));
    }
    v
}

fn es_contenedor(rol: &str) -> bool {
    !rol.starts_with("on_") && rol.contains("container")
}

/// La línea pone un color de texto y no uno de fondo: `fg =`, `foreground:`…
fn es_texto(linea: &str) -> bool {
    let l = linea.to_ascii_lowercase();
    let clave = |k: &str| {
        l.match_indices(k).any(|(i, _)| {
            let antes = l[..i].chars().next_back();
            let despues = l[i + k.len()..].trim_start().chars().next();
            !antes.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && matches!(despues, Some('=' | ':'))
        })
    };
    (clave("fg") || clave("foreground")) && !(clave("bg") || clave("background"))
}

/// Los `#rrggbb` y `#rrggbbaa` de la línea, sin el `#`.
fn hexas(linea: &str) -> Vec<&str> {
    let mut v = Vec::new();
    for (i, _) in linea.match_indices('#') {
        let s = &linea[i + 1..];
        let largo = s.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(s.len());
        if largo == 6 || largo == 8 {
            v.push(&s[..largo]);
        }
    }
    v
}

/// Con matiz: los canales se separan más de lo que separa un redondeo.
fn tiene_matiz(hex: &str) -> bool {
    let c = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    let (r, g, b) = (c(0), c(2), c(4));
    r.max(g).max(b) - r.min(g).min(b) > 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_lo_que_rompio_los_temas_claros() {
        // Las líneas que dejaban el texto casi del color del papel el 2026-12-11.
        assert_eq!(problemas("title={{colors.primary_fixed.default.hex}}").len(), 1);
        assert_eq!(problemas(r##"perm_read = { fg = "{{colors.tertiary_container.default.hex}}" }"##).len(), 1);
        assert_eq!(problemas(r##"    { mime = "image/*", fg = "#94e2d5" },"##).len(), 1);
        assert_eq!(problemas("          <string>#89dceb</string>").len(), 1);
    }

    #[test]
    fn deja_lo_que_esta_bien() {
        for bien in [
            r##"marker_copied = { fg = "{{colors.tertiary_container.default.hex}}", bg = "{{colors.tertiary_container.default.hex}}" }"##,
            r##"count_copied = { fg = "{{colors.on_tertiary_container.default.hex}}", bg = "{{colors.tertiary_container.default.hex}}" }"##,
            "selection_background {{colors.surface_container_highest.default.hex}}",
            "--hover: {{colors.on_primary_fixed_variant.light.hex}};",
            "active_colors=#ffffff, #cacaca, #9f9f9f",
            r##"shadow = "#0000007F""##,
            "# un comentario con #94e2d5 y colors.primary_fixed.default",
            "@define-color accent {{colors.primary.default.hex}};",
        ] {
            assert!(problemas(bien).is_empty(), "{bien}: {:?}", problemas(bien));
        }
        let aparte = "/* morgan: modos-aparte */\n--a: {{colors.primary_fixed.default.hex}};";
        assert!(problemas(aparte).is_empty());
    }

    /// Las plantillas del paquete, todas.
    #[test]
    fn las_plantillas_del_paquete_se_leen_en_un_tema_claro() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/share/morgan/templates");
        let mut vistas = 0;
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let texto = std::fs::read_to_string(e.path()).unwrap();
            let p = problemas(&texto);
            assert!(p.is_empty(), "{}:\n{}", e.file_name().to_string_lossy(), p.join("\n"));
            vistas += 1;
        }
        assert!(vistas >= 10, "{vistas}");
    }
}
