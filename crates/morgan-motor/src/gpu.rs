//! La GPU y lo que cada superficie de Wayland necesita para presentar con ella.
//!
//! El [`Dibujante`] pinta en una textura propia (el lienzo) y de ahí se copia a la superficie,
//! con la mezcla que pida el motor para que quede premultiplicado (la superficie es
//! `PreMultiplied`, para que lo transparente deje ver lo de atrás).

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

use crate::Scene;
use crate::dibujante::{Dibujante, MEZCLA, USO};
use crate::wgpu::rwh::{
    DisplayHandle, HandleError, HasDisplayHandle, RawDisplayHandle, RawWindowHandle,
    WaylandDisplayHandle, WaylandWindowHandle,
};
use crate::wgpu::{self, util::TextureBlitter};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Proxy};

/// Quién puede estar mandando trabajo a la placa. `configure` espera a que quede ociosa y
/// falla si en el medio otro hilo le manda algo (lo que venga después entra en pánico): los
/// envíos lo toman como lectores, que no se frenan entre sí, y `configure` en exclusiva.
#[derive(Default)]
struct Envios(RwLock<()>);

impl Envios {
    fn enviar(&self) -> RwLockReadGuard<'_, ()> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn configurar(
        &self,
        superficie: &wgpu::Surface,
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
    ) {
        let _solo = self.0.write().unwrap_or_else(PoisonError::into_inner);
        superficie.configure(device, config);
    }
}

/// Lo que tardó un dibujo, en CPU: con `MORGAN_CUADROS`, morgan lo anota (`lamina.rs`).
#[derive(Clone, Copy, Default)]
pub struct Tiempos {
    /// Esperando a que otro hilo suelte la GPU.
    pub espera: Duration,
    /// Traduciendo la escena.
    pub preparacion: Duration,
    /// Armando los comandos y mandándolos.
    pub render: Duration,
}

pub struct Gpu {
    /// Quién avisa en los mensajes de error (`morgan`, `morgan-lock`).
    pub quien: &'static str,
    pub instancia: wgpu::Instance,
    pub adaptador: wgpu::Adapter,
    pub device: wgpu::Device,
    pub cola: wgpu::Queue,
    pub dibujante: Dibujante,
    /// Del último dibujo.
    pub tiempos: Tiempos,
    envios: Arc<Envios>,
    /// Por formato de superficie (casi siempre uno solo).
    copiar: Vec<(wgpu::TextureFormat, Arc<TextureBlitter>)>,
}

/// El display de libwayland, para wgpu (el backend GL lo necesita al crear la instancia).
#[derive(Debug)]
struct Display(std::ptr::NonNull<std::ffi::c_void>);

// SAFETY: es el puntero del `wl_display` de libwayland, que es seguro entre hilos y vive
// mientras viva la `Connection` que lo creó (quien abre la GPU la conserva hasta el final).
unsafe impl Send for Display {}
unsafe impl Sync for Display {}

impl Display {
    fn raw(&self) -> RawDisplayHandle {
        RawDisplayHandle::Wayland(WaylandDisplayHandle::new(self.0))
    }
}

impl HasDisplayHandle for Display {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: ver arriba; la conexión dura más que la instancia.
        Ok(unsafe { DisplayHandle::borrow_raw(self.raw()) })
    }
}

fn display(conn: &Connection) -> Display {
    let p = conn.backend().display_ptr().cast();
    Display(std::ptr::NonNull::new(p).expect("display de libwayland"))
}

