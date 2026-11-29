//! El fundido antes de apagar o bloquear: una capa `Overlay` por salida que va de transparente a
//! negro. No toma entrada (región vacía, sin teclado), así que la primera tecla o el primer
//! movimiento llegan al compositor como siempre, y el idle lo cancela.
//!
//! Sin GPU: un píxel de `wl_shm` estirado a la salida (`wp_viewporter`). Hay 256, uno por nivel
//! de opacidad, en un solo bloque de 1 KiB, y cada cuadro pone el que toca (no se usa
//! `wp_alpha_modifier_v1`: el Umbriel del 2026-11 no lo tiene). Sin viewporter no hay fundido y
//! el idle actúa en el momento. Cada fundido abre su conexión y la cierra al soltarse:
//! entre uno y otro no queda nada, y las salidas son las de ese momento.

use std::cell::RefCell;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::rc::Rc;
use std::time::{Duration, Instant};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_output, wl_region, wl_registry, wl_shm, wl_shm_pool,
    wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{self, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

/// Qué tan oscuro está el velo `t` (0 a 1) del fundido: arranca despacio, para que el primer
/// segundo se note como aviso y no como apagón.
pub fn opacidad(t: f32) -> f32 {
    morgan_motor::curva::ease_in_out(t)
}

/// El nivel de opacidad, de 0 (transparente) a 255 (negro): el píxel que se pone.
fn nivel(a: f32) -> usize {
    (a.clamp(0.0, 1.0) * 255.0).round() as usize
}

struct Capa {
    superficie: wl_surface::WlSurface,
    capa: ZwlrLayerSurfaceV1,
    vista: WpViewport,
    lista: bool,
}

struct Estado {
    capas: Vec<Capa>,
    /// Uno por nivel de `nivel`.
    pixeles: Vec<wl_buffer::WlBuffer>,
    t0: Instant,
    dura: Duration,
}

impl Estado {
    fn t(&self) -> f32 {
        if self.dura.is_zero() {
            return 1.0;
        }
        (self.t0.elapsed().as_secs_f32() / self.dura.as_secs_f32()).min(1.0)
    }

    fn pintar(&mut self, i: usize, qh: &QueueHandle<Self>) {
        let t = self.t();
        let (Some(c), Some(px)) = (self.capas.get(i), self.pixeles.get(nivel(opacidad(t)))) else {
            return;
        };
        c.superficie.attach(Some(px), 0, 0);
        c.superficie.damage_buffer(0, 0, 1, 1);
        if t < 1.0 {
            c.superficie.frame(qh, i);
        }
        c.superficie.commit();
    }
}

pub struct Velo {
    conn: Connection,
    cola: RefCell<EventQueue<Estado>>,
    estado: RefCell<Estado>,
    fuente: RefCell<Option<glib::SourceId>>,
}

impl Velo {
    /// Cubre todas las salidas y funde a negro en `dura`. Un error si el compositor no tiene lo
    /// que hace falta: el idle actúa sin fundido.
    pub fn abrir(dura: Duration) -> Result<Rc<Self>, String> {
        let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
        let (globals, cola) = registry_queue_init::<Estado>(&conn).map_err(|e| e.to_string())?;
        let qh = cola.handle();
        fn falta(n: &'static str) -> impl Fn(wayland_client::globals::BindError) -> String {
            move |e| format!("{n}: {e}") // no-tr
        }
        let compositor: wl_compositor::WlCompositor = globals
            .bind(&qh, 4..=6, ())
            .map_err(falta("wl_compositor"))?;
        let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).map_err(falta("wl_shm"))?;
        let capas: ZwlrLayerShellV1 = globals
            .bind(&qh, 1..=4, ())
            .map_err(falta("zwlr_layer_shell_v1"))?;
        let vistas: WpViewporter = globals
            .bind(&qh, 1..=1, ())
            .map_err(falta("wp_viewporter"))?;
        let salidas: Vec<wl_output::WlOutput> = globals.contents().with_list(|l| {
            l.iter()
                .filter(|g| g.interface == "wl_output")
                .map(|g| globals.registry().bind(g.name, g.version.min(4), &qh, ()))
                .collect()
        });
        if salidas.is_empty() {
            return Err("sin salidas".into()); // no-tr
        }
        let pixeles = pixeles(&shm, &qh)?;
        let vacia = compositor.create_region(&qh, ());
        let capas = salidas
            .iter()
            .enumerate()
            .map(|(i, salida)| {
                let superficie = compositor.create_surface(&qh, ());
                superficie.set_input_region(Some(&vacia));
                let capa = capas.get_layer_surface(
                    &superficie,
                    Some(salida),
                    zwlr_layer_shell_v1::Layer::Overlay,
                    "morgan-fade".into(), // no-tr
                    &qh,
                    i,
                );
                capa.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
                capa.set_exclusive_zone(-1);
                capa.set_keyboard_interactivity(KeyboardInteractivity::None);
                let vista = vistas.get_viewport(&superficie, &qh, ());
                superficie.commit();
                Capa {
                    superficie,
                    capa,
                    vista,
                    lista: false,
                }
            })
            .collect();
        vacia.destroy();
        let velo = Rc::new(Velo {
            conn,
            cola: RefCell::new(cola),
            estado: RefCell::new(Estado {
                capas,
                pixeles,
                t0: Instant::now(),
                dura,
            }),
            fuente: RefCell::default(),
        });
        velo.conn.flush().map_err(|e| e.to_string())?;
        let fd = velo.conn.backend().poll_fd().as_fd().as_raw_fd();
        let debil = Rc::downgrade(&velo);
        let id = glib_unix::unix_fd_add_local(
            fd,
            glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR,
            move |_, cond| {
                let Some(v) = debil.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if cond.intersects(glib::IOCondition::HUP | glib::IOCondition::ERR) {
                    v.fuente.take();
                    return glib::ControlFlow::Break;
                }
                v.leer();
                glib::ControlFlow::Continue
            },
        );
        velo.fuente.replace(Some(id));
        Ok(velo)
    }

    fn leer(&self) {
        let mut cola = self.cola.borrow_mut();
        if let Some(g) = cola.prepare_read() {
            let _ = g.read();
        }
        if let Err(e) = cola.dispatch_pending(&mut self.estado.borrow_mut()) {
            eprintln!("morgan: idle: fundido: {e}");
        }
        let _ = self.conn.flush();
    }
}

