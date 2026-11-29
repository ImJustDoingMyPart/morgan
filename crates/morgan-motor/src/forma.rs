//! Las formas de la hoja de GTK que se repiten: el `box-shadow` y la caja de los paneles.

use vello::Scene;
use vello::kurbo::{Affine, BezPath, Point, Rect, RoundedRect, Shape, Vec2};
use vello::peniko::{BlendMode, Compose, Fill, Gradient, ImageBrush, ImageData, Mix};

use crate::color::{Color, Paleta, con_alfa, mezclar, pincel};

/// `box-shadow` de GTK sobre la caja `r` de radio `radio`: agrandada en `spread` (el radio
/// también), desplazada y desenfocada con sigma = blur / 2. Sin blur, un relleno liso.
#[allow(clippy::too_many_arguments)]
pub fn sombra(
    s: &mut Scene,
    tr: Affine,
    r: Rect,
    radio: f64,
    c: Color,
    (dx, dy): (f64, f64),
    spread: f64,
    blur: f64,
) {
    let r = r.inflate(spread, spread) + Vec2::new(dx, dy);
    let radio = (radio + spread).max(0.0);
    if blur <= 0.0 {
        s.fill(
            Fill::NonZero,
            tr,
            pincel(&c),
            None,
            &RoundedRect::from_rect(r, radio),
        );
    } else {
        s.draw_blurred_rounded_rect(tr, r, pincel(&c), radio, blur / 2.0);
    }
}

/// `linear-gradient(135deg, a, b)` de CSS sobre `r`.
pub fn degrade_135(r: Rect, a: Color, b: Color) -> Gradient {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let largo = (r.width() + r.height()) * s;
    let c = r.center();
    let d = s * largo / 2.0;
    Gradient::new_linear(Point::new(c.x - d, c.y - d), Point::new(c.x + d, c.y + d))
        .with_stops([pincel(&a), pincel(&b)].as_slice())
}

/// `linear-gradient(45deg, a, b)` de CSS sobre `r`: de abajo a la izquierda a arriba a la
/// derecha.
pub fn degrade_45(r: Rect, a: Color, b: Color) -> Gradient {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let largo = (r.width() + r.height()) * s;
    let c = r.center();
    let d = s * largo / 2.0;
    Gradient::new_linear(Point::new(c.x - d, c.y + d), Point::new(c.x + d, c.y - d))
        .with_stops([pincel(&a), pincel(&b)].as_slice())
}

/// `linear-gradient(to right, a, b)` de CSS sobre `r`.
pub fn degrade_horizontal(r: Rect, a: Color, b: Color) -> Gradient {
    Gradient::new_linear(Point::new(r.x0, r.y0), Point::new(r.x1, r.y0))
        .with_stops([pincel(&a), pincel(&b)].as_slice())
}

/// `linear-gradient(to bottom, a, b)` de CSS sobre `r`.
pub fn degrade_vertical(r: Rect, a: Color, b: Color) -> Gradient {
    Gradient::new_linear(Point::new(r.x0, r.y0), Point::new(r.x0, r.y1))
        .with_stops([pincel(&a), pincel(&b)].as_slice())
}

/// Una imagen en `r` (lógicos, bajo `tr`), estirada a su tamaño.
pub fn imagen(s: &mut Scene, tr: Affine, img: &ImageData, r: Rect, alfa: f32) {
    let (w, h) = (f64::from(img.width.max(1)), f64::from(img.height.max(1)));
    let pos = tr * Affine::translate((r.x0, r.y0)) * Affine::scale_non_uniform(r.width() / w, r.height() / h);
    s.draw_image(&ImageBrush::new(img.clone()).with_alpha(alfa), pos);
}

/// Un ícono simbólico (lo que importa es su alfa) pintado de `c`, en `r`.
pub fn mascara(s: &mut Scene, tr: Affine, img: &ImageData, r: Rect, c: Color) {
    s.push_layer(Fill::NonZero, BlendMode::default(), 1.0, tr, &r);
    s.fill(Fill::NonZero, tr, pincel(&c), None, &r);
    s.push_layer(
        Fill::NonZero,
        BlendMode::new(Mix::Normal, Compose::DestIn),
        1.0,
        tr,
        &r,
    );
    imagen(s, tr, img, r, 1.0);
    s.pop_layer();
    s.pop_layer();
}

