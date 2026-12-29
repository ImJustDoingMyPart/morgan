//! Lo de wgpu y el ritmo de cuadros de una superficie dibujada con el motor propio: la comparten
//! los hilos de la barra y del centro.

use morgan_motor::gpu::{GpuCompartida, Lienzo};
use morgan_motor::Scene;
use smithay_client_toolkit::compositor::FrameCallbackData;
use wayland_client::protocol::{wl_callback, wl_surface};
use wayland_client::{Dispatch, QueueHandle};

/// Con `MORGAN_CUADROS`, cada cuadro presentado se anota ([`anotar`]).
static CUADROS: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var_os("MORGAN_CUADROS").is_some());

/// Microsegundos desde la época: el mismo reloj en todos los hilos y en los registros.
pub fn ahora_us() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros())
}

/// El hilo, el instante y lo que tardó en esperar la GPU, preparar y mandar el cuadro que `lienzo`
/// acaba de presentar, en microsegundos (`dev/traba` y las medidas los leen).
pub fn anotar(lienzo: &Lienzo) {
    if *CUADROS {
        let t = lienzo.tiempos;
        eprintln!(
            "morgan: cuadro {} {} {} {} {}",
            std::thread::current().name().unwrap_or("?"),
            ahora_us(),
            t.espera.as_micros(),
            t.preparacion.as_micros(),
            t.render.as_micros()
        );
    }
}

pub struct Lamina {
    /// Antes que la superficie: lo de wgpu se suelta antes de que se destruya.
    pub lienzo: Option<Lienzo>,
    pub tam: (u32, u32),
    pub escala: i32,
    /// Hay un frame callback pendiente: el compositor todavía no quiere otro cuadro.
    pub esperando: bool,
    pub sucio: bool,
}

impl Lamina {
    pub fn new(tam: (u32, u32)) -> Self {
        Lamina {
            lienzo: None,
            tam,
            escala: 1,
            esperando: false,
            sucio: false,
        }
    }

    /// Dibuja `escena` en `wl` si hay lienzo y el compositor quiere otro cuadro.
    pub fn presentar<D>(
        &mut self,
        gpu: &GpuCompartida,
        escena: &Scene,
        wl: &wl_surface::WlSurface,
        qh: &QueueHandle<D>,
    ) where
        D: Dispatch<wl_callback::WlCallback, FrameCallbackData> + 'static,
    {
        let Some(lienzo) = self.lienzo.as_mut() else {
            return;
        };
        // El pedido del próximo cuadro va antes del commit que hace `present`.
        if lienzo.presentar_compartida(gpu, wl, escena, self.tam, self.escala, || {
            wl.frame(qh, FrameCallbackData(wl.clone()));
        }) {
            self.esperando = true;
            self.sucio = false;
            anotar(lienzo);
        }
    }

    pub fn lista(&self) -> bool {
        self.lienzo.is_some() && !self.esperando
    }
}

#[cfg(test)]
mod pruebas {
    use std::path::Path;

    fn con_gpu_propia(carpeta: &Path, malos: &mut Vec<String>) {
        for entrada in std::fs::read_dir(carpeta).unwrap() {
            let p = entrada.unwrap().path();
            if p.is_dir() {
                con_gpu_propia(&p, malos);
            } else if std::fs::read_to_string(&p)
                .is_ok_and(|t| t.contains(concat!("Gpu::", "con_display")))
            {
                malos.push(p.display().to_string());
            }
        }
    }

    /// Cada GPU de más son cientos de MB de video: los hilos usan `GpuCompartida::abrir`.
    #[test]
    fn ningun_hilo_abre_su_propia_gpu() {
        let mut malos = Vec::new();
        con_gpu_propia(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut malos,
        );
        assert!(malos.is_empty(), "abren una GPU propia: {malos:?}");
    }
}
