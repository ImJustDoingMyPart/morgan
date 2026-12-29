//! Una salida entera en una `Scene` del motor: el fondo y, encima, las tarjetas (`tarjetas.rs`)
//! con la presencia de la salida del puntero.

use morgan_motor::Scene;
use morgan_motor::kurbo::{Affine, BezPath, Rect, RoundedRect};
use morgan_motor::peniko::{BlendMode, Fill, ImageBrush, ImageData, ImageQuality};

use crate::escena::*;
use crate::tarjetas::{self, Cache};
use crate::texto;
use morgan_motor::color::pincel;

/// Grosor del anillo bicolor de la cuenta.
pub(crate) const BORDE: f64 = 2.0;

/// Los textos armados de una salida. Se rehacen cuando cambia la versión del estado.
pub struct Rotulos {
    pub version: u64,
    /// Los textos y el mes de las tarjetas (`tarjetas.rs`).
    pub tarjetas: Cache,
}

impl Rotulos {
    pub fn nuevo(version: u64) -> Self {
        Rotulos {
            version,
            tarjetas: Cache::default(),
        }
    }

    /// La versión incluye Bloq Mayús: cambia el aviso.
    pub fn version_de(e: &Estado) -> u64 {
        e.version_textos * 4 + e.mayus as u64 + 2 * e.ojo as u64
    }
}

/// El fondo ya desenfocado, como lo quiere el motor.
pub struct Fondo {
    pub imagen: ImageData,
    pub achicada: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn pintar(
    s: &mut Scene,
    e: &Estado,
    rot: &mut Rotulos,
    textos: &mut texto::Textos,
    fondo: Option<&Fondo>,
    (ancho, alto): (u32, u32),
    escala: f64,
    presencia: f32,
    t: i64,
) {
    s.reset();
    let (w, h) = (ancho as f64, alto as f64);
    let todo = Rect::new(0.0, 0.0, w * escala, h * escala);
    let opacidad = e.opacidad(t);
    if opacidad <= 0.001 {
        return;
    }
    s.push_layer(
        Fill::NonZero,
        BlendMode::default(),
        opacidad,
        Affine::IDENTITY,
        &todo,
    );

    match fondo {
        Some(f) => {
            let (iw, ih) = (
                f.imagen.width as f64 * f.achicada,
                f.imagen.height as f64 * f.achicada,
            );
            let k = (w * escala / iw).max(h * escala / ih);
            let tr = Affine::translate(((w * escala - iw * k) / 2.0, (h * escala - ih * k) / 2.0))
                * Affine::scale(k * f.achicada);
            let brocha = ImageBrush::new(f.imagen.clone()).with_quality(ImageQuality::Medium);
            s.draw_image(&brocha, tr);
        }
        None => s.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            pincel(&e.paleta.surface),
            None,
            &todo,
        ),
    }

    // Lo de encima del fondo solo en la salida del puntero (`Presencia`).
    if presencia <= 0.001 {
        s.pop_layer();
        return;
    }
    let capa = presencia < 0.999;
    if capa {
        s.push_layer(
            Fill::NonZero,
            BlendMode::default(),
            presencia,
            Affine::IDENTITY,
            &todo,
        );
    }

    tarjetas::pintar(s, e, rot, textos, (ancho, alto), escala, t);
    if capa {
        s.pop_layer();
    }
    s.pop_layer();
}

/// El borde: arriba e izquierda con el primer color, abajo y derecha con el segundo; se juntan
/// en diagonal en las esquinas, como los bordes de GTK.
pub(crate) fn anillo_bicolor(s: &mut Scene, tr: Affine, par: &[Color; 2], fuera: &RoundedRect) {
    let (w, h) = (fuera.width(), fuera.height());
    let fuera = *fuera;
    let radio = fuera.radii().top_left;
    let dentro = RoundedRect::new(BORDE, BORDE, w - BORDE, h - BORDE, radio - BORDE / 2.0);
    let mut anillo = BezPath::new();
    anillo.extend(morgan_motor::kurbo::Shape::path_elements(&fuera, 0.1));
    anillo.extend(morgan_motor::kurbo::Shape::path_elements(&dentro, 0.1));
    s.push_layer(Fill::EvenOdd, BlendMode::default(), 1.0, tr, &anillo);
    s.fill(Fill::NonZero, tr, pincel(&par[1]), None, &fuera.rect());
    let mut arriba = BezPath::new();
    arriba.move_to((0.0, 0.0));
    arriba.line_to((w, 0.0));
    arriba.line_to((w - BORDE, BORDE));
    arriba.line_to((BORDE, h - BORDE));
    arriba.line_to((0.0, h));
    arriba.close_path();
    s.fill(Fill::NonZero, tr, pincel(&par[0]), None, &arriba);
    s.pop_layer();
}
