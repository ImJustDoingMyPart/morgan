//! Lo único de morgan que conoce a vello_gpu: traduce una [`Scene`] grabada y la dibuja. Es
//! dueño del renderer, de lo que este guarda entre cuadros y de una textura por imagen.
//!
//! Entrega los colores premultiplicados.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use skrifa::{FontRef, MetadataProvider};
use vello_gpu::{ImageSource, PaintType, TextureId, TextureRegion};

use crate::Scene;
use crate::emoji::Emojis;
use crate::escena::{Forma, Paso, Tirada};
use crate::kurbo::{Affine, Rect};
use crate::peniko::{
    Blob, Brush, Color, Extend, ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality,
    WeakBlob,
};
use crate::wgpu;

/// Cómo se pasa a la superficie lo que dibuja: ya viene premultiplicado.
pub const MEZCLA: wgpu::BlendState = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
/// Lo que necesita la textura donde dibuja.
pub const USO: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT;

/// vello evaluaba el desenfoque en la esquina de cada píxel y no en su centro: las sombras de
/// morgan siempre estuvieron corridas esto, en píxeles del buffer. Se conserva.
const CORRIDA: Affine = Affine::new([1.0, 0.0, 0.0, 1.0, 0.5, 0.5]);

pub struct Dibujante {
    device: wgpu::Device,
    cola: wgpu::Queue,
    renderer: vello_gpu::Renderer,
    recursos: vello_gpu::Resources,
    escena: vello_gpu::Scene,
    imagenes: Imagenes,
    emojis: Emojis,
}

impl Dibujante {
    pub fn nuevo(device: &wgpu::Device, cola: &wgpu::Queue) -> Dibujante {
        let (renderer, recursos) = vello_gpu::Renderer::new(
            device,
            cola,
            &vello_gpu::RenderTargetConfig {
                format: wgpu::TextureFormat::Rgba8Unorm,
                width: 1,
                height: 1,
            },
        );
        Dibujante {
            device: device.clone(),
            cola: cola.clone(),
            renderer,
            recursos,
            escena: vello_gpu::Scene::new(1, 1),
            imagenes: Imagenes::default(),
            emojis: Emojis::default(),
        }
    }

    /// `escena` en `vista` (`Rgba8Unorm`), sobre `fondo`. Manda trabajo a la placa. Devuelve lo
    /// que tardó en traducir la escena.
    pub fn dibujar(
        &mut self,
        escena: &Scene,
        vista: &wgpu::TextureView,
        (w, h): (u32, u32),
        fondo: Color,
    ) -> Result<Duration, String> {
        let desde = Instant::now();
        let lado = |v: u32| u16::try_from(v).map_err(|_| format!("{w}×{h} no entra"));
        self.escena.reset_with(vello_gpu::ResetOptions {
            size: Some((lado(w)?, lado(h)?)),
            shrink: false,
        });
        self.emojis.otro_cuadro();
        self.imagenes.soltar_sin_dueno();
        for paso in &escena.pasos {
            self.traducir(paso);
        }
        let preparacion = desde.elapsed();
        let mut enc = self.device.create_command_encoder(&Default::default());
        let mut opciones = vello_gpu::RenderOptions::default();
        opciones.target_init =
            vello_gpu::TargetInit::Clear(vello_gpu::ClearSettings::Viewport { color: fondo });
        let r = self.renderer.render(
            &self.escena,
            &mut self.recursos,
            &mut enc,
            vello_gpu::RenderTarget {
                view: vista,
                depth_view: None,
            },
            &self.imagenes.enlaces,
            opciones,
        );
        // También si falló: el renderer cuenta con que lo que ya anotó se mande.
        self.cola.submit([enc.finish()]);
        r.map(|()| preparacion).map_err(|e| e.to_string())
    }

