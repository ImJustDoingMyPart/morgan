//! Los emoji que la fuente trae como mapa de bits (Noto Color Emoji): vello_gpu no los dibuja,
//! así que se sacan de la fuente una vez y van como cualquier otra imagen.

use std::collections::HashMap;
use std::io::Cursor;

use skrifa::bitmap::{BitmapData, Origin};
use skrifa::instance::Size;
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::Glyph;
use crate::escena::Tirada;
use crate::kurbo::{Affine, Vec2};
use crate::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

/// Cuántos se guardan de un cuadro para otro: los que entran en pantalla en el selector del
/// launcher, que tiene miles (cada uno son unos 70 KB).
const GUARDADOS: usize = 128;

/// La fuente, su cara, el tamaño (en bits) y el glifo.
type Clave = (u64, u32, u32, u32);

struct Emoji {
    img: ImageData,
    /// Del origen del glifo a la imagen.
    lugar: Affine,
    cuadro: u64,
}

#[derive(Default)]
pub(crate) struct Emojis {
    /// `None` si el glifo no es un mapa de bits o no se pudo leer.
    vistos: HashMap<Clave, Option<Emoji>>,
    cuadro: u64,
}

impl Emojis {
    /// Al empezar cada cuadro: si hay de más, quedan los del anterior.
    pub fn otro_cuadro(&mut self) {
        if self.vistos.len() > GUARDADOS {
            let ultimo = self.cuadro;
            self.vistos
                .retain(|_, e| e.as_ref().is_some_and(|e| e.cuadro == ultimo));
        }
        self.cuadro += 1;
    }

    /// La imagen de `g` y dónde va, si es un mapa de bits de `fuente`.
    pub fn de(&mut self, fuente: &FontRef, t: &Tirada, g: &Glyph) -> Option<(ImageData, Affine)> {
        let clave = (t.fuente.data.id(), t.fuente.index, t.tam.to_bits(), g.id);
        let e = self
            .vistos
            .entry(clave)
            .or_insert_with(|| leer(fuente, t.tam, g.id))
            .as_mut()?;
        e.cuadro = self.cuadro;
        let origen = Affine::translate((f64::from(g.x), f64::from(g.y)));
        Some((e.img.clone(), t.tr * origen * e.lugar))
    }
}

fn leer(fuente: &FontRef, tam: f32, glifo: u32) -> Option<Emoji> {
    let b = fuente
        .bitmap_strikes()
        .glyph_for_size(Size::new(tam), GlyphId::new(glifo))?;
    // PNG es lo que traen las fuentes de emoji; las de píxeles crudos tienen además contornos.
    let BitmapData::Png(datos) = b.data else {
        return None;
    };
    let mut png = png::Decoder::new(Cursor::new(datos));
    png.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut png = png.read_info().ok()?;
    if png.output_color_type() != (png::ColorType::Rgba, png::BitDepth::Eight) {
        return None;
    }
    let mut px = vec![0; png.output_buffer_size()?];
    let info = png.next_frame(&mut px).ok()?;
    let img = ImageData {
        data: Blob::from(px),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
        width: info.width,
        height: info.height,
    };
    // La misma cuenta que vello 0.11 (`scene.rs`), que la tomó de Skia.
    let em = tam / f32::from(fuente.head().ok()?.units_per_em());
    let abajo = match b.placement_origin {
        Origin::TopLeft => 0.0,
        Origin::BottomLeft => -f64::from(info.height),
    };
    let lugar = Affine::translate(Vec2::new(
        f64::from(b.bearing_x * em),
        -f64::from(b.bearing_y * em),
    )) * Affine::scale(f64::from(tam / b.ppem_y))
        * Affine::translate(Vec2::new(
            f64::from(b.inner_bearing_x),
            abajo - f64::from(b.inner_bearing_y),
        ));
    Some(Emoji {
        img,
        lugar,
        cuadro: 0,
    })
}