impl Drop for Velo {
    fn drop(&mut self) {
        if let Some(id) = self.fuente.take() {
            id.remove();
        }
        let e = self.estado.get_mut();
        for c in e.capas.drain(..) {
            c.vista.destroy();
            c.capa.destroy();
            c.superficie.destroy();
        }
        for b in e.pixeles.drain(..) {
            b.destroy();
        }
        let _ = self.conn.flush();
    }
}

/// Los 256 píxeles negros, de transparente a opaco, en un `memfd` (ARGB8888 premultiplicado,
/// así que el negro con alfa `a` es `0, 0, 0, a` en el orden de bytes de la máquina).
fn pixeles(
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<Estado>,
) -> Result<Vec<wl_buffer::WlBuffer>, String> {
    // SAFETY: el nombre es una cadena C fija y el fd que vuelve queda a cargo de `OwnedFd`.
    let fd = unsafe { libc::memfd_create(c"morgan-fade".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: `fd` es nuestro y válido (recién creado).
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut archivo = std::fs::File::from(fd);
    let bytes: Vec<u8> = (0..=255u32).flat_map(|a| (a << 24).to_ne_bytes()).collect();
    std::io::Write::write_all(&mut archivo, &bytes).map_err(|e| e.to_string())?;
    let pool = shm.create_pool(archivo.as_fd(), 256 * 4, qh, ());
    let v = (0..256)
        .map(|i| pool.create_buffer(i * 4, 1, 1, 4, wl_shm::Format::Argb8888, qh, ()))
        .collect();
    pool.destroy();
    Ok(v)
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Estado {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Estado: ignore wl_compositor::WlCompositor);
delegate_noop!(Estado: ignore wl_shm::WlShm);
delegate_noop!(Estado: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Estado: ignore wl_buffer::WlBuffer);
delegate_noop!(Estado: ignore wl_output::WlOutput);
delegate_noop!(Estado: ignore wl_region::WlRegion);
delegate_noop!(Estado: ignore wl_surface::WlSurface);
delegate_noop!(Estado: ignore ZwlrLayerShellV1);
delegate_noop!(Estado: ignore WpViewporter);
delegate_noop!(Estado: ignore WpViewport);

impl Dispatch<ZwlrLayerSurfaceV1, usize> for Estado {
    fn event(
        estado: &mut Self,
        capa: &ZwlrLayerSurfaceV1,
        evento: zwlr_layer_surface_v1::Event,
        i: &usize,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = evento
        {
            capa.ack_configure(serial);
            let Some(c) = estado.capas.get_mut(*i) else {
                return;
            };
            let (w, h) = (
                i32::try_from(width).unwrap_or(1),
                i32::try_from(height).unwrap_or(1),
            );
            c.vista.set_destination(w.max(1), h.max(1));
            let primera = !c.lista;
            c.lista = true;
            if primera {
                estado.pintar(*i, qh);
            } else {
                c.superficie.commit();
            }
        }
    }
}

impl Dispatch<wl_callback::WlCallback, usize> for Estado {
    fn event(
        estado: &mut Self,
        _: &wl_callback::WlCallback,
        evento: wl_callback::Event,
        i: &usize,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = evento {
            estado.pintar(*i, qh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_transparente_a_negro() {
        assert_eq!(nivel(opacidad(0.0)), 0);
        assert_eq!(nivel(opacidad(1.0)), 255);
        assert!(opacidad(0.25) < 0.25, "arranca despacio");
        let mut antes = 0.0;
        for i in 1..=20 {
            let a = opacidad(i as f32 / 20.0);
            assert!(a >= antes, "nunca aclara");
            antes = a;
        }
    }
}