impl Gpu {
    /// Para dibujar en las superficies de `conn`.
    pub fn con_display(quien: &'static str, conn: &Connection) -> Gpu {
        Gpu::abrir(
            quien,
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(display(conn))),
        )
    }

    /// Sin compositor: para las pruebas que dibujan a una textura.
    pub fn sin_display(quien: &'static str) -> Gpu {
        Gpu::abrir(
            quien,
            wgpu::InstanceDescriptor::new_without_display_handle(),
        )
    }

    fn abrir(quien: &'static str, desc: wgpu::InstanceDescriptor) -> Gpu {
        Gpu::intentar(quien, desc).expect("no hay GPU para dibujar")
    }

    /// Falla solo si no hay adaptador para `desc`.
    fn intentar(quien: &'static str, desc: wgpu::InstanceDescriptor) -> Option<Gpu> {
        let instancia = wgpu::Instance::new(desc);
        let adaptador = futures_lite::future::block_on(
            instancia.request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .ok()?;
        let (device, cola) =
            futures_lite::future::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            }))
            .expect("no se pudo abrir la GPU");
        device.on_uncaptured_error(std::sync::Arc::new(move |e| eprintln!("{quien}: gpu: {e}")));
        let dibujante = Dibujante::nuevo(&device, &cola);
        Some(Gpu {
            quien,
            instancia,
            adaptador,
            device,
            cola,
            dibujante,
            tiempos: Tiempos::default(),
            envios: Arc::default(),
            copiar: Vec::new(),
        })
    }

    fn textura_de(
        device: &wgpu::Device,
        w: u32,
        h: u32,
        uso: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lienzo"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: USO | uso,
            view_formats: &[],
        })
    }

    /// Una textura donde el motor puede dibujar y desde donde se puede copiar o leer.
    pub fn textura(&self, w: u32, h: u32, uso: wgpu::TextureUsages) -> wgpu::Texture {
        Gpu::textura_de(&self.device, w, h, uso)
    }

    /// Lo que pasa el lienzo a una superficie de `formato`.
    fn copiadora(&mut self, formato: wgpu::TextureFormat) -> Arc<TextureBlitter> {
        if let Some((_, b)) = self.copiar.iter().find(|(f, _)| *f == formato) {
            return b.clone();
        }
        let b = Arc::new(
            wgpu::util::TextureBlitterBuilder::new(&self.device, formato)
                .blend_state(MEZCLA)
                .build(),
        );
        self.copiar.push((formato, b.clone()));
        b
    }

    /// Los píxeles (RGBA) de `escena` como se ve en pantalla sobre cada uno de `fondos`, lisos y
    /// opacos: dibujada en un lienzo transparente y copiada con la mezcla de las superficies.
    /// Para las pruebas.
    pub fn sobre(
        &mut self,
        escena: &Scene,
        (w, h): (u32, u32),
        fondos: &[crate::peniko::Color],
    ) -> Option<Vec<Vec<u8>>> {
        let lienzo = self.textura(w, h, wgpu::TextureUsages::TEXTURE_BINDING);
        let vista = lienzo.create_view(&Default::default());
        if !self.dibujar(escena, &vista, (w, h), crate::peniko::Color::TRANSPARENT) {
            return None;
        }
        let copiar = self.copiadora(wgpu::TextureFormat::Rgba8Unorm);
        fondos
            .iter()
            .map(|f| {
                let uso = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
                let tex = self.textura(w, h, uso);
                let destino = tex.create_view(&Default::default());
                let [r, g, b, a] = f.components.map(f64::from);
                let mut enc = self.device.create_command_encoder(&Default::default());
                limpiar(&mut enc, &destino, wgpu::Color { r, g, b, a });
                copiar.copy(&self.device, &mut enc, &vista, &destino);
                {
                    let _envio = self.envios.enviar();
                    self.cola.submit([enc.finish()]);
                }
                leer(&self.device, &self.cola, &tex, w, h)
            })
            .collect()
    }

    /// `escena` en `vista`, sobre `fondo`.
    pub fn dibujar(
        &mut self,
        escena: &Scene,
        vista: &wgpu::TextureView,
        tam: (u32, u32),
        fondo: crate::peniko::Color,
    ) -> bool {
        let desde = Instant::now();
        let _envio = self.envios.enviar();
        let espera = desde.elapsed();
        match self.dibujante.dibujar(escena, vista, tam, fondo) {
            Ok(preparacion) => {
                self.tiempos = Tiempos {
                    espera,
                    preparacion,
                    render: desde.elapsed() - espera - preparacion,
                };
                true
            }
            Err(e) => {
                eprintln!("{}: dibujar: {e}", self.quien);
                false
            }
        }
    }
}

