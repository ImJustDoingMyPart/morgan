//! Color sin dependencias: OKLCH, contraste WCAG y el ajuste de un acento a un piso de contraste.
//! Lo comparten el motor de temas (`morgan-temas`) y la pantalla de bloqueo (`morgan-lock`),
//! para que oscurecer o aclarar un acento siga una sola regla: mismo matiz y, como mínimo, el
//! mismo croma (el color no se desvanece ni se ensucia al cambiar de luminosidad).
//!
//! Los colores son sRGB de 0 a 1, de 8 bits (cada canal es un múltiplo de 1/255).

pub type Rgb = [f64; 3];

fn lineal(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn gamma(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// Luminancia relativa (WCAG 2.1), de 0 (negro) a 1 (blanco).
pub fn luminancia(c: Rgb) -> f64 {
    let [r, g, b] = c.map(lineal);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Relación de contraste WCAG entre dos colores (>= 1).
pub fn contraste(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminancia(a), luminancia(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// sRGB a OKLCH: luminosidad (0 a 1), croma y matiz (0 a 360).
pub fn a_oklch(c: Rgb) -> (f64, f64, f64) {
    let [r, g, b] = c.map(lineal);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let ll = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
    let a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
    let bb = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
    (ll, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0))
}

fn canales(l: f64, c: f64, h: f64) -> [f64; 3] {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_,
        -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701 * s_,
    ]
}

/// El croma más alto que entra en sRGB con esa luminosidad y ese matiz, hasta `c`.
fn croma_en_gama(l: f64, c: f64, h: f64) -> f64 {
    let dentro = |c: f64| canales(l, c, h).iter().all(|x| (-0.0005..=1.0005).contains(x));
    if dentro(c) {
        return c;
    }
    let (mut lo, mut hi) = (0.0, c);
    for _ in 0..30 {
        let m = (lo + hi) / 2.0;
        if dentro(m) { lo = m } else { hi = m }
    }
    lo
}

/// OKLCH a sRGB de 8 bits. Fuera de la gama se baja el croma hasta entrar: el matiz se conserva.
pub fn de_oklch(l: f64, c: f64, h: f64) -> Rgb {
    canales(l, croma_en_gama(l, c, h), h).map(|x| (gamma(x) * 255.0).round() / 255.0)
}

/// `#rrggbb` a sRGB.
pub fn desde_hex(hex: &str) -> Option<Rgb> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| f64::from(v) / 255.0);
    Some([c(0)?, c(2)?, c(4)?])
}

/// sRGB a `#rrggbb`.
pub fn a_hex(c: Rgb) -> String {
    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))
}

/// Hacia dónde se mueve la luminosidad al ajustar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sentido {
    /// Sobre un fondo claro: el acento se oscurece hasta leerse.
    Oscurecer,
    /// Sobre un fondo oscuro: el acento se aclara hasta leerse.
    Aclarar,
}

/// `col`, o su versión más cercana en luminosidad que contrasta `minimo`:1 con todos los
/// `fondos`. Conserva el matiz y el croma: el croma objetivo es el del color o `croma_min`, el
/// que sea mayor (con un tope por la gama sRGB en cada luminosidad). Con `croma_min` en 0 solo
/// se evita perder croma; con uno propio, un acento apagado se avivia. Un color que ya cumple y
/// ya tiene el croma pedido vuelve idéntico.
pub fn ajustar_acento(col: Rgb, fondos: &[Rgb], minimo: f64, croma_min: f64, sentido: Sentido) -> Rgb {
    let (l, c, h) = a_oklch(col);
    let objetivo = c.max(croma_min);
    let cumple = |x: Rgb| fondos.iter().all(|f| contraste(x, *f) >= minimo);
    if objetivo <= c && cumple(col) {
        return col;
    }
    const PASOS: u32 = 1000;
    let meta = if sentido == Sentido::Oscurecer { 0.0 } else { 1.0 };
    for k in 0..=PASOS {
        let x = de_oklch(l + (meta - l) * f64::from(k) / f64::from(PASOS), objetivo, h);
        if cumple(x) {
            return x;
        }
    }
    de_oklch(meta, 0.0, 0.0)
}

