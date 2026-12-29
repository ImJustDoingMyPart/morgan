//! Lo que se va a dibujar, grabado paso a paso y sin tocar la GPU: cada hilo arma su [`Scene`]
//! sin tomar nada, y el `Dibujante` la traduce con el candado de la GPU tomado (los glifos
//! necesitan lo que guarda el renderer). Los métodos son los de `vello::Scene` que usa morgan.

use crate::Glyph;
use crate::kurbo::{Affine, BezPath, Rect, Shape, Stroke};
use crate::peniko::{BlendMode, Brush, BrushRef, Color, Fill, FontData, ImageBrush, ImageBrushRef};

/// Cuánto se puede apartar de la curva un camino que no viene en Béziers, en px.
const TOLERANCIA: f64 = 0.1;

/// Los rectángulos van aparte: el renderer los pinta sin pasar por el trazado de caminos.
pub(crate) enum Forma {
    Rect(Rect),
    Camino(BezPath),
}

impl Forma {
    fn de(forma: &impl Shape) -> Forma {
        match forma.as_rect() {
            Some(r) => Forma::Rect(r.abs()),
            None => Forma::Camino(forma.to_path(TOLERANCIA)),
        }
    }
}

pub(crate) enum Paso {
    Llenar {
        regla: Fill,
        tr: Affine,
        pincel: Brush,
        tr_pincel: Option<Affine>,
        forma: Forma,
    },
    Trazar {
        trazo: Stroke,
        tr: Affine,
        pincel: Brush,
        tr_pincel: Option<Affine>,
        camino: BezPath,
    },
    Imagen {
        img: ImageBrush,
        tr: Affine,
    },
    Glifos(Tirada),
    Capa {
        regla: Fill,
        mezcla: BlendMode,
        alfa: f32,
        tr: Affine,
        recorte: BezPath,
    },
    Quitar,
    Borrosa {
        tr: Affine,
        r: Rect,
        color: Color,
        radio: f64,
        sigma: f64,
    },
}

/// Glifos de una fuente, a un tamaño y con un pincel.
pub(crate) struct Tirada {
    pub fuente: FontData,
    pub tam: f32,
    pub tr: Affine,
    pub coords: Vec<i16>,
    pub hint: bool,
    pub pincel: Brush,
    pub regla: Fill,
    pub glifos: Vec<Glyph>,
}

#[derive(Default)]
pub struct Scene {
    pub(crate) pasos: Vec<Paso>,
}

impl Scene {
    pub fn new() -> Scene {
        Scene::default()
    }

    pub fn reset(&mut self) {
        self.pasos.clear();
    }

    pub fn fill<'b>(
        &mut self,
        regla: Fill,
        tr: Affine,
        pincel: impl Into<BrushRef<'b>>,
        tr_pincel: Option<Affine>,
        forma: &impl Shape,
    ) {
        self.pasos.push(Paso::Llenar {
            regla,
            tr,
            pincel: pincel.into().to_owned(),
            tr_pincel,
            forma: Forma::de(forma),
        });
    }

    pub fn stroke<'b>(
        &mut self,
        trazo: &Stroke,
        tr: Affine,
        pincel: impl Into<BrushRef<'b>>,
        tr_pincel: Option<Affine>,
        forma: &impl Shape,
    ) {
        self.pasos.push(Paso::Trazar {
            trazo: trazo.clone(),
            tr,
            pincel: pincel.into().to_owned(),
            tr_pincel,
            camino: forma.to_path(TOLERANCIA),
        });
    }

    pub fn draw_image<'b>(&mut self, img: impl Into<ImageBrushRef<'b>>, tr: Affine) {
        self.pasos.push(Paso::Imagen {
            img: img.into().to_owned(),
            tr,
        });
    }

    pub fn push_layer(
        &mut self,
        regla: Fill,
        mezcla: impl Into<BlendMode>,
        alfa: f32,
        tr: Affine,
        recorte: &impl Shape,
    ) {
        self.pasos.push(Paso::Capa {
            regla,
            mezcla: mezcla.into(),
            alfa: alfa.clamp(0.0, 1.0),
            tr,
            recorte: recorte.to_path(TOLERANCIA),
        });
    }

    pub fn push_clip_layer(&mut self, regla: Fill, tr: Affine, recorte: &impl Shape) {
        self.push_layer(regla, BlendMode::default(), 1.0, tr, recorte);
    }

    pub fn pop_layer(&mut self) {
        self.pasos.push(Paso::Quitar);
    }

    pub fn draw_blurred_rounded_rect(
        &mut self,
        tr: Affine,
        r: Rect,
        color: Color,
        radio: f64,
        sigma: f64,
    ) {
        self.pasos.push(Paso::Borrosa {
            tr,
            r,
            color,
            radio,
            sigma,
        });
    }

    pub fn draw_glyphs(&mut self, fuente: &FontData) -> Glifos<'_> {
        Glifos {
            escena: self,
            tirada: Tirada {
                fuente: fuente.clone(),
                tam: 16.0,
                tr: Affine::IDENTITY,
                coords: Vec::new(),
                hint: false,
                pincel: Brush::Solid(Color::BLACK),
                regla: Fill::NonZero,
                glifos: Vec::new(),
            },
        }
    }
}

/// Lo que devuelve [`Scene::draw_glyphs`]: se graba recién con [`Glifos::draw`].
#[must_use]
pub struct Glifos<'a> {
    escena: &'a mut Scene,
    tirada: Tirada,
}

impl Glifos<'_> {
    pub fn font_size(mut self, tam: f32) -> Self {
        self.tirada.tam = tam;
        self
    }

    pub fn transform(mut self, tr: Affine) -> Self {
        self.tirada.tr = tr;
        self
    }

    pub fn normalized_coords(mut self, coords: &[i16]) -> Self {
        self.tirada.coords = coords.to_vec();
        self
    }

    pub fn hint(mut self, hint: bool) -> Self {
        self.tirada.hint = hint;
        self
    }

    pub fn brush<'b>(mut self, pincel: impl Into<BrushRef<'b>>) -> Self {
        self.tirada.pincel = pincel.into().to_owned();
        self
    }

    pub fn draw(mut self, regla: Fill, glifos: impl Iterator<Item = Glyph>) {
        self.tirada.regla = regla;
        self.tirada.glifos = glifos.collect();
        self.escena.pasos.push(Paso::Glifos(self.tirada));
    }
}