/// Una sola GPU y un solo [`Dibujante`] para todos los hilos de un proceso. La instancia se
/// abre sin display (cada superficie pasa el de su conexión; wgpu rechaza una superficie cuyo
/// display no sea el de la instancia) y solo con Vulkan: con GL una superficie de otra conexión
/// no es segura, y ahí cada hilo abre la suya.
///
/// El candado se toma para armar una superficie y para dibujar. Nada que pueda
/// esperar al compositor (pedir la textura, presentar, configurar) va con él tomado.
#[derive(Clone)]
pub struct GpuCompartida(Arc<Mutex<Gpu>>);

impl GpuCompartida {
    pub fn abrir(quien: &'static str, conn: &Connection) -> GpuCompartida {
        static COMPARTIDA: OnceLock<Option<GpuCompartida>> = OnceLock::new();
        COMPARTIDA
            .get_or_init(|| {
                let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
                desc.backends &= wgpu::Backends::VULKAN;
                Gpu::intentar(quien, desc).map(GpuCompartida::de)
            })
            .clone()
            .unwrap_or_else(|| GpuCompartida::de(Gpu::con_display(quien, conn)))
    }

    fn de(gpu: Gpu) -> GpuCompartida {
        GpuCompartida(Arc::new(Mutex::new(gpu)))
    }

