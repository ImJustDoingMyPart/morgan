//! `theme.css` es un symlink al tema activo y cada cambio de tema o de wallpaper reescribe el
//! destino. Se vigilan los dos (inotify vía `GFileMonitor`, sin polling).
//!
//! Un tema nuevo no entra de golpe: las superficies pasan de los colores de antes a los nuevos
//! en `FUNDIDO`. Lo pesado que sigue al tema (la copia para el greeter, los íconos de la
//! bandeja, el color de las carpetas) espera a que el fundido termine (`al_asentar`).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gio::prelude::*;
use gio::{FileMonitorEvent, FileMonitorFlags};

use morgan_motor::forma::Borde;

use crate::config::Shell;

#[derive(Clone)]
pub struct Tema {
    inner: Rc<Inner>,
}

struct Inner {
    link: PathBuf,
    pendiente: Cell<bool>,
    estado: RefCell<Estado>,
    /// Las superficies reciben los colores cargados, la opacidad de las tarjetas y lo
    /// de afuera del anillo.
    cargado: RefCell<(String, f64, Borde)>,
    oyentes: RefCell<Vec<Oyente>>,
    asentados: RefCell<Vec<Oyente>>,
    fundido: RefCell<Option<Fundido>>,
}

/// Un paso de un tema a otro en curso.
struct Fundido {
    desde: String,
    hasta: String,
    opacidad_desde: f64,
    t0: Instant,
    _reloj: glib::SourceId,
}

/// Lo que tarda el paso de un tema a otro. Arranca a mitad de la transición del wallpaper (que
/// dura de 1 a 1,9 s), así que termina más o menos con ella.
const FUNDIDO: Duration = Duration::from_millis(800);
/// Un cuadro del monitor más rápido: cada superficie se marca sucia y se pinta en su próximo
/// cuadro. A 60 pasos por segundo, sobre un monitor de 300 Hz el fundido se veía a los saltos.
fn cuadro_del_monitor() -> Duration {
    Duration::from_secs_f64(1.0 / f64::from(crate::pixeles::frecuencia()))
}

type Oyente = Box<dyn Fn(&str, f64, Borde)>;

#[derive(Default)]
struct Estado {
    _link_monitor: Option<gio::FileMonitor>,
    destino: Option<PathBuf>,
    destino_monitor: Option<gio::FileMonitor>,
    /// Lo último cargado, para no recargar (ni repintar) si el contenido no cambió.
    colores: Option<String>,
}

impl Tema {
    /// `borde`: lo de afuera del anillo de los paneles, que sigue a la sombra de las ventanas.
    pub fn new(link: PathBuf, shell: &Shell, borde: Borde) -> Self {
        let inner = Rc::new(Inner {
            link,
            pendiente: Cell::new(false),
            estado: RefCell::default(),
            cargado: RefCell::new((String::new(), shell.opacidad, borde)),
            oyentes: RefCell::default(),
            asentados: RefCell::default(),
            fundido: RefCell::default(),
        });
        let link_monitor = monitor(&inner.link, Rc::downgrade(&inner));
        inner.estado.borrow_mut()._link_monitor = link_monitor;
        inner.refrescar();
        Tema { inner }
    }

    /// Los colores cargados (`@define-color`), la opacidad de las tarjetas y el borde.
    pub fn actual(&self) -> (String, f64, Borde) {
        let (colores, opacidad, borde) = self.inner.cargado.borrow().clone();
        let opacidad = opacidad_efectiva(&colores, opacidad);
        (colores, opacidad, borde)
    }

    /// `f` corre con cada cambio de colores, de opacidad o de borde, y con cada cuadro del
    /// fundido entre dos temas: tiene que ser barato (mandar la paleta a un hilo).
    pub fn al_cambiar(&self, f: impl Fn(&str, f64, Borde) + 'static) {
        self.inner.oyentes.borrow_mut().push(Box::new(f));
    }

    /// `f` corre con los colores finales: al cargar sin fundido o cuando el fundido termina.
    pub fn al_asentar(&self, f: impl Fn(&str, f64, Borde) + 'static) {
        self.inner.asentados.borrow_mut().push(Box::new(f));
    }

    pub fn set_shell(&self, shell: &Shell) {
        self.inner.cargado.borrow_mut().1 = shell.opacidad;
        self.rehacer();
    }

    pub fn set_borde(&self, borde: Borde) {
        self.inner.cargado.borrow_mut().2 = borde;
        self.rehacer();
    }

    fn rehacer(&self) {
        self.inner.estado.borrow_mut().colores = None;
        self.inner.refrescar();
    }
}

