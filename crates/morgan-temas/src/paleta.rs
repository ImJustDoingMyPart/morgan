//! De la paleta de un tema a los roles de Material que piden los templates.
//!
//! Un tema curado no trae los ~40 roles de Material 3: trae su paleta oficial en un
//! vocabulario chico (`PALETA`), y los roles se derivan acá con una regla para todos. Lo que
//! la paleta no tiene (contenedores, "fixed") se mezcla entre colores de la propia paleta:
//! ningún hex sale de la nada. Los 16 ANSI son la excepción: salen de la paleta de terminal
//! oficial del tema (`terminal`), que es lo que se espera al elegir Dracula.
//!
//! El tema generado trae los roles de matugen; acá solo se le agregan los 16 ANSI.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// Lo que un `palette.toml` tiene que definir. Los fondos van del más oscuro al más claro.
pub const PALETA: [&str; 15] = [
    "bg0", "bg1", "bg", "bg2", "bg3", "bg4", "text", "text2", "muted", "primary", "secondary",
    "tertiary", "red", "yellow", "green",
];

/// El vocabulario de antes de 0.1.2 (`paleta.toml`, en castellano), en el orden de `PALETA`:
/// un tema del usuario escrito así se sigue leyendo.
const VIEJO: [&str; 15] = [
    "fondo0", "fondo1", "fondo", "fondo2", "fondo3", "fondo4", "texto", "texto2", "apagado",
    "primario", "secundario", "terciario", "rojo", "amarillo", "verde",
];

fn nuevo(k: &str) -> Option<&'static str> {
    VIEJO.iter().position(|v| *v == k).map(|i| PALETA[i])
}

/// Las claves viejas y los nombres viejos usados como valor (un color que nombra a otro) pasan
/// al vocabulario de ahora.
fn traducir(p: toml::Table) -> toml::Table {
    fn valor(v: toml::Value) -> toml::Value {
        match v {
            toml::Value::String(s) => toml::Value::String(nuevo(&s).map_or(s, str::to_owned)),
            toml::Value::Array(a) => toml::Value::Array(a.into_iter().map(valor).collect()),
            otro => otro,
        }
    }
    p.into_iter()
        .map(|(k, v)| (nuevo(&k).map_or(k, str::to_owned), valor(v)))
        .collect()
}

/// Los 16 ANSI del tema generado (Material no tiene "rojo" ni "verde": van los roles de
/// contraste parecido).
const TERM_MATUGEN: [&str; 16] = [
    "surface_container_highest", "error", "primary", "tertiary", "secondary",
    "primary_fixed_dim", "secondary_fixed_dim", "on_surface", "outline", "error", "primary",
    "tertiary", "secondary", "primary_fixed_dim", "secondary_fixed_dim", "on_surface",
];

type Rgb = [u8; 3];

fn rgb(hex: &str) -> Option<Rgb> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([c(0)?, c(2)?, c(4)?])
}

pub fn mezcla(a: &str, b: &str, t: f64) -> String {
    let (a, b) = (rgb(a).unwrap_or_default(), rgb(b).unwrap_or_default());
    let mut s = String::from("#");
    for i in 0..3 {
        let v = (f64::from(a[i]) * t + f64::from(b[i]) * (1.0 - t)).round_ties_even();
        s.push_str(&format!("{:02x}", v as u8));
    }
    s
}

/// Un valor de la paleta: `"#hex"`, el nombre de otro color, o `[a, b, t]` (una mezcla).
fn resolver(p: &toml::Table, v: &toml::Value, vistos: &[&str]) -> Result<String, String> {
    match v {
        toml::Value::Array(m) if m.len() == 3 => {
            let t = match &m[2] {
                toml::Value::Float(f) => *f,
                toml::Value::Integer(i) => *i as f64,
                otro => return Err(trf!("proporción inválida: {}", otro)),
            };
            Ok(mezcla(&resolver(p, &m[0], vistos)?, &resolver(p, &m[1], vistos)?, t))
        }
        toml::Value::String(s) if s.starts_with('#') => match rgb(s) {
            Some(_) => Ok(s.to_ascii_lowercase()),
            None => Err(trf!("color inválido: {}", format!("{s:?}"))),
        },
        toml::Value::String(s) => match p.get(s) {
            Some(otro) if !vistos.contains(&s.as_str()) => {
                let mut v = vistos.to_vec();
                v.push(s);
                resolver(p, otro, &v)
            }
            _ => Err(trf!("color sin resolver: {}", format!("{s:?}"))),
        },
        otro => Err(trf!("color sin resolver: {}", otro)),
    }
}