    /// Un pánico con el candado tomado ya saca al proceso (`hilos.rs` de morgan): los demás
    /// no suman el suyo por el candado envenenado.
    pub fn tomar(&self) -> MutexGuard<'_, Gpu> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Lo de wgpu de una `wl_surface`: se suelta antes de que se destruya la superficie.
pub struct Lienzo {
    superficie: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    escala: i32,
    /// Del último dibujo, con lo que esperó a la GPU compartida.
    pub tiempos: Tiempos,
    textura: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// De la GPU con la que se armó: presentar no la necesita.
    device: wgpu::Device,
    cola: wgpu::Queue,
    copiar: Arc<TextureBlitter>,
    envios: Arc<Envios>,
}

impl Lienzo {
    /// # Safety
    ///
    /// `wl` tiene que vivir más que el `Lienzo`.
    pub unsafe fn nuevo(gpu: &mut Gpu, conn: &Connection, wl: &WlSurface) -> Option<Lienzo> {
        let quien = gpu.quien;
        let ptr = std::ptr::NonNull::new(wl.id().as_ptr())?.cast();
        let objetivo = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(display(conn).raw()),
            raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(ptr)),
        };
        // SAFETY: lo garantiza quien llama.
        let superficie = match unsafe { gpu.instancia.create_surface_unsafe(objetivo) } {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{quien}: superficie: {e}");
                return None;
            }
        };
        let cap = superficie.get_capabilities(&gpu.adaptador);
        let Some(formato) = cap.formats.iter().copied().find(|f| {
            matches!(
                f,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
            )
        }) else {
            eprintln!("{quien}: la superficie no tiene un formato sin sRGB");
            return None;
        };
        let alfa = if cap
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            cap.alpha_modes[0]
        };
        let modo = if cap.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };
        let copiar = gpu.copiadora(formato);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: formato,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: 0,
            height: 0,
            present_mode: modo,
            desired_maximum_frame_latency: 2,
            alpha_mode: alfa,
            view_formats: Vec::new(),
        };
        Some(Lienzo {
            superficie,
            config,
            escala: 1,
            tiempos: Tiempos::default(),
            textura: None,
            device: gpu.device.clone(),
            cola: gpu.cola.clone(),
            copiar,
            envios: gpu.envios.clone(),
        })
    }

    /// Dibuja `escena` (en píxeles del buffer) y la presenta en `wl`, de `ancho` × `alto`
    /// lógicos a `escala`. `antes` corre justo antes del commit que hace `present`: ahí va el
    /// pedido del próximo frame callback. Falso si no se presentó.
    pub fn presentar(
        &mut self,
        gpu: &mut Gpu,
        wl: &WlSurface,
        escena: &Scene,
        (ancho, alto): (u32, u32),
        escala: i32,
        antes: impl FnOnce(),
    ) -> bool {
        let Some(tam) = self.preparar(wl, (ancho, alto), escala) else {
            return false;
        };
        self.dibujar(gpu, escena, tam) && self.mostrar(antes)
    }

    /// Como [`Lienzo::presentar`], con la GPU compartida tomada solo mientras dibuja.
    pub fn presentar_compartida(
        &mut self,
        gpu: &GpuCompartida,
        wl: &WlSurface,
        escena: &Scene,
        tam: (u32, u32),
        escala: i32,
        antes: impl FnOnce(),
    ) -> bool {
        let Some(tam) = self.preparar(wl, tam, escala) else {
            return false;
        };
        let desde = Instant::now();
        let mut gpu = gpu.tomar();
        let espera = desde.elapsed();
        let dibujado = self.dibujar(&mut gpu, escena, tam);
        drop(gpu);
        self.tiempos.espera += espera;
        dibujado && self.mostrar(antes)
    }

    /// Deja la superficie y la textura en el tamaño del buffer, que devuelve.
    fn preparar(
        &mut self,
        wl: &WlSurface,
        (ancho, alto): (u32, u32),
        escala: i32,
    ) -> Option<(u32, u32)> {
        let (bw, bh) = (ancho * escala as u32, alto * escala as u32);
        if bw == 0 || bh == 0 {
            return None;
        }
        if self.config.width != bw || self.config.height != bh || self.escala != escala {
            // La escala va junto con el primer buffer del tamaño nuevo, en el mismo commit.
            wl.set_buffer_scale(escala);
            self.escala = escala;
            self.config.width = bw;
            self.config.height = bh;
            self.envios
                .configurar(&self.superficie, &self.device, &self.config);
            self.textura = None;
        }
        Some((bw, bh))
    }

    fn dibujar(&mut self, gpu: &mut Gpu, escena: &Scene, (bw, bh): (u32, u32)) -> bool {
        let device = &self.device;
        let (_, vista) = self.textura.get_or_insert_with(|| {
            let tex = Gpu::textura_de(device, bw, bh, wgpu::TextureUsages::TEXTURE_BINDING);
            let v = tex.create_view(&Default::default());
            (tex, v)
        });
        let dibujado = gpu.dibujar(escena, vista, (bw, bh), crate::peniko::Color::TRANSPARENT);
        self.tiempos = gpu.tiempos;
        dibujado
    }

    fn mostrar(&mut self, antes: impl FnOnce()) -> bool {
        let Some((_, vista)) = &self.textura else {
            return false;
        };
        let marco = match self.superficie.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.envios
                    .configurar(&self.superficie, &self.device, &self.config);
                return false;
            }
            _ => return false,
        };
        let destino = marco.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        limpiar(&mut enc, &destino, wgpu::Color::TRANSPARENT);
        self.copiar.copy(&self.device, &mut enc, vista, &destino);
        // `present` también manda trabajo.
        let _envio = self.envios.enviar();
        self.cola.submit([enc.finish()]);
        antes();
        self.cola.present(marco);
        true
    }
}

fn limpiar(enc: &mut wgpu::CommandEncoder, vista: &wgpu::TextureView, color: wgpu::Color) {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: vista,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(color),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}