impl Inner {
    /// Junta los eventos de una misma escritura (un `ln -sfn` son dos) en una sola recarga.
    fn programar(self: &Rc<Self>) {
        if self.pendiente.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(inner) = weak.upgrade() {
                inner.pendiente.set(false);
                inner.refrescar();
            }
        });
    }

    fn refrescar(self: &Rc<Self>) {
        let destino = std::fs::canonicalize(&self.link).ok();
        let mut estado = self.estado.borrow_mut();
        if destino != estado.destino {
            estado.destino_monitor = destino
                .as_deref()
                .and_then(|d| monitor(d, Rc::downgrade(self)));
            estado.destino = destino;
        }
        match std::fs::read_to_string(&self.link) {
            Ok(colores) => {
                if estado.colores.as_ref() != Some(&colores) {
                    // Otro tema (no el primero al arrancar) se funde desde el de antes.
                    let antes = estado.colores.replace(colores.clone());
                    drop(estado);
                    match antes {
                        Some(antes) if antes != colores => self.fundir(&antes, &colores),
                        _ => self.cargar(&colores),
                    }
                }
            }
            // Sin archivo (o a mitad de un reemplazo) queda el último tema cargado. Al arrancar
            // sin ninguno, los colores del tema por defecto, embebidos (sin matugen no se
            // renderiza ninguno).
            Err(e) => {
                eprintln!("morgan: tema: {}: {e}", self.link.display());
                if estado.colores.is_none() {
                    let colores = morgan_temas::colores_por_defecto();
                    self.cargar(&colores);
                }
            }
        }
    }
}

impl Inner {
    /// Sin fundido: los colores van a todos de una vez.
    fn cargar(&self, colores: &str) {
        self.fundido.replace(None);
        let (opacidad, borde) = {
            let mut c = self.cargado.borrow_mut();
            c.0 = colores.to_owned();
            (opacidad_efectiva(colores, c.1), c.2)
        };
        for f in self.oyentes.borrow().iter() {
            f(colores, opacidad, borde);
        }
        for f in self.asentados.borrow().iter() {
            f(colores, opacidad, borde);
        }
    }

    /// De `antes` a `ahora` en `FUNDIDO`. Un tema que llega a mitad de un fundido arranca desde
    /// lo que se estaba viendo.
    fn fundir(self: &Rc<Self>, antes: &str, ahora: &str) {
        let t0 = Instant::now();
        let (desde, opacidad_desde) = match self.fundido.borrow().as_ref() {
            Some(f) => {
                let e = avance(f.t0, t0);
                (mezclar_css(&f.desde, &f.hasta, e), self.opacidad_en(f, e))
            }
            None => (
                antes.to_owned(),
                opacidad_efectiva(antes, self.cargado.borrow().1),
            ),
        };
        self.cargado.borrow_mut().0 = ahora.to_owned();
        let weak = Rc::downgrade(self);
        let reloj = glib::timeout_add_local(cuadro_del_monitor(), move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            inner.cuadro()
        });
        let viejo = self.fundido.replace(Some(Fundido {
            desde,
            hasta: ahora.to_owned(),
            opacidad_desde,
            t0,
            _reloj: reloj,
        }));
        if let Some(v) = viejo {
            v._reloj.remove();
        }
        let _ = self.cuadro();
    }

    fn opacidad_en(&self, f: &Fundido, e: f64) -> f64 {
        let hasta = opacidad_efectiva(&f.hasta, self.cargado.borrow().1);
        f.opacidad_desde + (hasta - f.opacidad_desde) * e
    }

    fn cuadro(&self) -> glib::ControlFlow {
        let (css, opacidad, fin) = {
            let f = self.fundido.borrow();
            let Some(f) = f.as_ref() else {
                return glib::ControlFlow::Break;
            };
            let e = avance(f.t0, Instant::now());
            (
                mezclar_css(&f.desde, &f.hasta, e),
                self.opacidad_en(f, e),
                e >= 1.0,
            )
        };
        let borde = self.cargado.borrow().2;
        for f in self.oyentes.borrow().iter() {
            f(&css, opacidad, borde);
        }
        if !fin {
            return glib::ControlFlow::Continue;
        }
        // El reloj se corta al devolver `Break`.
        self.fundido.take();
        for f in self.asentados.borrow().iter() {
            f(&css, opacidad, borde);
        }
        // El color de las carpetas del tema de íconos sigue al tema nuevo.
        glib::idle_add_local_once(crate::apariencia::iconos::resincronizar);
        glib::ControlFlow::Break
    }
}

/// Cuánto del fundido pasó, de 0 a 1, con la curva `ease-in-out`. Al terminar el tiempo, 1 justo
/// (la curva se calcula por bisección y puede quedar en 0,99999).
fn avance(t0: Instant, ahora: Instant) -> f64 {
    let t = ahora.saturating_duration_since(t0).as_secs_f64() / FUNDIDO.as_secs_f64();
    if t >= 1.0 {
        return 1.0;
    }
    f64::from(morgan_motor::curva::ease_in_out(t as f32))
}

