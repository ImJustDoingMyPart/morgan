//! El hilo de render. Es dueño de wgpu, del `Dibujante` y de las superficies de wgpu; recibe del
//! principal las superficies y los `Cambio`s, y anima solo, a ritmo de pantalla: si el
//! principal se traba (PAM, logind, un sleep a propósito), la onda no se entera.
//!
//! Los frame callbacks van a una `EventQueue` propia de este hilo: cada salida pide el
//! siguiente cuadro al presentar y no dibuja otro hasta que el compositor lo suelta. El modo
//! de presentación es Mailbox (si está): no se espera dos veces.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

use morgan_motor::gpu::{Gpu, Lienzo};
use smithay_client_toolkit::reexports::calloop::channel::{self, Channel, Sender};
use smithay_client_toolkit::reexports::calloop::{EventLoop, LoopSignal};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use morgan_motor::Scene;
use wayland_client::protocol::{wl_callback, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, QueueHandle};

use crate::dibujo::{self, Fondo, Rotulos};
use crate::escena::{Cambio, Estado, ahora};
use crate::texto::Textos;

pub enum Orden {
    /// La clave a la vista (ojo abierto), o `None` para borrarla del render. Va aparte de
    /// `Cambio` porque es un secreto: no se clona ni se imprime.
    Revelar(Option<crate::clave::Secreto>),
    /// Una superficie nueva o con otro tamaño (lógico) o escala.
    Superficie {
        id: u32,
        wl: WlSurface,
        ancho: u32,
        alto: u32,
        escala: i32,
    },
    /// Se va una salida: se suelta su superficie de wgpu y se avisa, antes de que el
    /// principal destruya la de Wayland.
    Quitar {
        id: u32,
        listo: mpsc::Sender<()>,
    },
    Cambio(Cambio),
    /// Contesta en `Hilo::latido` que sigue andando.
    Latido(u64),
    /// Termina el hilo (después del fundido de salida).
    Fin,
}

pub struct Hilo {
    pub ordenes: Sender<Orden>,
    hilo: Option<JoinHandle<()>>,
    pedido: u64,
    contestado: Arc<AtomicU64>,
}

impl Hilo {
    pub fn mandar(&self, o: Orden) {
        // Solo falla si el hilo ya terminó (`terminar`): si se cae, aborta el proceso (`vigia`).
        let _ = self.ordenes.send(o);
    }

    pub fn revelar(&self, s: Option<crate::clave::Secreto>) {
        self.mandar(Orden::Revelar(s));
    }

    pub fn cambio(&self, c: Cambio) {
        self.mandar(Orden::Cambio(c));
    }

    /// Si contestó el pedido anterior; de paso manda el próximo.
    pub fn latido(&mut self) -> bool {
        let bien = self.contestado.load(Ordering::Relaxed) == self.pedido;
        self.pedido += 1;
        self.mandar(Orden::Latido(self.pedido));
        bien
    }

