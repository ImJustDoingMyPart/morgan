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
        if clara { oscurecer(&col, &[&f, &contenedor], minimo, 0.0) } else { col }
    };
    let tx = piso(c("text")?, PISO_TEXTO);
    let texto2 = piso(c("text2")?, PISO_TEXTO_SECUNDARIO);
    let apagado = piso(c("muted")?, PISO_APAGADO);
    let borde = if clara { oscurecer(&c("bg4")?, &[&f], PISO_BORDE, 0.0) } else { c("bg4")? };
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
        if rol != "error" {
            poner(&format!("{rol}_grafico"), &grafico(&col, &f, clara, 0.0));
        }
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
    if clara {
        let fondos = [r["surface"].clone(), r["surface_container"].clone()];
        for i in ANSI_CON_TINTE {
            let k = format!("term{i}");
            let v = ansi_legible(&r[&k], &fondos);
            r.insert(k, v);
        }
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
/// Lo que se mira y no se lee (el borde con foco, la estela del cursor): WCAG pide 3:1 para
/// elementos gráficos; 3,5 deja margen. Con 5,5 un acento cálido de un tema claro queda marrón.
const PISO_GRAFICO: f64 = 3.5;
const PISO_BORDE: f64 = 1.5;

/// Los ANSI con tinte: rojo, verde, amarillo, azul, magenta y cian, normales y brillantes. El
/// 0, el 7, el 8 y el 15 son el fondo, el texto y el texto apagado, que ya tienen su piso.
const ANSI_CON_TINTE: [usize; 12] = [1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14];

/// Un ANSI con tinte de un tema claro, oscurecido hasta leerse como un acento sobre el fondo y
/// el contenedor. Los de Matugen salen de roles "fixed", que son claros en los dos modos, y
/// los de varios autores (el cian, el magenta) están pensados para fondos oscuros: escrito o
/// seleccionado con ellos, el texto casi no se veía.
fn ansi_legible(col: &str, fondos: &[String]) -> String {
    let fondos: Vec<&str> = fondos.iter().map(String::as_str).collect();
    oscurecer(col, &fondos, PISO_ACENTO, 0.0)
}

/// El acento para lo gráfico (`<rol>_grafico`): en un tema claro, el color más claro del mismo
/// matiz y croma que todavía contrasta `PISO_GRAFICO`:1 con el fondo; `col` tal cual si no.
fn grafico(col: &str, fondo: &str, clara: bool, croma_min: f64) -> String {
    if !clara {
        return col.to_owned();
    }
    let rgb = |h: &str| morgan_color::desde_hex(h).unwrap_or_default();
    morgan_color::a_hex(morgan_color::acento_grafico(rgb(col), &[rgb(fondo)], PISO_GRAFICO, croma_min))
}

/// `col`, o su versión más oscura (mismo matiz y, como mínimo, el mismo croma en OKLCH) que
/// llega a `minimo`:1 contra todos los `fondos`. Los valores del autor de cada tema claro
/// (Everforest, Solarized, Tokyo Night Day, Rosé Pine Dawn…) quedan por debajo de los pisos de
/// arriba; el `palette.toml` conserva el original. Mezclarlos con la tinta los dejaba todos del
/// mismo gris, y bajar la luminosidad en HSL les sacaba croma. `croma_min` avivia un acento
/// apagado (los de Matugen); con 0 solo se evita perder el del autor.
fn oscurecer(col: &str, fondos: &[&str], minimo: f64, croma_min: f64) -> String {
    let rgb = |h: &str| morgan_color::desde_hex(h).unwrap_or_default();
    let fondos: Vec<_> = fondos.iter().map(|f| rgb(f)).collect();
    let n = morgan_color::ajustar_acento(rgb(col), &fondos, minimo, croma_min, morgan_color::Sentido::Oscurecer);
    if n == rgb(col) { col.to_owned() } else { morgan_color::a_hex(n) }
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
    // Primero el papel: los ANSI copian los fondos y acentos ya corregidos.
    poner_papel(colores);
    poner_graficos(colores);
    for (i, rol) in TERM_MATUGEN.iter().enumerate() {
        let v = colores
            .get(*rol)
            .cloned()
            .ok_or_else(|| trf!("el volcado de matugen no trae `{}`", rol))?;
        colores.insert(format!("term{i}"), v);
    }
    ansi_de_papel(colores);
    Ok(volcado)
}

/// Agrega `primary_grafico`, `secondary_grafico` y `tertiary_grafico` (ver `grafico`). En un
/// tema oscuro son los acentos tal cual: así las plantillas los pueden pedir siempre.
fn poner_graficos(colores: &mut serde_json::Map<String, Value>) {
    let hex = |colores: &serde_json::Map<String, Value>, rol: &str| {
        colores.get(rol)?.pointer("/default/color")?.as_str().map(str::to_owned)
    };
    let Some(fondo) = hex(colores, "surface") else { return };
    let clara = luminancia(&fondo) >= 0.18;
    for rol in ["primary", "secondary", "tertiary"] {
        let Some(col) = hex(colores, rol) else { continue };
        let nuevo = grafico(&col, &fondo, clara, CROMA_MINIMO_MATUGEN);
        let oscuro = colores.get(rol).and_then(|r| r.get("dark")).cloned().unwrap_or_else(|| json!({ "color": col }));
        colores.insert(
            format!("{rol}_grafico"),
            json!({ "default": { "color": nuevo }, "light": { "color": nuevo }, "dark": oscuro }),
        );
    }
}

/// Con un tema claro, los ANSI con tinte de Matugen pasan por `ansi_legible`.
fn ansi_de_papel(colores: &mut serde_json::Map<String, Value>) {
    let hex = |colores: &serde_json::Map<String, Value>, rol: &str| {
        colores.get(rol)?.pointer("/default/color")?.as_str().map(str::to_owned)
    };
    let (Some(fondo), Some(contenedor)) = (hex(colores, "surface"), hex(colores, "surface_container")) else {
        return;
    };
    if luminancia(&fondo) < 0.18 {
        return;
    }
    let fondos = [fondo, contenedor];
    for i in ANSI_CON_TINTE {
        let k = format!("term{i}");
        let Some(col) = hex(colores, &k) else { continue };
        let nuevo = ansi_legible(&col, &fondos);
        if let Some(r) = colores.get_mut(&k).and_then(Value::as_object_mut) {
            for variante in ["default", "light"] {
                r.insert(variante.to_owned(), json!({ "color": nuevo }));
            }
        }
    }
}

/// La escalera de luminosidad (OKLCH) de los seis fondos de un tema claro, de `bg0` a `bg4`, y
/// cuánto croma lleva cada uno respecto del de `bg`: los más hundidos, un poco más teñidos, como
/// los papeles que había antes (todos de matiz 92, el crema).
const PAPEL_L: [f64; 6] = [0.985, 0.965, 0.950, 0.923, 0.890, 0.833];
const PAPEL_CROMA: [f64; 6] = [0.45, 0.8, 1.0, 1.15, 1.3, 1.55];
/// El croma de `bg`: de 0,007 a 0,020 según lo saturado del color de partida (llega al tope con
/// croma 0,12). Medido el 2026-12-11 sobre 53 wallpapers: el fondo claro cambia de uno a otro
/// lo que cambia el oscuro de matugen (diferencia típica 6,6 contra 5,3 en CIE76); con cuatro
/// papeles fijos, el 56 % de los pares no cambiaba nada y el resto saltaba hasta 14.
const CROMA_MIN: f64 = 0.007;
const CROMA_RANGO: f64 = 0.013;
/// Un color de partida casi gris (croma menor) no tiene matiz que seguir: va el crema.
const CROMA_GRIS: f64 = 0.03;
const MATIZ_CREMA: f64 = 92.0;
const CROMA_CREMA: f64 = 0.012;

/// Los seis fondos de un tema de matugen claro: un papel apenas teñido con el matiz del color
/// de partida, para que el fondo cambie con el wallpaper sin dejar de ser papel.
pub fn papel_para(color_de_partida: &str) -> [String; 6] {
    let (_, c, h) = a_oklch(color_de_partida);
    let (h, base) = if c < CROMA_GRIS {
        (MATIZ_CREMA, CROMA_CREMA)
    } else {
        (h, CROMA_MIN + CROMA_RANGO * (c / 0.12).min(1.0))
    };
    std::array::from_fn(|i| de_oklch(PAPEL_L[i], base * PAPEL_CROMA[i], h))
}

/// El croma (OKLCH) mínimo de los acentos de Matugen en un tema claro. `scheme-tonal-spot` los da
/// con 0,065 a 0,092 a luminosidad 0,46 a 0,48, que se ven marrones; los oscuros curados andan
/// entre 0,05 y 0,15 pero a luminosidad 0,7 a 0,9, donde el mismo croma se ve limpio.
const CROMA_MINIMO_MATUGEN: f64 = 0.10;

/// Un acento que contrasta más que esto contra el contenedor ya se lee como tinta: con
/// `scheme-content` y un wallpaper oscuro, matugen da acentos casi negros (`#0b3f22`, `#411f03`).
/// Es el contraste más alto de los acentos de los temas oscuros curados.
const TECHO_ACENTO: f64 = 8.6;
/// A dónde se lo aclara: entre el piso de los acentos (5,5) y el techo.
const META_ACENTO: f64 = 6.5;

/// `col`, o su versión más clara (mismo matiz y croma en OKLCH) que contrasta `META_ACENTO`:1
/// con `contenedor`, si contrastaba más que `TECHO_ACENTO`.
fn levantar_acento(col: &str, contenedor: &str) -> String {
    if contraste(col, contenedor) <= TECHO_ACENTO {
        return col.to_owned();
    }
    let (l, c, h) = a_oklch(col);
    let (mut lo, mut hi) = (l, 1.0);
    for _ in 0..30 {
        let m = (lo + hi) / 2.0;
        if contraste(&de_oklch(m, c, h), contenedor) > META_ACENTO {
            lo = m;
        } else {
            hi = m;
        }
    }
    de_oklch(lo, c, h)
}

/// `#rrggbb` a OKLCH: luminosidad (0 a 1), croma y matiz (0 a 360).
fn a_oklch(hex: &str) -> (f64, f64, f64) {
    morgan_color::a_oklch(morgan_color::desde_hex(hex).unwrap_or_default())
}

/// OKLCH a `#rrggbb`. Fuera de la gama sRGB se baja el croma hasta entrar: el matiz se conserva.
fn de_oklch(l: f64, c: f64, h: f64) -> String {
    morgan_color::a_hex(morgan_color::de_oklch(l, c, h))
}

/// En un tema de matugen claro, cambia el blanco liso de Material por el papel teñido con el
/// color de partida, y aclara los acentos que quedaron casi negros. La variante `dark` que
/// matugen trae al lado no se toca: es la del esquema oscuro.
fn poner_papel(colores: &mut serde_json::Map<String, Value>) {
    let hex = |colores: &serde_json::Map<String, Value>, rol: &str| {
        colores.get(rol)?.pointer("/default/color")?.as_str().map(str::to_owned)
    };
    let Some(fondo) = hex(colores, "background") else { return };
    if luminancia(&fondo) < 0.18 {
        return;
    }
    let Some(partida) = hex(colores, "source_color") else { return };
    let [f0, f1, f, f2, f3, f4] = papel_para(&partida);
    // Los acentos casi negros se aclaran y los pálidos se oscurecen: quedan entre el piso de
    // los curados claros (`PISO_ACENTO`, sobre el papel y el contenedor) y el techo.
    let acentos: Vec<(&str, String)> = ["primary", "secondary", "tertiary", "surface_tint", "error"]
        .into_iter()
        .filter_map(|rol| {
            let col = levantar_acento(&hex(colores, rol)?, &f2);
            Some((rol, oscurecer(&col, &[&f, &f2], PISO_ACENTO, CROMA_MINIMO_MATUGEN)))
        })
        .collect();
    let mut poner = |rol: &str, color: &str| {
        if let Some(r) = colores.get_mut(rol).and_then(Value::as_object_mut) {
            for variante in ["default", "light"] {
                r.insert(variante.to_owned(), json!({ "color": color }));
            }
        }
    };
    for (rol, color) in [
        ("background", &f),
        ("surface", &f),
        ("surface_dim", &f3),
        ("surface_bright", &f0),
        ("surface_container_lowest", &f0),
        ("surface_container_low", &f1),
        ("surface_container", &f2),
        ("surface_container_high", &f3),
        ("surface_container_highest", &f4),
        ("surface_variant", &f3),
        ("outline_variant", &f4),
        ("inverse_on_surface", &f0),
    ] {
        poner(rol, color);
    }
    for (rol, color) in &acentos {
        poner(rol, color);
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
        assert_eq!(r.len(), 72);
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
    fn los_ansi_de_matugen_claro_se_leen_y_los_del_oscuro_no_cambian() {
        // El volcado real del 2026-12-11 que dejaba el magenta y el cian casi del color del
        // papel: primary_fixed_dim #ffb59a y secondary_fixed_dim #fab79f.
        let rol = |c: &str| json!({ "default": { "color": c }, "light": { "color": c }, "dark": { "color": c } });
        let volcado = |fondo: &str| {
            let mut c: serde_json::Map<String, Value> = TERM_MATUGEN.iter().map(|r| (r.to_string(), rol("#84523e"))).collect();
            c.insert("primary_fixed_dim".into(), rol("#ffb59a"));
            c.insert("secondary_fixed_dim".into(), rol("#fab79f"));
            for r in ["background", "surface", "surface_container"] {
                c.insert(r.into(), rol(fondo));
            }
            c.insert("source_color".into(), rol("#9b3e17"));
            json!({ "colors": c })
        };
        let claro = json_matugen(volcado("#fbeae4")).unwrap();
        let f = claro["colors"]["surface"]["default"]["color"].as_str().unwrap().to_owned();
        for i in ANSI_CON_TINTE {
            let c = claro["colors"][format!("term{i}")]["default"]["color"].as_str().unwrap();
            assert!(contraste(c, &f) >= PISO_ACENTO, "term{i} {c} sobre {f}");
        }
        let oscuro = json_matugen(volcado("#1a1110")).unwrap();
        assert_eq!(oscuro["colors"]["term5"]["default"]["color"], "#ffb59a");
    }

    #[test]
    fn un_acento_palido_de_matugen_claro_se_oscurece() {
        let rol = |c: &str| json!({ "default": { "color": c }, "light": { "color": c }, "dark": { "color": c } });
        let mut c: serde_json::Map<String, Value> = TERM_MATUGEN.iter().map(|r| (r.to_string(), rol("#84523e"))).collect();
        for r in ["background", "surface", "surface_container"] {
            c.insert(r.into(), rol("#fbeae4"));
        }
        c.insert("source_color".into(), rol("#9b3e17"));
        c.insert("primary".into(), rol("#e8a080"));
        c.insert("tertiary".into(), rol("#5c3424"));
        let v = json_matugen(json!({ "colors": c })).unwrap();
        let col = |r: &str| v["colors"][r]["default"]["color"].as_str().unwrap().to_owned();
        for fondo in ["surface", "surface_container"] {
            for r in ["primary", "tertiary", "error"] {
                assert!(contraste(&col(r), &col(fondo)) >= PISO_ACENTO, "{r} sobre {fondo}");
            }
        }
        // Uno que ya se leía conserva el matiz y se aviva hasta el piso de croma (o lo que la
        // gama sRGB deje a esa luminosidad).
        let (l, c, h) = a_oklch(&col("tertiary"));
        assert!(diferencia_de_matiz(h, a_oklch("#5c3424").2) < 3.0, "{}", col("tertiary"));
        let tope = a_oklch(&de_oklch(l, CROMA_MINIMO_MATUGEN, h)).1;
        assert!(c >= tope - 0.006, "{}: croma {c:.3}, piso {tope:.3}", col("tertiary"));
    }

    #[test]
    fn los_acentos_de_matugen_claro_no_quedan_apagados() {
        let rol = |c: &str| json!({ "default": { "color": c }, "light": { "color": c }, "dark": { "color": c } });
        // Los acentos de `scheme-tonal-spot` de un wallpaper cálido, medidos en el tema activo.
        for (primary, tertiary) in [("#894640", "#6b562c"), ("#4a6741", "#7a4f6d"), ("#3b5f8a", "#6b5a2e")] {
            let mut c: serde_json::Map<String, Value> = TERM_MATUGEN.iter().map(|r| (r.to_string(), rol("#84523e"))).collect();
            for r in ["background", "surface", "surface_container"] {
                c.insert(r.into(), rol("#fceae7"));
            }
            c.insert("source_color".into(), rol("#9b3e17"));
            c.insert("primary".into(), rol(primary));
            c.insert("tertiary".into(), rol(tertiary));
            let v = json_matugen(json!({ "colors": c })).unwrap();
            for (r, orig) in [("primary", primary), ("tertiary", tertiary)] {
                let nuevo = v["colors"][r]["default"]["color"].as_str().unwrap();
                let (l, cr, h) = a_oklch(nuevo);
                let tope = a_oklch(&de_oklch(l, 0.10, h)).1;
                assert!(cr >= tope - 0.006, "{r} {orig} -> {nuevo}: croma {cr:.3}, piso {tope:.3}");
                assert!(diferencia_de_matiz(h, a_oklch(orig).2) < 3.0, "{r} {orig} -> {nuevo}");
            }
        }
    }

    #[test]
    fn los_acentos_graficos_son_mas_claros_y_vivos_que_los_de_texto() {
        // Un tema claro curado: el gráfico llega a 3,5:1 sin pasarse mucho, con el mismo matiz.
        for (nombre, _, r) in curados() {
            for rol in ["primary", "secondary", "tertiary"] {
                let g = &r[&format!("{rol}_grafico")];
                if es_oscura(&r) {
                    assert_eq!(g, &r[rol], "{nombre}: {rol} en un tema oscuro queda igual");
                    continue;
                }
                let k = contraste(g, &r["surface"]);
                assert!((PISO_GRAFICO..PISO_GRAFICO + 0.15).contains(&k), "{nombre}: {rol}_grafico da {k:.2}");
                let ((l0, c0, h0), (l1, c1, h1)) = (a_oklch(&r[rol]), a_oklch(g));
                assert!(l1 > l0, "{nombre}: {rol}_grafico no es más claro");
                assert!(diferencia_de_matiz(h0, h1) < 4.0, "{nombre}: {rol} cambia de matiz");
                let tope = a_oklch(&de_oklch(l1, c0, h1)).1;
                assert!(c1 >= tope - 0.006, "{nombre}: {rol}_grafico pierde croma ({c0:.3} a {c1:.3})");
            }
        }
    }

    #[test]
    fn matugen_trae_los_acentos_graficos_en_claro_y_en_oscuro() {
        let rol = |c: &str| json!({ "default": { "color": c }, "light": { "color": c }, "dark": { "color": "#111111" } });
        let volcado = |fondo: &str| {
            let mut c: serde_json::Map<String, Value> = TERM_MATUGEN.iter().map(|r| (r.to_string(), rol("#222222"))).collect();
            for r in ["background", "surface", "surface_container", "outline_variant"] {
                c.insert(r.to_owned(), rol(fondo));
            }
            c.insert("source_color".into(), rol("#9b3e17"));
            for (r, v) in [("primary", "#894640"), ("secondary", "#775651"), ("tertiary", "#6b562c")] {
                c.insert(r.into(), rol(v));
            }
            json!({ "colors": c })
        };
        let claro = json_matugen(volcado("#fbeae4")).unwrap();
        let f = claro["colors"]["surface"]["default"]["color"].as_str().unwrap().to_owned();
        for r in ["primary", "secondary", "tertiary"] {
            let g = claro["colors"][format!("{r}_grafico")]["default"]["color"].as_str().unwrap();
            let k = contraste(g, &f);
            assert!((PISO_GRAFICO..PISO_GRAFICO + 0.15).contains(&k), "{r}: {k:.2}");
            assert_ne!(g, claro["colors"][r]["default"]["color"].as_str().unwrap());
        }
        let oscuro = json_matugen(volcado("#1a1110")).unwrap();
        assert_eq!(oscuro["colors"]["primary_grafico"]["default"], oscuro["colors"]["primary"]["default"]);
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
    fn oscurecer_conserva_el_matiz_y_el_croma() {
        let c = oscurecer("#268bd2", &["#eee8d5"], 4.5, 0.0);
        assert_ne!(c, "#268bd2");
        let (antes, despues) = (a_oklch("#268bd2"), a_oklch(&c));
        assert!(diferencia_de_matiz(antes.2, despues.2) < 3.0, "{c}");
        assert_eq!(oscurecer("#1f1f1f", &["#fdf6e3"], 4.5, 0.0), "#1f1f1f");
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
            for i in ANSI_CON_TINTE {
                for fondo in ["surface", "surface_container"] {
                    let c = contraste(&r[&format!("term{i}")], &r[fondo]);
                    assert!(c >= PISO_ACENTO, "{nombre}: term{i} sobre {fondo} da {c:.2}");
                }
            }
            let borde = contraste(&r["outline_variant"], &r["surface"]);
            assert!(borde >= PISO_BORDE, "{nombre}: el borde da {borde:.2}");
        }
        assert!(claros >= 9, "faltan temas claros: {claros}");
    }

    #[test]
    fn un_tema_claro_no_pierde_croma_al_oscurecerse() {
        let mut vistos = 0;
        for (nombre, p, r) in curados() {
            if es_oscura(&r) {
                continue;
            }
            for (rol, origen) in [("primary", "primary"), ("secondary", "secondary"), ("tertiary", "tertiary"), ("error", "red")] {
                let (_, c0, _) = a_oklch(p[origen].as_str().unwrap());
                let (l, c1, h) = a_oklch(&r[rol]);
                // Lo que la gama sRGB deja a esa luminosidad: más no se le puede pedir.
                let tope = a_oklch(&de_oklch(l, c0, h)).1;
                assert!(c1 >= tope - 0.006, "{nombre}: {rol} pasó de croma {c0:.3} a {c1:.3} (tope {tope:.3})");
                vistos += 1;
            }
        }
        assert!(vistos >= 36, "{vistos}");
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

    fn diferencia_de_matiz(a: f64, b: f64) -> f64 {
        let d = (a - b).abs() % 360.0;
        d.min(360.0 - d)
    }

    #[test]
    fn el_papel_sigue_al_color_de_partida() {
        for partida in [
            "#c9a227", "#d33a2c", "#3a6326", "#1f8a8a", "#2a5cb8", "#5a3fd0", "#b0368a",
        ] {
            let p = papel_para(partida);
            let (_, c, h) = a_oklch(&p[2]);
            assert!(
                diferencia_de_matiz(h, a_oklch(partida).2) < 8.0,
                "{partida}: {}",
                p[2]
            );
            assert!(c > 0.005 && c < 0.025, "{partida}: croma {c}");
        }
        // Sin matiz que seguir, el crema.
        for gris in ["#808080", "#7a7468"] {
            let (_, _, h) = a_oklch(&papel_para(gris)[2]);
            assert!(diferencia_de_matiz(h, MATIZ_CREMA) < 8.0, "{gris}");
        }
        // Dos wallpapers de matiz distinto dan fondos distintos.
        assert_ne!(papel_para("#2a5cb8")[2], papel_para("#c9a227")[2]);
    }

    #[test]
    fn oklch_de_ida_y_vuelta() {
        for c in ["#907aa9", "#268bd2", "#efe4c2", "#000000", "#ffffff"] {
            let (l, cr, h) = a_oklch(c);
            assert_eq!(de_oklch(l, cr, h), c);
        }
    }

    #[test]
    fn el_papel_es_una_escalera_que_se_lee() {
        for partida in [
            "#c9a227", "#d33a2c", "#3a6326", "#808080", "#1f8a8a", "#2a5cb8", "#5a3fd0", "#b0368a",
        ] {
            let p = papel_para(partida);
            let l: Vec<f64> = p.iter().map(|f| luminancia(f)).collect();
            assert!(l.windows(2).all(|w| w[0] >= w[1]), "{partida}: {p:?}");
            // La tinta de matugen (tono 10) tiene que leerse sobre el fondo más oscuro.
            assert!(contraste("#1f1b13", &p[5]) >= 7.0, "{partida}");
        }
    }

    #[test]
    fn un_acento_casi_negro_se_aclara_y_uno_bueno_no() {
        let cont = &papel_para("#265737")[3];
        let nuevo = levantar_acento("#0b3f22", cont);
        let c = contraste(&nuevo, cont);
        assert!((PISO_ACENTO..=TECHO_ACENTO).contains(&c), "{nuevo}: {c:.2}");
        assert!(
            diferencia_de_matiz(a_oklch(&nuevo).2, a_oklch("#0b3f22").2) < 5.0,
            "{nuevo}"
        );
        assert_eq!(levantar_acento("#9e4300", cont), "#9e4300");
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
        let p = papel_para("#c9a227");
        assert_eq!(
            claro["colors"]["surface"]["default"]["color"],
            p[2].as_str()
        );
        assert_eq!(claro["colors"]["surface"]["light"]["color"], p[2].as_str());
        assert_eq!(claro["colors"]["surface"]["dark"]["color"], "#111111");
        assert_eq!(
            claro["colors"]["surface_container"]["default"]["color"],
            p[3].as_str()
        );
        assert_eq!(
            claro["colors"]["outline_variant"]["default"]["color"],
            p[5].as_str()
        );
        // Los ANSI salen del papel ya puesto.
        assert_eq!(
            claro["colors"]["term0"],
            claro["colors"]["surface_container_highest"]
        );
        let oscuro = json_matugen(volcado("#101010")).unwrap();
        assert_eq!(oscuro["colors"]["surface"]["default"]["color"], "#101010");
    }
}