/// Los píxeles de `tex` (RGBA8, `COPY_SRC`), sin el relleno de fila que pide la GPU.
pub fn leer(
    device: &wgpu::Device,
    cola: &wgpu::Queue,
    tex: &wgpu::Texture,
    w: u32,
    h: u32,
) -> Option<Vec<u8>> {
    let alinear = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let fila = (w * 4).div_ceil(alinear) * alinear;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("leer"),
        size: (fila * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(fila),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    cola.submit([enc.finish()]);
    buf.map_async(wgpu::MapMode::Read, .., |_| {});
    if let Err(e) = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(1)),
    }) {
        eprintln!("leer de la GPU: {e}");
        return None;
    }
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    {
        let datos = buf.get_mapped_range(..).ok()?;
        for y in 0..h as usize {
            let desde = y * fila as usize;
            px.extend_from_slice(&datos[desde..desde + w as usize * 4]);
        }
    }
    buf.unmap();
    Some(px)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kurbo::{Affine, Rect};
    use crate::peniko::{Color, Fill};

    /// Lo que deja `gpu` al dibujar un cuadrado de `color` en una textura de 64 px.
    fn pintado(gpu: &GpuCompartida, color: Color) -> Vec<u8> {
        let mut s = Scene::new();
        s.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            color,
            None,
            &Rect::new(8.0, 8.0, 40.0, 40.0),
        );
        let (tex, device, cola) = {
            let mut g = gpu.tomar();
            let tex = g.textura(64, 64, wgpu::TextureUsages::COPY_SRC);
            let vista = tex.create_view(&Default::default());
            assert!(g.dibujar(&s, &vista, (64, 64), Color::TRANSPARENT));
            (tex, g.device.clone(), g.cola.clone())
        };
        leer(&device, &cola, &tex, 64, 64).expect("leer")
    }

    /// El ancho de las sombras es el que siempre tuvo morgan: en vello 0.11 y en vello_gpu 0.5 el
    /// desenfoque de un borde recto es el de un sigma √2 veces más chico que el pedido (la mitad
    /// en el borde y 7,9 % a un sigma). vello_gpu 0.6 lo corrige: ahí hay que dividir por √2.
    /// Y está corrido medio píxel hacia abajo a la derecha: por eso se mira en el centro.
    #[test]
    fn la_sombra_conserva_su_ancho() {
        let mut gpu = Gpu::sin_display("prueba");
        let mut s = Scene::new();
        let r = Rect::new(-200.0, -200.0, 32.0, 264.0);
        s.draw_blurred_rounded_rect(Affine::IDENTITY, r, Color::WHITE, 0.0, 8.0);
        let tex = gpu.textura(64, 64, wgpu::TextureUsages::COPY_SRC);
        let vista = tex.create_view(&Default::default());
        assert!(gpu.dibujar(&s, &vista, (64, 64), Color::TRANSPARENT));
        let px = leer(&gpu.device, &gpu.cola, &tex, 64, 64).expect("leer");
        for (x, esperado) in [(24, 0.921), (32, 0.5), (40, 0.079)] {
            let hay = f32::from(px[(32 * 64 + x) * 4 + 3]) / 255.0;
            assert!((hay - esperado).abs() < 0.01, "en {x}: {hay}");
        }
    }

    #[test]
    fn dos_hilos_dibujan_a_la_vez_con_una_sola_gpu() {
        let gpu = GpuCompartida::de(Gpu::sin_display("prueba"));
        let colores = [Color::WHITE, Color::from_rgb8(200, 40, 10)];
        let solos = colores.map(|c| pintado(&GpuCompartida::de(Gpu::sin_display("prueba")), c));
        std::thread::scope(|s| {
            for (color, esperado) in colores.into_iter().zip(&solos) {
                let gpu = gpu.clone();
                s.spawn(move || {
                    for _ in 0..20 {
                        assert_eq!(&pintado(&gpu, color), esperado);
                    }
                });
            }
        });
        assert_ne!(solos[0], solos[1]);
    }

    /// El pánico saca al proceso (la guardia de morgan); hasta entonces nadie queda esperando.
    #[test]
    fn un_panico_con_el_candado_tomado_no_traba_a_los_demas() {
        let gpu = GpuCompartida::de(Gpu::sin_display("prueba"));
        let otra = gpu.clone();
        let caido = std::thread::spawn(move || {
            let _tomada = otra.tomar();
            panic!("a propósito"); // no-tr
        })
        .join();
        assert!(caido.is_err());
        pintado(&gpu, Color::WHITE);
    }
}