/// `hasta` con cada `@define-color` que también está en `desde` mezclado entre los dos (`e` = 1:
/// `hasta`). Lo que no es un `#rrggbb` en los dos queda como en `hasta`.
fn mezclar_css(desde: &str, hasta: &str, e: f64) -> String {
    if e >= 1.0 {
        return hasta.to_owned();
    }
    let color = |l: &str| -> Option<(String, String)> {
        let (nombre, valor) = l.trim().strip_prefix("@define-color ")?.split_once(' ')?;
        let hex = valor.trim().strip_suffix(';')?.trim();
        let ok = hex.len() == 7
            && hex.starts_with('#')
            && hex[1..].bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| (nombre.to_owned(), hex.to_owned()))
    };
    let antes: std::collections::HashMap<String, String> =
        desde.lines().filter_map(color).collect();
    let mut s = String::with_capacity(hasta.len());
    for l in hasta.lines() {
        match color(l).and_then(|(n, h)| Some((antes.get(&n)?.clone(), n, h))) {
            Some((a, n, h)) => {
                s.push_str(&format!(
                    "@define-color {n} {};",
                    morgan_temas::paleta::mezcla(&h, &a, e)
                ));
            }
            None => s.push_str(l),
        }
        s.push('\n');
    }
    s
}

/// La opacidad de las superficies que se dibuja. Un tema claro sobre un fondo oscuro (un
/// wallpaper, una ventana detrás) se apaga con la misma translucencia que a uno oscuro le
/// sienta bien: el papel se vuelve gris y las letras pierden contraste. En uno claro el velo
/// que el usuario eligió se reduce a un tercio (0,85 pasa a 0,95).
fn opacidad_efectiva(colores: &str, opacidad: f64) -> f64 {
    use morgan_motor::color::{Paleta, luminancia};
    if luminancia(&Paleta::desde_css(colores).surface) >= 0.18 {
        opacidad_clara(opacidad)
    } else {
        opacidad
    }
}

/// La opacidad de un tema claro: un tercio del velo elegido.
pub fn opacidad_clara(opacidad: f64) -> f64 {
    1.0 - (1.0 - opacidad) / 3.0
}

fn monitor(path: &Path, inner: Weak<Inner>) -> Option<gio::FileMonitor> {
    let m = gio::File::for_path(path)
        .monitor_file(FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        .inspect_err(|e| eprintln!("morgan: tema: no se puede vigilar {}: {e}", path.display()))
        .ok()?;
    m.connect_changed(move |_, _, _, event| {
        // CHANGED llega a mitad de una escritura; la recarga espera a CHANGES_DONE_HINT.
        if recarga(event)
            && let Some(inner) = inner.upgrade()
        {
            inner.programar();
        }
    });
    Some(m)
}

fn recarga(event: FileMonitorEvent) -> bool {
    !matches!(
        event,
        FileMonitorEvent::Changed
            | FileMonitorEvent::AttributeChanged
            | FileMonitorEvent::PreUnmount
            | FileMonitorEvent::Unmounted
    )
}

#[cfg(test)]
mod pruebas {
    use super::{mezclar_css, opacidad_efectiva};

    #[test]
    fn el_fundido_mezcla_los_colores_y_deja_lo_demas() {
        let a = "/* hoja */\n@define-color surface #000000;\n@define-color primary #ff0000;\n";
        let b = "/* hoja */\n@define-color surface #ffffff;\n@define-color primary #0000ff;\n@define-color nuevo #123456;\n";
        let m = mezclar_css(a, b, 0.5);
        assert!(m.contains("@define-color surface #808080;"), "{m}");
        assert!(m.contains("@define-color primary #800080;"), "{m}");
        assert!(m.contains("@define-color nuevo #123456;"), "{m}");
        assert!(m.starts_with("/* hoja */\n"));
        assert_eq!(
            mezclar_css(a, b, 0.0).lines().nth(1),
            Some("@define-color surface #000000;")
        );
        assert_eq!(mezclar_css(a, b, 1.0), b);
    }

    #[test]
    fn el_fundido_termina() {
        let t0 = std::time::Instant::now();
        assert_eq!(super::avance(t0, t0 + super::FUNDIDO), 1.0);
        assert!(super::avance(t0, t0) < 1e-6);
        let mitad = super::avance(t0, t0 + super::FUNDIDO / 2);
        assert!((mitad - 0.5).abs() < 0.01, "{mitad}");
    }

    #[test]
    fn un_tema_claro_se_vela_menos_que_uno_oscuro() {
        let claro = "@define-color surface #fdf6e3;";
        let oscuro = "@define-color surface #17130b;";
        assert_eq!(opacidad_efectiva(oscuro, 0.85), 0.85);
        assert!((opacidad_efectiva(claro, 0.85) - 0.95).abs() < 1e-9);
        // Sin velo, sin cambio; con la mitad, a cinco sextos.
        assert_eq!(opacidad_efectiva(claro, 1.0), 1.0);
        assert!((opacidad_efectiva(claro, 0.5) - 5.0 / 6.0).abs() < 1e-9);
    }
}