/// Lo de afuera del anillo de los paneles. Sigue a la sombra de las ventanas (`[appearance]
/// shadow`): negra o el glow del tema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Borde {
    /// Una línea negra de 1 px y una sombra negra suave, centrada: la de las ventanas,
    /// achicada al tamaño de un panel.
    Sombra,
    /// Los dos brillos del anillo, `primary` arriba a la izquierda y `tertiary` abajo a la
    /// derecha, sin línea.
    Brillo,
}

impl Borde {
    /// El id de la sombra de la config; uno que no se conoce, la negra.
    pub fn de(id: &str) -> Borde {
        if id == "glow" {
            Borde::Brillo
        } else {
            Borde::Sombra
        }
    }
}

/// La caja de los paneles (`.control-center` de la hoja de GTK) con su borde de afuera hacia
/// adentro, en `r` (la caja del borde, en lógicos): lo de afuera según `borde`, el anillo de
/// 2 px (`primary` arriba y a la izquierda, `tertiary` abajo y a la derecha, partido en
/// diagonal en las esquinas, como GTK) y el fondo translúcido.
///
/// Todo lo de afuera queda por debajo de 0,5 de alfa (salvo la línea): el blur de la capa
/// (`ignore_alpha` 0,5) no lo alcanza y no se ve una franja desenfocada alrededor.
pub fn panel(s: &mut Scene, tr: Affine, p: &Paleta, opacidad: f32, r: Rect, borde: Borde) {
    const RADIO: f64 = 4.0;
    const BORDE: f64 = 2.0;
    let rr = RoundedRect::from_rect(r, RADIO);
    // Las sombras van solo por fuera: el fondo es translúcido y no tienen que verse a través.
    let mut afuera = BezPath::new();
    afuera.extend(r.inflate(16.0, 16.0).path_elements(0.1));
    afuera.extend(rr.path_elements(0.1));
    s.push_layer(Fill::EvenOdd, BlendMode::default(), 1.0, tr, &afuera);
    let negro = |a| [0.0, 0.0, 0.0, a];
    let capas: &[(Color, (f64, f64), f64, f64)] = match borde {
        Borde::Sombra => &[
            (negro(0.5), (0.0, 0.0), 1.0, 6.0),
            (negro(1.0), (0.0, 0.0), 1.0, 0.0),
        ],
        Borde::Brillo => &[
            (con_alfa(&p.tertiary, 0.3), (1.0, 1.0), 1.0, 5.0),
            (con_alfa(&p.primary, 0.3), (-1.0, -1.0), 1.0, 5.0),
        ],
    };
    for (c, d, spread, blur) in capas {
        sombra(s, tr, r, RADIO, *c, *d, *spread, *blur);
    }
    s.pop_layer();
    let adentro = RoundedRect::from_rect(r.inflate(-BORDE, -BORDE), RADIO - BORDE);
    let fondo = con_alfa(
        &p.surface_container_low,
        p.surface_container_low[3] * opacidad,
    );
    s.fill(Fill::NonZero, tr, pincel(&fondo), None, &adentro);
    anillo(s, tr, r, RADIO, BORDE, p.primary, p.tertiary);
}

/// Las medidas de lo que va adentro de un `marco`: el menú de la bandeja y el globo del dock.
pub mod menu {
    pub const MIN: f64 = 150.0;
    /// La línea del marco (1) y el relleno hasta el contenido (3).
    pub const BORDE_Y_RELLENO: f64 = 4.0;
    /// Del recuadro a sus filas.
    pub const LISTA: f64 = 2.0;
    pub const FILA_X: f64 = 8.0;
    /// Filas de 24 con la letra de 10 pt (3 + 18 + 3).
    pub const FILA_Y: f64 = 3.0;
    /// Del borde de lo que va sin recuadro a su texto: alineado con el de las filas.
    pub const BOTON_X: f64 = LISTA + FILA_X;
    pub const RADIO_RECUADRO: f64 = 4.0;
    pub const RADIO_FILA: f64 = 3.0;
    pub const ENTRE: f64 = 10.0;
    pub const ENTRE_BLOQUES: f64 = 4.0;
    /// La letra de la fecha de la barra: 10 pt.
    pub const PX: f32 = 40.0 / 3.0;
    /// Un globo de puro texto (el nombre de una app, la ayuda de la barra): del marco al texto,
    /// a los lados y arriba y abajo. Es el pariente grande del globito del tiempo de las cuotas.
    pub const SOLO_X: f64 = 8.0;
    pub const SOLO_Y: f64 = 4.0;
    /// El nombre en un globo de puro texto; en el título de un menú, 700.
    pub const PESO_NOMBRE: f32 = 600.0;
    /// Los alfas del recuadro (`on_surface`) y de la fila bajo el puntero (`primary`).
    pub const TINTE_RECUADRO: f32 = 0.04;
    pub const TINTE_FILA: f32 = 0.14;