    fn traducir(&mut self, paso: &Paso) {
        match paso {
            Paso::Llenar {
                regla,
                tr,
                pincel,
                tr_pincel,
                forma,
            } => {
                if !self.pincel(*tr, pincel, *tr_pincel) {
                    return;
                }
                match forma {
                    Forma::Rect(r) => self.escena.fill_rect(r),
                    Forma::Camino(c) => {
                        self.escena.set_fill_rule(*regla);
                        self.escena.fill_path(c);
                    }
                }
            }
            Paso::Trazar {
                trazo,
                tr,
                pincel,
                tr_pincel,
                camino,
            } => {
                if self.pincel(*tr, pincel, *tr_pincel) {
                    self.escena.set_stroke(trazo.clone());
                    self.escena.stroke_path(camino);
                }
            }
            Paso::Imagen { img, tr } => self.dibujar_imagen(img, *tr),
            Paso::Glifos(t) => self.glifos(t),
            Paso::Capa {
                regla,
                mezcla,
                alfa,
                tr,
                recorte,
            } => {
                self.escena.set_transform(*tr);
                self.escena.set_fill_rule(*regla);
                self.escena
                    .push_layer(Some(recorte), Some(*mezcla), Some(*alfa), None, None);
            }
            Paso::Quitar => self.escena.pop_layer(),
            Paso::Borrosa {
                tr,
                r,
                color,
                radio,
                sigma,
            } => {
                self.escena.set_transform(CORRIDA * *tr);
                self.escena.reset_paint_transform();
                self.escena.set_paint(*color);
                self.escena
                    .fill_blurred_rounded_rect(r, *radio as f32, *sigma as f32);
            }
        }
    }

    /// Falso si con ese pincel no hay nada que pintar.
    fn pincel(&mut self, tr: Affine, pincel: &Brush, tr_pincel: Option<Affine>) -> bool {
        let pintura: PaintType = match pincel {
            Brush::Solid(c) => (*c).into(),
            Brush::Gradient(g) => g.clone().into(),
            Brush::Image(img) => match self.imagen(img) {
                Some(p) => p,
                None => return false,
            },
        };
        self.escena.set_transform(tr);
        self.escena
            .set_paint_transform(tr_pincel.unwrap_or(Affine::IDENTITY));
        self.escena.set_paint(pintura);
        true
    }

    fn imagen(&mut self, img: &ImageBrush) -> Option<PaintType> {
        let fuente = self.imagenes.fuente(&self.device, &self.cola, &img.image)?;
        // Lo único que sabe hacer sin `full_image_support`; con otra cosa entra en pánico.
        let mut sampler = img.sampler;
        (sampler.x_extend, sampler.y_extend) = (Extend::Pad, Extend::Pad);
        if sampler.quality == ImageQuality::High {
            sampler.quality = ImageQuality::Medium;
        }
        let imagen = vello_gpu::Image {
            image: fuente,
            sampler,
        };
        Some(imagen.into())
    }

    fn glifos(&mut self, t: &Tirada) {
        let datos = FontRef::from_index(t.fuente.data.data(), t.fuente.index).ok();
        let de_bits = datos.as_ref().filter(|f| !f.bitmap_strikes().is_empty());
        let mut letras = Vec::with_capacity(t.glifos.len());
        for g in &t.glifos {
            match de_bits.and_then(|f| self.emojis.de(f, t, g)) {
                Some((img, tr)) => self.dibujar_imagen(&ImageBrush::new(img), tr),
                None => letras.push(*g),
            }
        }
        if letras.is_empty() || !self.pincel(t.tr, &t.pincel, None) {
            return;
        }
        self.escena.set_fill_rule(t.regla);
        // El error solo cuenta los glifos que no se pudieron dibujar; el resto ya está.
        let _ = self
            .escena
            .glyph_run(&mut self.recursos, &t.fuente)
            .font_size(t.tam)
            .normalized_coords(&t.coords)
            .hint(t.hint)
            .fill_glyphs(letras.into_iter());
    }

    fn dibujar_imagen(&mut self, img: &ImageBrush, tr: Affine) {
        let Some(p) = self.imagen(img) else { return };
        self.escena.set_transform(tr);
        self.escena.reset_paint_transform();
        self.escena.set_paint(p);
        let (w, h) = (f64::from(img.image.width), f64::from(img.image.height));
        self.escena.fill_rect(&Rect::new(0.0, 0.0, w, h));
    }
}

/// Las imágenes subidas a la placa, una textura por `Blob`, hasta que nadie más lo tiene.
#[derive(Default)]
struct Imagenes {
    /// `None` si no se pudo subir: se avisa una vez y no se dibuja.
    texturas: HashMap<u64, (WeakBlob<u8>, Option<ImageSource>)>,
    enlaces: vello_gpu::TextureBindings,
    #[cfg(test)]
    subidas: usize,
}

impl Imagenes {
    fn soltar_sin_dueno(&mut self) {
        let enlaces = &mut self.enlaces;
        self.texturas.retain(|clave, (dueno, _)| {
            let vive = dueno.upgrade().is_some();
            if !vive {
                enlaces.remove(TextureId(*clave));
            }
            vive
        });
    }

