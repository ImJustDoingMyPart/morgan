//! El motor anterior, vello 0.11, mientras conviven: se va cuando `vello-gpu` queda de fábrica.
//!
//! Escribe colores sin premultiplicar. Un cuadro sin imágenes, texto ni degradados le cuesta
//! todas las imágenes que tenía guardadas: tira el atlas, pero sigue creyendo que están, y salen
//! transparentes hasta que se vuelvan a subir (linebender/vello#1948, abierto). [`con_imagen`]
//! evita que exista ese cuadro.

use std::time::Duration;

use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

use crate::kurbo::Affine;
use crate::peniko::{Blob, Color, ImageAlphaType, ImageBrush, ImageData, ImageFormat};
use crate::wgpu;

/// Cómo se pasa a la superficie lo que dibuja: sobre transparente, lo premultiplica.
pub const MEZCLA: wgpu::BlendState = wgpu::BlendState::ALPHA_BLENDING;
/// Lo que necesita la textura donde dibuja.
pub const USO: wgpu::TextureUsages = wgpu::TextureUsages::STORAGE_BINDING;

pub struct Dibujante {
    device: wgpu::Device,
    cola: wgpu::Queue,
    vello: Renderer,
    /// Lo que se le suma a una escena sin nada que vello resuelva aparte; ver [`con_imagen`].
    invisible: Scene,
    con_invisible: Scene,
}

impl Dibujante {
    pub fn nuevo(device: &wgpu::Device, cola: &wgpu::Queue) -> Dibujante {
        let vello = Renderer::new(
            device,
            RendererOptions {
                antialiasing_support: AaSupport::area_only(),
                ..Default::default()
            },
        )
        .expect("vello");
        Dibujante {
            device: device.clone(),
            cola: cola.clone(),
            vello,
            invisible: pixel_invisible(),
            con_invisible: Scene::new(),
        }
    }

    /// `escena` en `vista` (`Rgba8Unorm`), sobre `fondo`. Manda trabajo a la placa. Devuelve lo
    /// que tardó en preparar la escena: acá, nada.
    pub fn dibujar(
        &mut self,
        escena: &Scene,
        vista: &wgpu::TextureView,
        (w, h): (u32, u32),
        fondo: Color,
    ) -> Result<Duration, String> {
        let params = RenderParams {
            base_color: fondo,
            width: w,
            height: h,
            antialiasing_method: AaConfig::Area,
        };
        let escena = con_imagen(escena, &self.invisible, &mut self.con_invisible);
        self.vello
            .render_to_texture(&self.device, &self.cola, escena, vista, &params)
            .map_err(|e| e.to_string())?;
        Ok(Duration::ZERO)
    }
}

/// Una escena que no pierde el atlas de vello: la misma, más un píxel transparente si no tenía
/// nada que resolver aparte (imágenes, texto, degradados). Sin copiar nada en el caso común.
fn con_imagen<'a>(escena: &'a Scene, invisible: &Scene, copia: &'a mut Scene) -> &'a Scene {
    if !escena.encoding().resources.patches.is_empty() {
        return escena;
    }
    copia.reset();
    copia.append(escena, None);
    copia.append(invisible, None);
    copia
}

fn pixel_invisible() -> Scene {
    let mut s = Scene::new();
    let pixel = ImageData {
        data: Blob::from(vec![0u8; 4]),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::AlphaPremultiplied,
        width: 1,
        height: 1,
    };
    s.draw_image(&ImageBrush::new(pixel), Affine::IDENTITY);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kurbo::Rect;
    use crate::peniko::Fill;

    fn resuelve(s: &Scene) -> bool {
        !s.encoding().resources.patches.is_empty()
    }

    #[test]
    fn ninguna_escena_llega_a_vello_sin_algo_que_resolver() {
        let invisible = pixel_invisible();
        let mut copia = Scene::new();
        assert!(resuelve(&invisible));

        // Vacía, como la banda de ventanas en su primer cuadro.
        let vacia = Scene::new();
        assert!(resuelve(con_imagen(&vacia, &invisible, &mut copia)));

        // Solo formas lisas: conserva lo suyo y suma el píxel.
        let mut lisa = Scene::new();
        lisa.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::WHITE,
            None,
            &Rect::new(0.0, 0.0, 9.0, 9.0),
        );
        let con = con_imagen(&lisa, &invisible, &mut copia);
        assert!(resuelve(con));
        assert_eq!(
            con.encoding().n_paths,
            lisa.encoding().n_paths + invisible.encoding().n_paths
        );
    }

    #[test]
    fn una_escena_con_imagen_pasa_sin_copiarse() {
        let invisible = pixel_invisible();
        let mut copia = Scene::new();
        let con = con_imagen(&invisible, &invisible, &mut copia);
        assert!(std::ptr::eq(con, &invisible));
    }
}