/// Para lo que se mira y no se lee (un borde, una estela): `col` sube de luminosidad hasta el
/// color más claro que todavía contrasta `minimo`:1 con todos los `fondos`, con el mismo matiz y
/// el croma de `col` o `croma_min`, el que sea mayor. Si `col` ya no cumple, vuelve ajustado
/// como un acento de texto. A luminosidad baja los cálidos (rojos, amarillos) se ven marrones
/// aunque tengan croma: subirla es lo que los deja vivos.
pub fn acento_grafico(col: Rgb, fondos: &[Rgb], minimo: f64, croma_min: f64) -> Rgb {
    let (l, c, h) = a_oklch(col);
    let objetivo = c.max(croma_min);
    let cumple = |x: Rgb| fondos.iter().all(|f| contraste(x, *f) >= minimo);
    if !cumple(de_oklch(l, objetivo, h)) {
        return ajustar_acento(col, fondos, minimo, croma_min, Sentido::Oscurecer);
    }
    let mut mejor = de_oklch(l, objetivo, h);
    for k in 1..=1000 {
        let x = de_oklch(l + f64::from(k) * 0.001, objetivo, h);
        if a_oklch(x).0 > 0.95 || !cumple(x) {
            break;
        }
        mejor = x;
    }
    mejor
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(h: &str) -> Rgb {
        desde_hex(h).unwrap()
    }

    fn dif_matiz(a: f64, b: f64) -> f64 {
        let d = (a - b).abs() % 360.0;
        d.min(360.0 - d)
    }

    #[test]
    fn oklch_de_ida_y_vuelta() {
        for c in ["#907aa9", "#268bd2", "#efe4c2", "#000000", "#ffffff"] {
            let (l, cr, h) = a_oklch(hex(c));
            assert_eq!(a_hex(de_oklch(l, cr, h)), c);
        }
    }

    #[test]
    fn un_acento_que_cumple_vuelve_igual() {
        let c = hex("#1f1f1f");
        assert_eq!(ajustar_acento(c, &[hex("#fdf6e3")], 4.5, 0.0, Sentido::Oscurecer), c);
    }

    #[test]
    fn oscurecer_conserva_matiz_y_croma() {
        let fondo = hex("#eee8d5");
        for orig in ["#268bd2", "#859900", "#b58900", "#d33682", "#6c71c4", "#2aa198"] {
            let c = hex(orig);
            let n = ajustar_acento(c, &[fondo], 5.5, 0.0, Sentido::Oscurecer);
            assert!(contraste(n, fondo) >= 5.5, "{orig}");
            let ((_, c0, h0), (_, c1, h1)) = (a_oklch(c), a_oklch(n));
            assert!(dif_matiz(h0, h1) < 3.0, "{orig}: matiz {h0:.0} a {h1:.0}");
            // El croma no baja, salvo lo que la gama sRGB no deje a esa luminosidad.
            let (l1, tope) = (a_oklch(n).0, croma_en_gama(a_oklch(n).0, c0, h1));
            assert!(c1 >= tope - 0.006, "{orig}: croma {c0:.3} a {c1:.3} (L {l1:.2}, tope {tope:.3})");
        }
    }

    #[test]
    fn el_piso_de_croma_aviva_un_acento_apagado() {
        let fondo = hex("#fceae7");
        let apagado = hex("#894640");
        let n = ajustar_acento(apagado, &[fondo], 5.5, 0.10, Sentido::Oscurecer);
        assert!(a_oklch(n).1 >= 0.10 - 0.005, "{n:?}");
        assert!(contraste(n, fondo) >= 5.5);
        assert!(dif_matiz(a_oklch(n).2, a_oklch(apagado).2) < 3.0);
    }

    #[test]
    fn aclarar_sobre_tinta_conserva_el_croma() {
        let tinta = hex("#231918");
        let n = ajustar_acento(hex("#894640"), &[tinta], 5.5, 0.0, Sentido::Aclarar);
        assert!(contraste(n, tinta) >= 5.5);
        let (l1, _, h1) = a_oklch(n);
        let tope = croma_en_gama(l1, a_oklch(hex("#894640")).1, h1);
        assert!(a_oklch(n).1 >= tope - 0.006);
    }

    #[test]
    fn el_acento_grafico_es_el_mas_claro_que_llega_al_piso() {
        let fondo = hex("#fceae7");
        let n = acento_grafico(hex("#8c443d"), &[fondo], 3.5, 0.10);
        let k = contraste(n, fondo);
        assert!((3.5..3.6).contains(&k), "{k:.2}");
        assert!(a_oklch(n).0 > a_oklch(hex("#8c443d")).0);
        assert!(dif_matiz(a_oklch(n).2, a_oklch(hex("#8c443d")).2) < 3.0);
        assert!(a_oklch(n).1 >= 0.10 - 0.01);
    }
}