    /// El lugar de la sombra alrededor del marco de un globo.
    pub const SOMBRA: f64 = 8.0;
    /// Un globo mide lo que su contenido, hasta acá de borde a borde.
    pub const GLOBO_MAX: f64 = 210.0;
    /// Del borde de un globo a su texto.
    pub const GLOBO_X: f64 = BORDE_Y_RELLENO + BOTON_X;
    /// Lo que le queda al texto en el globo más ancho.
    pub const GLOBO_TEXTO_MAX: f64 = GLOBO_MAX - 2.0 * GLOBO_X;

    /// El ancho de un globo, de borde a borde, para un contenido de `ancho`.
    pub fn ancho_globo(ancho: f64) -> f64 {
        (ancho + 2.0 * GLOBO_X).min(GLOBO_MAX).ceil()
    }

    /// El de un globo de puro texto.
    pub fn ancho_solo(ancho: f64) -> f64 {
        (ancho + 2.0 * SOLO_X).min(GLOBO_MAX).ceil()
    }
}

/// La caja de lo chico y pasajero (el menú de la bandeja, el globo del dock): sin anillo, una línea neutra de 1 px
/// adentro de `r` y una sombra suave solo por fuera. `escala` lleva la caja a píxeles enteros:
/// una línea entre dos píxeles se ve más gruesa de un lado que del otro.
pub fn marco(s: &mut Scene, tr: Affine, escala: f64, p: &Paleta, opacidad: f32, r: Rect) {
    const RADIO: f64 = 4.0;
    let entero = |v: f64| (v * escala).round() / escala;
    let r = Rect::new(entero(r.x0), entero(r.y0), entero(r.x1), entero(r.y1));
    let linea = escala.round().max(1.0) / escala;
    let rr = RoundedRect::from_rect(r, RADIO);
    let mut afuera = BezPath::new();
    afuera.extend(r.inflate(16.0, 16.0).path_elements(0.1));
    afuera.extend(rr.path_elements(0.1));
    s.push_layer(Fill::EvenOdd, BlendMode::default(), 1.0, tr, &afuera);
    sombra(s, tr, r, RADIO, [0.0, 0.0, 0.0, 0.4], (0.0, 2.0), 0.0, 8.0);
    s.pop_layer();
    let fondo = con_alfa(
        &p.surface_container_low,
        p.surface_container_low[3] * opacidad,
    );
    s.fill(Fill::NonZero, tr, pincel(&fondo), None, &rr);
    let adentro = RoundedRect::from_rect(r.inflate(-linea, -linea), RADIO - linea);
    let mut borde = BezPath::new();
    borde.extend(rr.path_elements(0.1));
    borde.extend(adentro.path_elements(0.1));
    s.fill(Fill::EvenOdd, tr, pincel(&p.outline_variant), None, &borde);
}

/// Un anillo de `ancho` adentro de `r` (un `border` de GTK), `a` arriba y a la izquierda, `b`
/// abajo y a la derecha, partido en diagonal en las esquinas como lo parte GTK: el de los
/// paneles y el destello de lo elegido en el launcher.
pub fn anillo(s: &mut Scene, tr: Affine, r: Rect, radio: f64, ancho: f64, a: Color, b: Color) {
    let rr = RoundedRect::from_rect(r, radio);
    let adentro = RoundedRect::from_rect(r.inflate(-ancho, -ancho), (radio - ancho).max(0.0));
    let mut anillo = BezPath::new();
    anillo.extend(rr.path_elements(0.1));
    anillo.extend(adentro.path_elements(0.1));
    // Arriba a la izquierda de la diagonal que une las esquinas de adentro: `a`.
    let mut arriba = BezPath::new();
    arriba.move_to((r.x0, r.y0));
    arriba.line_to((r.x1, r.y0));
    arriba.line_to((r.x1 - ancho, r.y0 + ancho));
    arriba.line_to((r.x0 + ancho, r.y1 - ancho));
    arriba.line_to((r.x0, r.y1));
    arriba.close_path();
    let mut abajo = BezPath::new();
    abajo.move_to((r.x1, r.y0));
    abajo.line_to((r.x1, r.y1));
    abajo.line_to((r.x0, r.y1));
    abajo.line_to((r.x0 + ancho, r.y1 - ancho));
    abajo.line_to((r.x1 - ancho, r.y0 + ancho));
    abajo.close_path();
    for (lado, c) in [(arriba, a), (abajo, b)] {
        s.push_clip_layer(Fill::NonZero, tr, &lado);
        s.fill(Fill::EvenOdd, tr, pincel(&c), None, &anillo);
        s.pop_layer();
    }
}