pub fn roles_curado(texto: &str) -> Result<BTreeMap<String, String>, String> {
    let p: toml::Table = texto.parse().map_err(|e| format!("palette.toml: {e}"))?; // no-tr
    let p = traducir(p);
    let faltan: Vec<&str> = PALETA.into_iter().filter(|k| !p.contains_key(*k)).collect();
    if !faltan.is_empty() {
        return Err(trf!("a palette.toml le faltan: {}", faltan.join(", ")));
    }
    let c = |k: &str| resolver(&p, &p[k], &[]);
    let (f0, f) = (c("bg0")?, c("bg")?);
    let clara = luminancia(&f) >= 0.18;
    let contenedor = c("bg2")?;
    // Solo un tema claro se corrige; los oscuros quedan con los valores de su autor.
    let piso = |col: String, minimo: f64| {
        if clara { oscurecer(&col, &[&f, &contenedor], minimo) } else { col }
    };
    let tx = piso(c("text")?, PISO_TEXTO);
    let texto2 = piso(c("text2")?, PISO_TEXTO_SECUNDARIO);
    let apagado = piso(c("muted")?, PISO_APAGADO);
    let borde = if clara { oscurecer(&c("bg4")?, &[&f], PISO_BORDE) } else { c("bg4")? };
    let (bg3, bg4) = (c("bg3")?, c("bg4")?);
    let (tenue, brillante) = if clara { (bg3.as_str(), f0.as_str()) } else { (f0.as_str(), bg4.as_str()) };
    let primario = c("primary")?;
    let mut r: BTreeMap<String, String> = BTreeMap::new();
    let mut poner = |k: &str, v: &str| r.insert(k.to_owned(), v.to_owned());
    for (k, v) in [
        ("background", f.as_str()),
        ("surface", &f),
        ("surface_container_lowest", &f0),
        ("surface_dim", tenue),
        ("surface_container_low", &c("bg1")?),
        ("surface_container", &c("bg2")?),
        ("surface_container_high", &c("bg3")?),
        ("surface_variant", &c("bg3")?),
        ("surface_container_highest", &c("bg4")?),
        ("surface_bright", brillante),
        ("on_background", &tx),
        ("on_surface", &tx),
        ("on_surface_variant", &texto2),
        ("outline", &apagado),
        ("outline_variant", &borde),
        ("inverse_surface", &tx),
        ("inverse_on_surface", &f),
        ("inverse_primary", &mezcla(&primario, &f, 0.5)),
        ("shadow", "#000000"),
        ("scrim", "#000000"),
        ("surface_tint", &primario),
        ("source_color", &primario),
        ("quota_ok", &piso(c("green")?, PISO_APAGADO)),
        ("quota_warn", &piso(c("yellow")?, PISO_APAGADO)),
        ("quota_crit", &piso(c("red")?, PISO_APAGADO)),
    ] {
        poner(k, v);
    }
    // La misma regla para los cuatro acentos, con los tonos de M3 como guía: el contenedor
    // es el acento hundido en el fondo; "fixed", el acento aclarado hacia el texto.
    for (rol, col) in [
        ("primary", primario.clone()),
        ("secondary", c("secondary")?),
        ("tertiary", c("tertiary")?),
        ("error", c("red")?),
    ] {
        let col = piso(col, PISO_ACENTO);
        poner(rol, &col);
        poner(&format!("on_{rol}"), &f0);
        poner(&format!("{rol}_container"), &mezcla(&col, &f, 0.35));
        poner(&format!("on_{rol}_container"), &mezcla(&col, &tx, 0.5));
        if rol != "error" {
            poner(&format!("{rol}_fixed"), &mezcla(&col, &tx, 0.6));
            poner(&format!("{rol}_fixed_dim"), &col);
            poner(&format!("on_{rol}_fixed"), &f0);
            poner(&format!("on_{rol}_fixed_variant"), &mezcla(&col, &f0, 0.45));
        }
    }
    let term = match p.get("terminal") {
        Some(toml::Value::Array(t)) if t.len() == 16 => t,
        _ => return Err(tr!("`terminal` tiene que traer los 16 colores ANSI").into()),
    };
    for (i, v) in term.iter().enumerate() {
        poner(&format!("term{i}"), &resolver(&p, v, &[])?);
    }
    Ok(r)
}