    /// Lo deja terminar: no puede quedar presentando sobre superficies destruidas.
    pub fn terminar(&mut self) {
        self.mandar(Orden::Fin);
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

/// `fondo` se está cargando en otro hilo: se espera recién con la GPU lista.
pub fn lanzar(conn: Connection, estado: Estado, fondo: JoinHandle<Option<Fondo>>) -> Hilo {
    let (tx, rx) = channel::channel();
    let contestado = Arc::new(AtomicU64::new(0));
    let latido = contestado.clone();
    let hilo = std::thread::Builder::new()
        .name(crate::vigia::RENDER.into())
        .spawn(move || correr(conn, estado, fondo, rx, latido))
        .expect("hilo de render");
    Hilo {
        ordenes: tx,
        hilo: Some(hilo),
        pedido: 0,
        contestado,
    }
}

struct Salida {
    id: u32,
    wl: WlSurface,
    lienzo: Lienzo,
    ancho: u32,
    alto: u32,
    escala: i32,
    /// Hay un frame callback pendiente: el compositor todavía no quiere otro cuadro.
    esperando: bool,
    /// Algo cambió aunque no haya animación (un tamaño, el reloj).
    sucio: bool,
    rotulos: Option<Rotulos>,
}

struct Pintor {
    conn: Connection,
    qh: QueueHandle<Pintor>,
    gpu: Gpu,
    estado: Estado,
    fondo: Option<Fondo>,
    textos: Textos,
    salidas: Vec<Salida>,
    escena: Scene,
    fin: LoopSignal,
    latido: Arc<AtomicU64>,
}

fn correr(
    conn: Connection,
    estado: Estado,
    fondo: JoinHandle<Option<Fondo>>,
    rx: Channel<Orden>,
    latido: Arc<AtomicU64>,
) {
    let gpu = Gpu::con_display("morgan-lock", &conn);
    let fondo = fondo.join().ok().flatten();
    let cola = conn.new_event_queue::<Pintor>();
    let qh = cola.handle();
    let mut bucle: EventLoop<Pintor> = EventLoop::try_new().expect("bucle de render");
    let fin = bucle.get_signal();
    WaylandSource::new(conn.clone(), cola)
        .insert(bucle.handle())
        .expect("cola de render");
    bucle
        .handle()
        .insert_source(rx, |ev, _, p: &mut Pintor| match ev {
            channel::Event::Msg(o) => p.orden(o),
            channel::Event::Closed => p.fin.stop(),
        })
        .expect("canal de render");
    let mut p = Pintor {
        conn,
        qh,
        gpu,
        estado,
        fondo,
        textos: Textos::new(),
        salidas: Vec::new(),
        escena: Scene::new(),
        fin,
        latido,
    };
    let _ = bucle.run(None, &mut p, |p| p.pintar());
    // Las superficies de wgpu se sueltan antes que nada de Wayland (el principal espera).
    p.salidas.clear();
}

impl Pintor {
    fn orden(&mut self, o: Orden) {
        match o {
            Orden::Superficie {
                id,
                wl,
                ancho,
                alto,
                escala,
            } => {
                if let Some(s) = self.salidas.iter_mut().find(|s| s.id == id) {
                    (s.ancho, s.alto, s.escala, s.sucio) = (ancho, alto, escala, true);
                    s.rotulos = None;
                } else if let Some(s) = self.nueva(id, wl, ancho, alto, escala) {
                    self.salidas.push(s);
                    self.estado.salida_nueva(id, ahora());
                }
            }
            Orden::Quitar { id, listo } => {
                self.salidas.retain(|s| s.id != id);
                self.estado.salida_quitada(id, ahora());
                let _ = listo.send(());
            }
            Orden::Cambio(c) => {
                // Cada cambio pide un cuadro: tipear, borrar o cambiar de sesión no animan
                // nada por sí solos (el modelo queda quieto), pero hay que dibujarlos.
                self.estado.aplicar(c);
                for s in &mut self.salidas {
                    s.sucio = true;
                }
            }
            Orden::Revelar(s) => {
                // El anterior se pisa al soltarse.
                self.estado.texto = s;
                for s in &mut self.salidas {
                    s.sucio = true;
                }
            }
            Orden::Latido(n) => self.latido.store(n, Ordering::Relaxed),
            Orden::Fin => self.fin.stop(),
        }
    }

    fn nueva(
        &mut self,
        id: u32,
        wl: WlSurface,
        ancho: u32,
        alto: u32,
        escala: i32,
    ) -> Option<Salida> {
        // SAFETY: la wl_surface vive hasta que esta Salida se suelta: el principal la destruye
        // recién después de `Quitar` (que espera la respuesta) o de que este hilo termina.
        let lienzo = unsafe { Lienzo::nuevo(&mut self.gpu, &self.conn, &wl) }?;
        Some(Salida {
            id,
            wl,
            lienzo,
            ancho,
            alto,
            escala,
            esperando: false,
            sucio: true,
            rotulos: None,
        })
    }

    /// Después de cada vuelta del bucle: dibuja las salidas que lo necesitan y pueden.
    fn pintar(&mut self) {
        let t = ahora();
        let anima = self.estado.animando(t);
        for i in 0..self.salidas.len() {
            let s = &self.salidas[i];
            if s.esperando || !(s.sucio || anima) || s.ancho == 0 || s.alto == 0 {
                continue;
            }
            if self.estado.t_entrada.is_none() {
                self.estado.t_entrada = Some(t);
            }
            self.cuadro(i, t);
        }
        let _ = self.conn.flush();
    }

    fn cuadro(&mut self, i: usize, t: i64) -> bool {
        let Pintor {
            gpu,
            salidas,
            estado,
            fondo,
            textos,
            escena,
            qh,
            ..
        } = self;
        let s = &mut salidas[i];
        let version = Rotulos::version_de(estado);
        if s.rotulos.as_ref().is_none_or(|r| r.version != version) {
            s.rotulos = Some(Rotulos::nuevo(version));
        }
        let Some(rot) = s.rotulos.as_mut() else {
            return false;
        };
        dibujo::pintar(
            escena,
            estado,
            rot,
            textos,
            fondo.as_ref(),
            (s.ancho, s.alto),
            s.escala as f64,
            estado.presencia(s.id, t),
            t,
        );

        // El pedido del próximo cuadro va antes del commit que hace `present`.
        let (wl, id) = (&s.wl, s.id);
        if !s
            .lienzo
            .presentar(gpu, wl, escena, (s.ancho, s.alto), s.escala, || {
                wl.frame(qh, id);
            })
        {
            return false;
        }
        s.esperando = true;
        s.sucio = false;
        true
    }
}

impl Dispatch<wl_callback::WlCallback, u32> for Pintor {
    fn event(
        p: &mut Self,
        _: &wl_callback::WlCallback,
        ev: wl_callback::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = ev
            && let Some(s) = p.salidas.iter_mut().find(|s| s.id == *id)
        {
            s.esperando = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escena::{Campo, MS};

    #[test]
    fn el_latido_falla_si_el_hilo_no_contesta() {
        let (ordenes, rx) = channel::channel();
        let contestado = Arc::new(AtomicU64::new(0));
        let mut h = Hilo { ordenes, hilo: None, pedido: 0, contestado: contestado.clone() };
        assert!(h.latido(), "el primero no tiene qué esperar");
        contestado.store(1, Ordering::Relaxed);
        assert!(h.latido());
        assert!(!h.latido(), "el segundo pedido no se contestó");
        drop(rx);
    }

    /// Una pantalla entera sin compositor, para mirarla: con un juego abierto no se puede
    /// levantar el anidado.
    ///
    ///   MORGAN_LOCK_CAPTURA=/ruta.png cargo test -p morgan-lock -- --ignored captura
    ///
    /// Con `MORGAN_LOCK_SOMBRA=glow` (o `black`), el borde de esa sombra; si no, el de la config.
    #[test]
    #[ignore = "necesita GPU; escribe en MORGAN_LOCK_CAPTURA"]
    fn captura_sin_compositor() {
        let ruta = std::env::var_os("MORGAN_LOCK_CAPTURA").expect("MORGAN_LOCK_CAPTURA");
        let mut gpu = Gpu::sin_display("morgan-lock");
        let rutas = crate::perfil::Rutas::del_home().expect("HOME");
        let mut e = Estado::new(crate::perfil::paleta(&rutas.tema));
        e.borde = match std::env::var("MORGAN_LOCK_SOMBRA") {
            Ok(id) => crate::escena::Borde::de(&id),
            Err(_) => crate::perfil::borde(&rutas.config),
        };
        e.aplicar(Cambio::Reloj {
            hora: "21".into(),
            minutos: "37".into(),
            fecha: "jueves 22 de octubre".into(),
        });
        let t = 10_000 * MS;
        // Con MORGAN_LOCK_ESCENA: `escribe`, `larga` y `larga1` (40 y 41 caracteres), `fallo`, `revela`, `revela_larga`, `verifica`, `acierto`, `datos` (la foto completa) o `greeter` (varias cuentas).
        match std::env::var("MORGAN_LOCK_ESCENA").as_deref() {
            Ok("escribe") => e.aplicar(Cambio::Agregar { campo: Campo::al_final(7), t: t - 3_000 * MS }),
            Ok("larga") | Ok("larga1") => {
                let n = if std::env::var("MORGAN_LOCK_ESCENA").as_deref() == Ok("larga") { 40 } else { 41 };
                e.aplicar(Cambio::Agregar { campo: crate::tarjetas::campo(0, n, n, false, false), t: t - 3_000 * MS })
            }
            Ok("revela") | Ok("revela_larga") => {
                let clave = if std::env::var("MORGAN_LOCK_ESCENA").as_deref() == Ok("revela") {
                    "Hola-mundo_2026!"
                } else {
                    "correcta-caballo-bateria-7-grapa_2026!*"
                };
                // Con `MORGAN_LOCK_CURSOR=N`, el cursor después del carácter N.
                let n = clave.chars().count();
                let pos = std::env::var("MORGAN_LOCK_CURSOR").ok().and_then(|v| v.parse().ok()).unwrap_or(n);
                let al_final = crate::tarjetas::campo(0, n, n, false, true).primero;
                let campo = crate::tarjetas::campo(al_final, pos, n, false, true);
                e.aplicar(Cambio::Agregar { campo, t: t - 3_000 * MS });
                e.aplicar(Cambio::Ojo { si: true, t: t - 3_000 * MS });
                e.texto = Some(crate::clave::Secreto::new(clave.into()));
            }
            Ok("verifica") => e.aplicar(Cambio::Verificando { t: t - 300 * MS }),
            Ok("acierto") => e.aplicar(Cambio::Acierto { t: t - 190 * MS }),
            Ok("fallo") => {
                e.aplicar(Cambio::Agregar { campo: Campo::al_final(9), t: t - 3_000 * MS });
                e.aplicar(Cambio::Mayus { si: true, t });
                e.aplicar(Cambio::Fallo { n: 1, t: t - 200 * MS });
            }
            Ok("datos") => {
                use morgan_ipc::foto::*;
                e.foto = Foto {
                    red: Some(Red { nombre: "Conexión cableada 1".into(), wifi: false }),
                    bateria: Some(Bateria { porcentaje: 82, cargando: true }),
                    teclado: Some("latam".into()),
                    clima: Some(Clima { glifo: "\u{f0590}".into(), descripcion: "Parcialmente nublado".into(), temperatura: "24°".into() }),
                    reproduccion: Some(Reproduccion { titulo: "Una canción larga de verdad".into(), artista: "Alguien".into(), reproduciendo: true, puede_anterior: true, puede_siguiente: false, caratula: std::env::var_os("MORGAN_LOCK_CARATULA").map(Into::into) }),
                    avisos: vec![Aviso { app: "Discord".into(), cuantas: 3 }, Aviso { app: "Correo".into(), cuantas: 1 }],
                    agenda: {
                        let ahora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                        vec![
                            Evento { inicio: ahora + 3_600, dia_entero: false, titulo: "Reunión de tesis con la directora".into() },
                            Evento { inicio: ahora + 86_400, dia_entero: false, titulo: "Dentista".into() },
                        ]
                    },
                    sin_suspender: vec!["firefox".into(), "Steam".into()],
                };
            }
            Ok("greeter" | "canje") => {
                // Como en el greeter real: el estado sale del bus del sistema de esta máquina.
                e.foto = crate::sistema::tomar();
                e.aplicar(Cambio::Elegir {
                    usuarios: vec!["roberto".into(), "ana".into(), "lucía".into()],
                    sesiones: vec!["Umbriel".into(), "Hyprland (uwsm-managed)".into()],
                    u: 0,
                    // Con `MORGAN_LOCK_SESION=1`, la del nombre largo.
                    s: std::env::var("MORGAN_LOCK_SESION").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
                });
                // `canje`: la fila de «ana» tocada hace `MORGAN_LOCK_CANJE_MS` ms (200 por defecto:
                // la cabecera nueva está subiendo).
                if std::env::var("MORGAN_LOCK_ESCENA").as_deref() == Ok("canje") {
                    let ms = std::env::var("MORGAN_LOCK_CANJE_MS")
                        .ok()
                        .and_then(|v| v.parse::<i64>().ok())
                        .unwrap_or(200);
                    e.aplicar(Cambio::Canje { fila: 0, t: t - ms * MS });
                }
            }
            _ => {}
        }
        e.t_entrada = Some(0);
        let fondo = crate::perfil::cargar_fondo(&rutas.fondo);
        let mut textos = Textos::new();
        let mut rot = Rotulos::nuevo(Rotulos::version_de(&e));
        let (w, h) = (2560, 1440);
        let mut escena = Scene::new();
        dibujo::pintar(
            &mut escena,
            &e,
            &mut rot,
            &mut textos,
            fondo.as_ref(),
            (w, h),
            1.0,
            1.0,
            t,
        );
        let tex = gpu.textura(w, h, morgan_motor::wgpu::TextureUsages::COPY_SRC);
        assert!(gpu.dibujar(
            &escena,
            &tex.create_view(&Default::default()),
            (w, h),
            morgan_motor::peniko::Color::BLACK,
        ));
        let px = morgan_motor::gpu::leer(&gpu.device, &gpu.cola, &tex, w, h).unwrap();
        let f = std::io::BufWriter::new(std::fs::File::create(ruta).unwrap());
        let mut enc = png::Encoder::new(f, w, h);
        enc.set_color(png::ColorType::Rgba);
        // Sin filtro: el comparador de capturas lee las filas tal cual.
        enc.set_filter(png::Filter::NoFilter);
        enc.write_header().unwrap().write_image_data(&px).unwrap();
    }
}