    fn fuente(
        &mut self,
        device: &wgpu::Device,
        cola: &wgpu::Queue,
        img: &ImageData,
    ) -> Option<ImageSource> {
        let clave = img.data.id();
        if let Some((_, fuente)) = self.texturas.get(&clave) {
            return fuente.clone();
        }
        let fuente = match subir(device, cola, img) {
            Ok((tex, opaca)) => {
                #[cfg(test)]
                {
                    self.subidas += 1;
                }
                let id = TextureId(clave);
                self.enlaces
                    .insert(id, tex.create_view(&Default::default()));
                let toda = TextureRegion::Full;
                Some(ImageSource::external_texture(id, toda, !opaca))
            }
            Err(e) => {
                eprintln!("morgan-motor: imagen de {}×{}: {e}", img.width, img.height);
                None
            }
        };
        let dueno = Blob::downgrade(&img.data);
        self.texturas.insert(clave, (dueno, fuente.clone()));
        fuente
    }
}

/// La textura de `img`, premultiplicada, y si es del todo opaca.
fn subir(
    device: &wgpu::Device,
    cola: &wgpu::Queue,
    img: &ImageData,
) -> Result<(wgpu::Texture, bool), String> {
    let format = match img.format {
        ImageFormat::Rgba8 => wgpu::TextureFormat::Rgba8Unorm,
        ImageFormat::Bgra8 => wgpu::TextureFormat::Bgra8Unorm,
        otro => return Err(format!("formato {otro:?}")),
    };
    let tope = device.limits().max_texture_dimension_2d;
    if !(1..=tope).contains(&img.width) || !(1..=tope).contains(&img.height) {
        return Err(format!("la placa admite de 1 a {tope} por lado"));
    }
    let largo = img.width as usize * img.height as usize * 4;
    let px = img.data.data().get(..largo).ok_or("faltan píxeles")?;
    let opaca = px.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    let mut premultiplicada = Vec::new();
    if !opaca && img.alpha_type == ImageAlphaType::Alpha {
        premultiplicada = px.to_vec();
        for [r, g, b, a] in premultiplicada.as_chunks_mut::<4>().0 {
            for c in [r, g, b] {
                *c = ((u16::from(*c) * u16::from(*a) + 127) / 255) as u8;
            }
        }
    }
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("imagen"),
        size: wgpu::Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    cola.write_texture(
        tex.as_image_copy(),
        if premultiplicada.is_empty() {
            px
        } else {
            &premultiplicada
        },
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(img.width * 4),
            rows_per_image: None,
        },
        tex.size(),
    );
    Ok((tex, opaca))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Glyph;
    use crate::forma;
    use crate::gpu::{Gpu, leer};
    use crate::peniko::{Fill, FontData, Gradient};

    const LADO: u32 = 64;

    fn pintar(gpu: &mut Gpu, s: &Scene) -> Vec<[u8; 4]> {
        let tex = gpu.textura(LADO, LADO, wgpu::TextureUsages::COPY_SRC);
        let vista = tex.create_view(&Default::default());
        assert!(gpu.dibujar(s, &vista, (LADO, LADO), Color::TRANSPARENT));
        let px = leer(&gpu.device, &gpu.cola, &tex, LADO, LADO).expect("leer");
        px.as_chunks::<4>().0.to_vec()
    }

    fn en(px: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
        px[(y * LADO + x) as usize]
    }

    fn cerca(a: [u8; 4], b: [u8; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1)
    }

    /// Una imagen de `LADO` × `LADO` de un solo píxel repetido.
    fn lisa(px: [u8; 4], format: ImageFormat, alpha_type: ImageAlphaType) -> ImageData {
        ImageData {
            data: Blob::from(px.repeat((LADO * LADO) as usize)),
            format,
            alpha_type,
            width: LADO,
            height: LADO,
        }
    }

    fn con_imagen(img: &ImageData) -> Scene {
        let mut s = Scene::new();
        s.draw_image(&ImageBrush::new(img.clone()), Affine::IDENTITY);
        s
    }

    #[test]
    fn un_icono_se_tine_segun_su_alfa_y_no_borra_lo_de_atras() {
        let mut gpu = Gpu::sin_display("prueba");
        // La mitad izquierda opaca, la derecha a medias; de un color que no tiene que verse.
        let mut datos = Vec::new();
        for i in 0..LADO * LADO {
            let a = if i % LADO < LADO / 2 { 255 } else { 128 };
            datos.extend([0, 255, 0, a]);
        }
        let icono = ImageData {
            data: Blob::from(datos),
            ..lisa([0; 4], ImageFormat::Rgba8, ImageAlphaType::Alpha)
        };
        let todo = Rect::new(0.0, 0.0, 64.0, 64.0);
        let mut s = Scene::new();
        s.fill(Fill::NonZero, Affine::IDENTITY, Color::WHITE, None, &todo);
        let donde = Rect::new(8.0, 8.0, 56.0, 56.0);
        forma::mascara(
            &mut s,
            Affine::IDENTITY,
            &icono,
            donde,
            [1.0, 0.0, 0.0, 1.0],
        );
        let px = pintar(&mut gpu, &s);
        assert_eq!(en(&px, 2, 2), [255; 4]);
        assert!(cerca(en(&px, 16, 32), [255, 0, 0, 255]));
        assert!(cerca(en(&px, 48, 32), [255, 127, 127, 255]));
    }

    #[test]
    fn una_imagen_bgra_o_sin_premultiplicar_sale_con_sus_colores() {
        let mut gpu = Gpu::sin_display("prueba");
        use {ImageAlphaType::*, ImageFormat::*};
        for (crudo, formato, alfa, esperado) in [
            ([200, 100, 50, 255], Rgba8, Alpha, [200, 100, 50, 255]),
            ([50, 100, 200, 255], Bgra8, Alpha, [200, 100, 50, 255]),
            ([200, 100, 50, 128], Rgba8, Alpha, [100, 50, 25, 128]),
            ([50, 100, 200, 128], Bgra8, Alpha, [100, 50, 25, 128]),
            (
                [25, 50, 100, 128],
                Bgra8,
                AlphaPremultiplied,
                [100, 50, 25, 128],
            ),
        ] {
            let px = pintar(&mut gpu, &con_imagen(&lisa(crudo, formato, alfa)));
            let sale = en(&px, 32, 32);
            assert!(cerca(sale, esperado), "{formato:?} {alfa:?}: {sale:?}");
        }
    }

    #[test]
    fn la_transparencia_de_una_imagen_se_respeta() {
        let mut gpu = Gpu::sin_display("prueba");
        let img = lisa(
            [200, 100, 50, 255],
            ImageFormat::Rgba8,
            ImageAlphaType::Alpha,
        );
        let mut s = Scene::new();
        s.draw_image(&ImageBrush::new(img).with_alpha(0.5), Affine::IDENTITY);
        let sale = en(&pintar(&mut gpu, &s), 32, 32);
        assert!(cerca(sale, [100, 50, 25, 128]), "{sale:?}");
    }

    /// A vello 0.11 un cuadro así le costaba las imágenes que tenía guardadas.
    #[test]
    fn un_cuadro_vacio_no_pierde_las_imagenes() {
        let mut gpu = Gpu::sin_display("prueba");
        let img = lisa([9, 8, 7, 255], ImageFormat::Rgba8, ImageAlphaType::Alpha);
        let s = con_imagen(&img);
        let antes = pintar(&mut gpu, &s);
        assert_eq!(en(&antes, 32, 32), [9, 8, 7, 255]);
        let vacio = pintar(&mut gpu, &Scene::new());
        assert!(vacio.iter().all(|p| *p == [0; 4]));
        assert_eq!(pintar(&mut gpu, &s), antes);
    }

    #[test]
    fn una_imagen_se_sube_una_vez_y_se_suelta_con_su_dueno() {
        let mut gpu = Gpu::sin_display("prueba");
        let img = lisa([9, 8, 7, 255], ImageFormat::Rgba8, ImageAlphaType::Alpha);
        let otra = lisa([1, 2, 3, 255], ImageFormat::Rgba8, ImageAlphaType::Alpha);
        let (s, s2) = (con_imagen(&img), con_imagen(&otra));
        for _ in 0..2 {
            pintar(&mut gpu, &s);
            pintar(&mut gpu, &s2);
        }
        let i = &gpu.dibujante.imagenes;
        assert_eq!((i.subidas, i.texturas.len()), (2, 2));
        let clave = TextureId(img.data.id());
        assert!(i.enlaces.contains(clave));
        drop((img, s));
        pintar(&mut gpu, &s2);
        let i = &gpu.dibujante.imagenes;
        assert_eq!((i.subidas, i.texturas.len()), (2, 1));
        assert!(!i.enlaces.contains(clave));
    }

    /// El selector de emoji recorre miles: lo que quedó de otros cuadros se suelta.
    #[test]
    fn los_emoji_guardados_tienen_tope() {
        use crate::parley::{FontContext, LayoutContext, PositionedLayoutItem};
        let mut gpu = Gpu::sin_display("prueba");
        let (mut fuentes, mut ctx) = (FontContext::new(), LayoutContext::<()>::new());
        let mut cuadro = |desde: u32| {
            let texto: String = (desde..desde + 40).filter_map(char::from_u32).collect();
            let mut l = ctx
                .ranged_builder(&mut fuentes, &texto, 1.0, true)
                .build(&texto);
            l.break_all_lines(Some(60.0));
            let mut s = Scene::new();
            for linea in l.lines() {
                for item in linea.items() {
                    let PositionedLayoutItem::GlyphRun(g) = item else {
                        continue;
                    };
                    s.draw_glyphs(g.run().font()).font_size(16.0).draw(
                        Fill::NonZero,
                        g.positioned_glyphs().map(|g| glifo::Glyph {
                            id: g.id,
                            x: g.x,
                            y: g.y,
                        }),
                    );
                }
            }
            pintar(&mut gpu, &s);
            gpu.dibujante.imagenes.texturas.len()
        };
        for i in 0..12 {
            let hay = cuadro(0x1F400 + 40 * i);
            // Uno de más: las texturas se sueltan en el dibujo siguiente al de su imagen.
            assert!(hay <= 128 + 2 * 40, "{hay} texturas en el cuadro {i}");
        }
    }

    /// Una imagen imposible no se lleva el resto del cuadro.
    #[test]
    fn una_imagen_que_no_se_puede_subir_se_saltea() {
        let mut gpu = Gpu::sin_display("prueba");
        let mut mala = lisa([9, 8, 7, 255], ImageFormat::Rgba8, ImageAlphaType::Alpha);
        mala.height = 100_000;
        let mut s = con_imagen(&mala);
        let r = Rect::new(0.0, 0.0, 64.0, 64.0);
        s.fill(Fill::NonZero, Affine::IDENTITY, Color::WHITE, None, &r);
        assert_eq!(en(&pintar(&mut gpu, &s), 32, 32), [255; 4]);
    }

    /// Todos los glifos de color de una fuente COLRv1, uno por cuadro: ninguno puede ser un
    /// pánico. La fuente no viaja en el repo:
    /// `MORGAN_FUENTE_COLRV1=Noto-COLRv1.ttf cargo test -p morgan-motor colrv1 -- --ignored`
    #[test]
    #[ignore = "necesita una fuente COLRv1"]
    fn los_emoji_colrv1_se_dibujan_en_color() {
        use skrifa::color::ColorGlyphFormat;
        let ruta = std::env::var("MORGAN_FUENTE_COLRV1").expect("MORGAN_FUENTE_COLRV1");
        let datos = std::fs::read(ruta).expect("leer la fuente");
        let fuente = FontData::new(Blob::from(datos), 0);
        let f = FontRef::from_index(fuente.data.data(), 0).expect("fuente");
        let colores = f.color_glyphs();
        let mapa = f.charmap();
        let mut gpu = Gpu::sin_display("prueba");
        let (mut total, mut en_color) = (0, 0);
        for (_, id) in mapa.mappings() {
            if colores
                .get_with_format(id, ColorGlyphFormat::ColrV1)
                .is_none()
            {
                continue;
            }
            total += 1;
            let mut s = Scene::new();
            let glifo = Glyph {
                id: id.to_u32(),
                x: 4.0,
                y: 52.0,
            };
            s.draw_glyphs(&fuente)
                .font_size(48.0)
                .brush(Color::BLACK)
                .draw(Fill::NonZero, std::iter::once(glifo));
            let px = pintar(&mut gpu, &s);
            let color = |p: &[u8; 4]| p[3] > 0 && (p[0] != p[1] || p[1] != p[2]);
            en_color += usize::from(px.iter().any(color));
        }
        println!("{en_color} de {total} con color");
        // Los que faltan son grises de verdad (flechas, signos, teclas).
        assert!(total > 1000 && en_color * 10 > total * 8);
    }

    /// Lo usan algunos emoji COLRv1; sin la feature `gradient_sweep` es un pánico.
    #[test]
    fn un_degradado_conico_se_dibuja() {
        let mut gpu = Gpu::sin_display("prueba");
        let conico = Gradient::new_sweep((32.0, 32.0), 0.0, std::f32::consts::TAU)
            .with_stops([Color::from_rgb8(255, 0, 0), Color::from_rgb8(0, 0, 255)]);
        let mut s = Scene::new();
        let todo = Rect::new(0.0, 0.0, 64.0, 64.0);
        s.fill(Fill::NonZero, Affine::IDENTITY, &conico, None, &todo);
        let px = pintar(&mut gpu, &s);
        // El ángulo cero apunta a la derecha y gira hacia abajo.
        let (antes, despues) = (en(&px, 60, 36), en(&px, 60, 28));
        assert!(antes[0] > 200 && despues[2] > 200);
    }
}