/// El anillo de una tarjeta suelta (el OSD, un toast).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anillo {
    /// `primary` arriba a la izquierda, `tertiary` abajo a la derecha y la mezcla en el medio.
    Bicolor,
    /// De un color, con su propio brillo (un toast crítico, en `error`).
    Liso(Color),
}

/// La tarjeta del OSD y de los toasts (`.osd` y `.floating-notifications .notification` de la
/// hoja de GTK), en `r` (la caja del fondo, en lógicos): el anillo asoma 2 px por fuera, con lo
/// de afuera según `borde` (el glow tenue, con spread 3, o la sombra negra con su línea), y
/// adentro el fondo translúcido.
#[allow(clippy::too_many_arguments)]
pub fn tarjeta(
    s: &mut Scene,
    tr: Affine,
    p: &Paleta,
    opacidad: f32,
    borde: Borde,
    r: Rect,
    anillo: Anillo,
) {
    const RADIO: f64 = 4.0;
    let rr = RoundedRect::from_rect(r, RADIO);
    // Las sombras van solo por fuera: el fondo es translúcido y no tienen que verse a través.
    let mut afuera = BezPath::new();
    afuera.extend(r.inflate(16.0, 16.0).path_elements(0.1));
    afuera.extend(rr.path_elements(0.1));
    s.push_layer(Fill::EvenOdd, BlendMode::default(), 1.0, tr, &afuera);
    let negro = |a| [0.0, 0.0, 0.0, a];
    // `box-shadow` de GTK, de la de abajo a la de arriba.
    let capas: Vec<(Color, (f64, f64), f64, f64)> = match (anillo, borde) {
        (Anillo::Bicolor, b) => {
            let mut v = match b {
                Borde::Brillo => vec![
                    (con_alfa(&p.tertiary, 0.3), (1.0, 1.0), 3.0, 5.0),
                    (con_alfa(&p.primary, 0.3), (-1.0, -1.0), 3.0, 5.0),
                ],
                // La sombra suave y una línea negra de 1 px por fuera del anillo.
                Borde::Sombra => vec![
                    (negro(0.5), (0.0, 0.0), 3.0, 4.0),
                    (negro(1.0), (0.0, 0.0), 3.0, 0.0),
                ],
            };
            v.extend([
                (mezclar(&p.primary, &p.tertiary, 0.5), (0.0, 0.0), 2.0, 0.0),
                (p.tertiary, (1.0, 1.0), 1.0, 0.0),
                (p.primary, (-1.0, -1.0), 1.0, 0.0),
            ]);
            v
        }
        (Anillo::Liso(c), Borde::Brillo) => vec![
            (con_alfa(&c, 0.5), (0.0, 0.0), 2.0, 4.0),
            (c, (0.0, 0.0), 2.0, 0.0),
        ],
        (Anillo::Liso(c), Borde::Sombra) => vec![
            (negro(0.5), (0.0, 0.0), 3.0, 4.0),
            (negro(1.0), (0.0, 0.0), 3.0, 0.0),
            (c, (0.0, 0.0), 2.0, 0.0),
        ],
    };
    for (c, d, spread, blur) in capas {
        sombra(s, tr, r, RADIO, c, d, spread, blur);
    }
    s.pop_layer();
    let fondo = con_alfa(
        &p.surface_container_low,
        p.surface_container_low[3] * opacidad,
    );
    s.fill(Fill::NonZero, tr, pincel(&fondo), None, &rr);
}