/// Si el fondo es oscuro: su luminancia relativa (sRGB, WCAG) por debajo de 0,18, donde el
/// texto blanco y el negro contrastan igual. Un tema curado claro del usuario sale claro sin
/// tener que declararlo.
pub fn es_oscura(roles: &BTreeMap<String, String>) -> bool {
    roles.get("background").is_none_or(|h| luminancia(h) < 0.18)
}

/// Luminancia relativa sRGB (WCAG) de un `#rrggbb`; un valor ilegible cuenta como negro.
fn luminancia(hex: &str) -> f64 {
    let [r, g, b] = rgb(hex).unwrap_or_default();
    let canal = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * canal(r) + 0.7152 * canal(g) + 0.0722 * canal(b)
}

/// Relación de contraste WCAG entre dos `#rrggbb`.
fn contraste(a: &str, b: &str) -> f64 {
    let (la, lb) = (luminancia(a), luminancia(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Lo que un tema claro tiene que darle a cada color sobre su fondo y su contenedor. Salen del
/// piso de los temas oscuros curados (medidos el 2026-12-11: texto 7,4 a 13,4:1, texto
/// secundario 5,1 a 9,6, acentos 5,9 a 8,6 en los principales, borde 1,4 a 2,5): los claros
/// oficiales quedaban entre 3 y 5 en todo, y leer en ellos cansaba más.
const PISO_TEXTO: f64 = 7.0;
const PISO_TEXTO_SECUNDARIO: f64 = 5.0;
const PISO_ACENTO: f64 = 5.5;
const PISO_APAGADO: f64 = 3.0;
const PISO_BORDE: f64 = 1.5;

/// `col`, o su versión más oscura (mismo matiz y misma saturación, menos luminosidad) que llega
/// a `minimo`:1 contra todos los `fondos`. Los valores del autor de cada tema claro (Everforest,
/// Solarized, Tokyo Night Day, Rosé Pine Dawn…) quedan por debajo de los pisos de arriba; el
/// `palette.toml` conserva el original. Mezclarlos con la tinta los dejaba todos del mismo gris.
fn oscurecer(col: &str, fondos: &[&str], minimo: f64) -> String {
    let (h, s, l) = a_hsl(col);
    std::iter::once(col.to_owned())
        .chain((1..=100).map(|k| de_hsl(h, s, l * (1.0 - f64::from(k) / 100.0))))
        .find(|m| fondos.iter().all(|f| contraste(m, f) >= minimo))
        .unwrap_or_else(|| "#000000".to_owned())
}

/// `#rrggbb` a matiz (0 a 360), saturación y luminosidad (0 a 1) de HSL.
fn a_hsl(hex: &str) -> (f64, f64, f64) {
    let [r, g, b] = rgb(hex).unwrap_or_default().map(|v| f64::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (m, _) = matiz_y_saturacion(hex);
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    (m, s, l)
}

fn de_hsl(h: f64, s: f64, l: f64) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let byte = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

pub fn json_curado(roles: &BTreeMap<String, String>) -> Value {
    let colores: serde_json::Map<String, Value> = roles
        .iter()
        .map(|(k, v)| {
            let c = json!({ "color": v });
            (k.clone(), json!({ "default": c, "dark": c, "light": c }))
        })
        .collect();
    json!({ "colors": colores })
}

pub fn json_matugen(mut volcado: Value) -> Result<Value, String> {
    let colores = volcado
        .get_mut("colors")
        .and_then(Value::as_object_mut)
        .ok_or(tr!("el volcado de matugen no trae `colors`"))?;
    for (i, rol) in TERM_MATUGEN.iter().enumerate() {
        let v = colores
            .get(*rol)
            .cloned()
            .ok_or_else(|| trf!("el volcado de matugen no trae `{}`", rol))?;
        colores.insert(format!("term{i}"), v);
    }
    poner_papel(colores);
    Ok(volcado)
}

/// Un blanco de tema claro: los seis fondos de la escalera de morgan, del más claro al más
/// oscuro (`bg0`, `bg1`, `bg`, `bg2`, `bg3`, `bg4`).
pub struct Papel {
    pub nombre: &'static str,
    pub fondos: [&'static str; 6],
}

pub const PAPELES: [Papel; 4] = [
    Papel { nombre: "marfil", fondos: ["#fdfcf8", "#f8f6ef", "#f4f1e8", "#ece8dc", "#e2ddcf", "#d1cbb9"] },
    Papel { nombre: "papel", fondos: ["#fcf8ec", "#f7f1e0", "#f3ecd9", "#ebe3cd", "#e1d8bf", "#d0c5a8"] },
    Papel { nombre: "pergamino", fondos: ["#faf2d8", "#f4ebcc", "#efe4c2", "#e6d9b3", "#dccea4", "#c9b98a"] },
    Papel { nombre: "hueso", fondos: ["#f4f1e7", "#eeeadd", "#e8e4d6", "#dfdacb", "#d4cebd", "#c1baa5"] },
];

/// Matiz (0 a 360) y saturación (0 a 1) de un `#rrggbb`.
fn matiz_y_saturacion(hex: &str) -> (f64, f64) {
    let [r, g, b] = rgb(hex).unwrap_or_default().map(|v| f64::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0);
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, d / max)
}

/// El papel que acompaña al color de partida de matugen, por su matiz. Los cálidos (rojo,
/// naranja, amarillo) van con el pergamino, el más amarillo; el azul y el violeta, con el papel
/// crema, donde la tinta azul se lee natural; el verde azulado y el celeste, con el marfil, casi
/// blanco, para que el color se note; el verde, con el hueso, apagado. Un fondo casi gris (saturación
/// menor a 0,2) no pide nada llamativo: hueso.
pub fn papel_para(color_de_partida: &str) -> &'static Papel {
    let (matiz, saturacion) = matiz_y_saturacion(color_de_partida);
    let nombre = match matiz {
        _ if saturacion < 0.2 => "hueso",
        m if (75.0..165.0).contains(&m) => "hueso",
        m if (165.0..225.0).contains(&m) => "marfil",
        m if (225.0..345.0).contains(&m) => "papel",
        _ => "pergamino",
    };
    PAPELES.iter().find(|p| p.nombre == nombre).expect("papel")
}

/// En un tema de matugen claro, cambia el blanco liso de Material por el papel que va con el
/// color de partida. Solo toca la familia de fondos y el borde tenue; los acentos y el texto
/// siguen siendo los de matugen, que contrastan de sobra con cualquiera de los cuatro.
fn poner_papel(colores: &mut serde_json::Map<String, Value>) {
    let hex = |colores: &serde_json::Map<String, Value>, rol: &str| {
        colores.get(rol)?.pointer("/default/color")?.as_str().map(str::to_owned)
    };
    let Some(fondo) = hex(colores, "background") else { return };
    if luminancia(&fondo) < 0.18 {
        return;
    }
    let Some(partida) = hex(colores, "source_color") else { return };
    let [f0, f1, f, f2, f3, f4] = papel_para(&partida).fondos;
    for (rol, color) in [
        ("background", f),
        ("surface", f),
        ("surface_dim", f3),
        ("surface_bright", f0),
        ("surface_container_lowest", f0),
        ("surface_container_low", f1),
        ("surface_container", f2),
        ("surface_container_high", f3),
        ("surface_container_highest", f4),
        ("surface_variant", f3),
        ("outline_variant", f4),
        ("inverse_on_surface", f0),
    ] {
        // La variante `dark` que matugen trae al lado no se toca: es la del esquema oscuro.
        if let Some(r) = colores.get_mut(rol).and_then(Value::as_object_mut) {
            for variante in ["default", "light"] {
                r.insert(variante.to_owned(), json!({ "color": color }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oscuro_o_claro_por_el_fondo() {
        let con = |f: &str| BTreeMap::from([("background".to_owned(), f.to_owned())]);
        assert!(es_oscura(&con("#2e3440")));
        assert!(es_oscura(&con("#1e1e2e")));
        assert!(!es_oscura(&con("#eff1f5")));
        assert!(!es_oscura(&con("#fdf6e3")));
        // Sin fondo, como los curados de siempre: oscuro.
        assert!(es_oscura(&BTreeMap::new()));
    }

    const NORD: &str = r##"
fondo0 = "#2e3440"
fondo1 = "#2e3440"
fondo  = "#2e3440"
fondo2 = "#3b4252"
fondo3 = "#434c5e"
fondo4 = "#4c566a"
texto   = "#D8DEE9"
texto2  = ["#d8dee9", "#4c566a", 0.7]
apagado = "fondo4"
primario   = "#88c0d0"
secundario = "#8fbcbb"
terciario  = "#81a1c1"
rojo     = "#bf616a"
amarillo = "#ebcb8b"
verde    = "#a3be8c"
terminal = [
  "#3b4252", "rojo", "verde", "amarillo", "#81a1c1", "#b48ead", "#88c0d0", "#e5e9f0",
  "#4c566a", "#bf616a", "#a3be8c", "#d08770", "#5e81ac", "#b48ead", "#8fbcbb", "#eceff4",
]
"##;

    #[test]
    fn mezcla_redondea_al_par_como_python() {
        // 64.5 se redondea al par.
        assert_eq!(mezcla("#800000", "#010000", 0.5), "#400000");
        assert_eq!(mezcla("#ffffff", "#000000", 1.0), "#ffffff");
        assert_eq!(mezcla("#ffffff", "#000000", 0.0), "#000000");
    }

    #[test]
    fn curado() {
        let r = roles_curado(NORD).unwrap();
        assert_eq!(r["on_surface"], "#d8dee9", "en minúsculas");
        assert_eq!(r["outline"], "#4c566a", "por nombre");
        assert_eq!(r["term1"], "#bf616a");
        // Valores de referencia para Nord.
        assert_eq!(r["on_surface_variant"], "#aeb5c3");
        assert_eq!(r["primary_container"], "#4e6572");
        assert_eq!(r["inverse_primary"], "#5b7a88");
        assert_eq!(r.len(), 69);
    }

    #[test]
    fn errores() {
        assert!(roles_curado("fondo0 = \"#000000\"").unwrap_err().contains("faltan"));
        // El vocabulario de ahora da lo mismo que el de antes (con el que está escrita NORD).
        let ahora = toml::to_string(&traducir(NORD.parse().unwrap())).unwrap();
        assert!(ahora.contains("bg0 = ") && !ahora.contains("fondo"), "{ahora}");
        assert_eq!(roles_curado(&ahora), roles_curado(NORD));
        let ciclo = NORD.replace("apagado = \"fondo4\"", "apagado = \"apagado\"");
        assert!(roles_curado(&ciclo).unwrap_err().contains("sin resolver"));
        let corto = NORD.replace("\"#eceff4\",", "");
        assert!(roles_curado(&corto).unwrap_err().contains("16"));
    }

    #[test]
    fn matugen_agrega_los_ansi() {
        let roles: serde_json::Map<String, Value> = TERM_MATUGEN
            .iter()
            .map(|r| (r.to_string(), json!({ "default": { "color": format!("#{r}") } })))
            .collect();
        let v = json_matugen(json!({ "colors": roles })).unwrap();
        assert_eq!(v["colors"]["term1"], v["colors"]["error"]);
        assert_eq!(v["colors"]["term15"], v["colors"]["on_surface"]);
        assert!(json_matugen(json!({})).is_err());
    }
    fn curados() -> Vec<(String, toml::Table, BTreeMap<String, String>)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/share/morgan/themes");
        let mut v = Vec::new();
        for e in std::fs::read_dir(dir).expect("temas") {
            let ruta = e.expect("tema").path();
            let texto = std::fs::read_to_string(ruta.join("palette.toml")).expect("palette.toml");
            let roles = roles_curado(&texto).expect("roles");
            v.push((ruta.file_name().unwrap().to_string_lossy().into_owned(), traducir(texto.parse().unwrap()), roles));
        }
        v
    }

    #[test]
    fn oscurecer_conserva_el_matiz() {
        let c = oscurecer("#268bd2", &["#eee8d5"], 4.5);
        assert_ne!(c, "#268bd2");
        let (antes, despues) = (a_hsl("#268bd2"), a_hsl(&c));
        assert!((antes.0 - despues.0).abs() < 4.0, "{c}");
        assert_eq!(oscurecer("#1f1f1f", &["#fdf6e3"], 4.5), "#1f1f1f");
        // Ida y vuelta por HSL sin pérdida visible.
        assert_eq!(de_hsl(a_hsl("#907aa9").0, a_hsl("#907aa9").1, a_hsl("#907aa9").2), "#907aa9");
    }

    #[test]
    fn un_tema_claro_se_lee_como_uno_oscuro() {
        let mut claros = 0;
        for (nombre, _, r) in curados() {
            if es_oscura(&r) {
                continue;
            }
            claros += 1;
            for fondo in ["surface", "surface_container"] {
                let mut piso = vec![("on_surface", PISO_TEXTO), ("on_surface_variant", PISO_TEXTO_SECUNDARIO)];
                piso.extend(["primary", "secondary", "tertiary", "error"].map(|a| (a, PISO_ACENTO)));
                piso.push(("outline", PISO_APAGADO));
                for (rol, minimo) in piso {
                    let c = contraste(&r[rol], &r[fondo]);
                    assert!(c >= minimo, "{nombre}: {rol} sobre {fondo} da {c:.2}, pide {minimo}");
                }
            }
            let borde = contraste(&r["outline_variant"], &r["surface"]);
            assert!(borde >= PISO_BORDE, "{nombre}: el borde da {borde:.2}");
        }
        assert!(claros >= 9, "faltan temas claros: {claros}");
    }

    #[test]
    fn los_pares_son_de_ida_y_vuelta_y_de_modo_opuesto() {
        let todos = curados();
        let modo = |n: &str| todos.iter().find(|t| t.0 == n).map(|t| es_oscura(&t.2));
        let mut pares = 0;
        for (nombre, p, r) in &todos {
            let Some(par) = p.get("par").and_then(toml::Value::as_str) else { continue };
            pares += 1;
            assert_eq!(modo(par), Some(!es_oscura(r)), "{nombre} y {par} tienen que ser de modos opuestos");
            let vuelta = todos.iter().find(|t| t.0 == par).and_then(|t| t.1.get("par")?.as_str());
            assert_eq!(vuelta, Some(nombre.as_str()), "{par} no vuelve a {nombre}");
        }
        assert!(pares >= 14, "{pares}");
    }

    #[test]
    fn un_tema_oscuro_conserva_los_acentos_del_autor() {
        for (nombre, p, r) in curados() {
            if es_oscura(&r) {
                assert_eq!(r["primary"], p["primary"].as_str().unwrap(), "{nombre}");
                assert_eq!(r["error"], p["red"].as_str().unwrap(), "{nombre}");
            }
        }
    }

    #[test]
    fn el_papel_sigue_al_color_de_partida() {
        for (partida, esperado) in [
            ("#c9a227", "pergamino"), // amarillo
            ("#d33a2c", "pergamino"), // rojo
            ("#3a6326", "hueso"),     // verde
            ("#808080", "hueso"),     // gris
            ("#7a7468", "hueso"),     // casi gris
            ("#1f8a8a", "marfil"),    // verde azulado
            ("#2a5cb8", "marfil"),    // azul acero
            ("#5a3fd0", "papel"),     // violeta
            ("#b0368a", "papel"),     // magenta
        ] {
            assert_eq!(papel_para(partida).nombre, esperado, "{partida}");
        }
    }

    #[test]
    fn los_papeles_son_una_escalera_del_mas_claro_al_mas_oscuro() {
        for p in &PAPELES {
            let l: Vec<f64> = p.fondos.iter().map(|f| luminancia(f)).collect();
            assert!(l.windows(2).all(|w| w[0] >= w[1]), "{}", p.nombre);
            // La tinta de matugen (tono 10) tiene que leerse sobre el fondo más oscuro.
            assert!(contraste("#1f1b13", p.fondos[5]) >= 7.0, "{}", p.nombre);
        }
    }

    #[test]
    fn matugen_claro_recibe_el_papel_y_el_oscuro_no() {
        let rol = |c: &str| json!({ "default": { "color": c }, "light": { "color": c }, "dark": { "color": "#111111" } });
        let volcado = |fondo: &str| {
            let mut c: serde_json::Map<String, Value> = TERM_MATUGEN.iter().map(|r| (r.to_string(), rol("#222222"))).collect();
            for r in ["background", "surface", "surface_container", "outline_variant"] {
                c.insert(r.to_owned(), rol(fondo));
            }
            c.insert("source_color".into(), rol("#c9a227"));
            json!({ "colors": c })
        };
        let claro = json_matugen(volcado("#ffffff")).unwrap();
        assert_eq!(claro["colors"]["surface"]["default"]["color"], "#efe4c2");
        assert_eq!(claro["colors"]["surface"]["light"]["color"], "#efe4c2");
        assert_eq!(claro["colors"]["surface"]["dark"]["color"], "#111111");
        assert_eq!(claro["colors"]["surface_container"]["default"]["color"], "#e6d9b3");
        assert_eq!(claro["colors"]["outline_variant"]["default"]["color"], "#c9b98a");
        let oscuro = json_matugen(volcado("#101010")).unwrap();
        assert_eq!(oscuro["colors"]["surface"]["default"]["color"], "#101010");
    }
}
