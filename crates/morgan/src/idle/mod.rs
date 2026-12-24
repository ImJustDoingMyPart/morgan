//! El dueño del idle es quien tiene `org.freedesktop.ScreenSaver`. Si es de otro, morgan no
//! arranca nada de esto: dos idles a la vez apagarían y bloquearían por duplicado.
//!
//! Con `MORGAN_SIN_LOGIND=1` (un Hyprland anidado, cuyo bus del sistema es el de verdad) no se
//! toca logind.
//!
//! Frenan los tiempos: caffeine, `org.freedesktop.ScreenSaver` (navegadores, SDL), el `idle` de
//! logind y los inhibidores de Wayland (mpv, las reglas `idle_inhibit`), que se ven con el pulso
//! (`wayland.rs`). `quienes` dice cuáles, para la barra.
//!
//! Antes de apagar y de bloquear, un fundido a negro (`velo.rs`); cualquier tecla lo cancela.

mod dormir;
mod logind;
mod screensaver;
mod unidad;
mod velo;
mod wayland;

use std::cell::{Cell, RefCell};
use std::os::fd::OwnedFd;
use std::rc::Rc;
use std::time::Duration;

use velo::Velo;

use zbus::Proxy;
use zbus::zvariant::OwnedObjectPath;

use crate::compositor::Compositor;
use crate::config;
use crate::osd::Aviso;
use logind::Logind;
use unidad::Unidad;
use wayland::Notificador;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    Apagar,
    Bloquear,
    Suspender,
    /// De entrada, mientras las pantallas están apagadas: su `resumed` las prende.
    Despertar,
    /// De entrada, con la sesión bloqueada: apaga lo que prendió una tecla y quedó ahí.
    Bloqueada,
    /// El pulso, la mitad que respetan los inhibidores de Wayland.
    Pulso,
    /// El pulso, la mitad de entrada.
    PulsoEntrada,
}

/// logind espera como mucho `InhibitDelayMaxSec` (5 s); morgan suelta antes para no llegar
/// al tope.
const ESPERA_BLOQUEO: Duration = Duration::from_secs(4);

/// Antes de suspender por inactividad no hay tope de logind: se espera más, y sin bloqueo no se
/// suspende.
const ESPERA_BLOQUEO_IDLE: Duration = Duration::from_secs(10);

/// Lo que tarda `Despertar` en quedar inactiva: después, cualquier tecla prende.
const DESPERTAR_MS: u32 = 100;

/// Como GNOME: bloqueada, las pantallas se apagan tras 30 s sin tocar nada.
const APAGAR_BLOQUEADA_MS: u32 = 30_000;

/// Un monitor puede aparecer porque alguien tocó una tecla, y el aviso de la tecla llega por otro
/// lado: se espera a saberlo antes de apagarlo.
const RECONEXION: Duration = Duration::from_millis(300);

/// Las dos mitades del pulso. Un inhibidor de Wayland es la de entrada inactiva y la otra no.
const PULSO_MS: u32 = 1000;

/// Cuánto tiene que durar esa señal para creerla: Hyprland reinicia la mitad que respeta
/// inhibidores con cada foco, y la vuelve a ver inactiva un `PULSO_MS` después.
const PULSO_FIRME: Duration = Duration::from_millis(1500);

/// Firefox suelta su inhibidor de D-Bus y lo vuelve a tomar cada minuto durante un video, con
/// huecos de 370 a 660 ms (medidos por Noctalia): un hueco así no cuenta como soltarlo.
const SOLTAR_DBUS: Duration = Duration::from_secs(1);

/// Lo que dura el fundido a negro antes de apagar o bloquear (Noctalia: 2 s).
const FUNDIDO: Duration = Duration::from_secs(2);

/// Con el velo negro y el bloqueo pedido, cuánto se espera a que logind diga que está bloqueada
/// antes de sacar el velo igual: nunca queda una pantalla negra que no sea el bloqueo.
const VELO_SIN_BLOQUEO: Duration = Duration::from_secs(5);

/// Con fundido, apagar y bloquear se avisan `FUNDIDO` antes (como mínimo a 1 s): el tiempo
/// elegido es cuando la pantalla queda negra.
pub fn tiempos(c: &config::Idle, inhibido: bool) -> Vec<(Accion, u32)> {
    if inhibido {
        return Vec::new();
    }
    let antes = if c.fundido {
        FUNDIDO.as_millis() as u32
    } else {
        0
    };
    [
        (Accion::Apagar, c.apagar),
        (Accion::Bloquear, c.bloquear),
        (Accion::Suspender, c.suspender),
    ]
    .into_iter()
    .filter(|&(_, min)| min > 0)
    .map(|(a, min)| {
        let ms = min * 60_000;
        match a {
            Accion::Apagar | Accion::Bloquear => (a, ms.saturating_sub(antes).max(1000)),
            _ => (a, ms),
        }
    })
    .collect()
}

/// Quiénes frenan el idle, sin repetir, en el orden en que se muestran: caffeine primero (es
/// del usuario), después las apps.
pub fn juntar(caffeine: bool, grupos: &[&[String]]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    if caffeine {
        v.push(tr!("Caffeine").to_owned());
    }
    for n in grupos.iter().flat_map(|g| g.iter()) {
        if !v.iter().any(|x| x.eq_ignore_ascii_case(n)) {
            v.push(n.clone());
        }
    }
    v
}

pub fn aviso_caffeine(activo: bool) -> Aviso {
    let (texto, icono) = if activo {
        (tr!("Activado"), "󰅶")
    } else {
        (tr!("Desactivado"), "󰅶")
    };
    Aviso::estado(icono, tr!("Caffeine"), texto, activo, 2000)
}

#[derive(Clone)]
pub struct Idle {
    inner: Rc<Inner>,
}

struct Inner {
    config: RefCell<config::Idle>,
    compositor: Compositor,
    activo: Cell<bool>,
    caffeine: Cell<bool>,
    dbus: RefCell<Vec<String>>,
    soltar_dbus: RefCell<Option<glib::SourceId>>,
    logind_inhibe: RefCell<Vec<String>>,
    /// Hay un inhibidor de Wayland (el pulso lo dice).
    wayland: Cell<bool>,
    /// Las ventanas que lo tienen, si el compositor lo sabe.
    ventanas: RefCell<Vec<String>>,
    pulso: Cell<bool>,
    pulso_entrada: Cell<bool>,
    pulso_firme: RefCell<Option<glib::SourceId>>,
    velo: RefCell<Option<Rc<Velo>>>,
    /// Lo que se hace al llegar a negro; vacío, el fundido ya terminó (o no hay).
    fundiendo: RefCell<Vec<Accion>>,
    fin_fundido: RefCell<Option<glib::SourceId>>,
    apagadas: Cell<bool>,
    bloqueada: Cell<bool>,
    notificador: RefCell<Option<Rc<Notificador>>>,
    logind: RefCell<Option<Rc<Logind>>>,
    unidad: RefCell<Option<Rc<Unidad>>>,
    inhibidor: RefCell<Option<OwnedFd>>,
    esperando: RefCell<Vec<async_channel::Sender<()>>>,
    oyentes: RefCell<Vec<Rc<dyn Fn()>>>,
    _screensaver: RefCell<Option<zbus::Connection>>,
    /// Lo que se hace con la señal `Lock` mientras arranca `morgan-lock` (la foto de datos).
    al_bloquear: RefCell<Option<AlBloquear>>,
    /// Se cumplió el tiempo de suspender y nada lo canceló: una tecla o un inhibidor que llegan
    /// mientras se espera el bloqueo frenan la suspensión.
    por_suspender: Cell<bool>,
    /// La suspensión en curso la pidió la inactividad.
    pedida: Cell<bool>,
    /// `dormir::dormido` antes de suspender.
    dormido: Cell<Duration>,
    /// Suspensiones por inactividad seguidas que el sistema rechazó, sin avisar todavía.
    rechazos: Cell<u32>,
    reintento: RefCell<Option<glib::SourceId>>,
    /// La máquina se suspendió sin que la sesión llegara a bloquearse.
    sin_bloqueo: Cell<bool>,
    al_fallar: RefCell<Option<AlFallar>>,
}

/// Lo que salió mal al suspender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falla {
    /// Por inactividad: la máquina quedó prendida.
    NoSuspendio,
    /// Lo pidió el usuario u otro programa, y logind no espera más de `InhibitDelayMaxSec`.
    SuspendioSinBloquear,
    /// El sistema rechazó la suspensión, esta cantidad de veces.
    NoDurmio(u32),
}

type AlFallar = Rc<dyn Fn(Falla)>;
type AlBloquear = Rc<dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>>;

impl Idle {
    pub fn new(config: &config::Idle, compositor: Compositor) -> Self {
        let idle = Idle {
            inner: Rc::new(Inner {
                config: RefCell::new(config.clone()),
                compositor,
                activo: Cell::new(false),
                caffeine: Cell::new(false),
                dbus: RefCell::default(),
                soltar_dbus: RefCell::default(),
                logind_inhibe: RefCell::default(),
                wayland: Cell::new(false),
                ventanas: RefCell::default(),
                pulso: Cell::new(false),
                pulso_entrada: Cell::new(false),
                pulso_firme: RefCell::default(),
                velo: RefCell::default(),
                fundiendo: RefCell::default(),
                fin_fundido: RefCell::default(),
                apagadas: Cell::new(false),
                bloqueada: Cell::new(false),
                notificador: RefCell::default(),
                logind: RefCell::default(),
                unidad: RefCell::default(),
                inhibidor: RefCell::default(),
                esperando: RefCell::default(),
                oyentes: RefCell::default(),
                _screensaver: RefCell::default(),
                al_bloquear: RefCell::default(),
                por_suspender: Cell::new(false),
                pedida: Cell::new(false),
                dormido: Cell::default(),
                rechazos: Cell::new(0),
                reintento: RefCell::default(),
                sin_bloqueo: Cell::new(false),
                al_fallar: RefCell::default(),
            }),
        };
        let yo = idle.clone();
        let antes = RefCell::new(None::<Vec<String>>);
        idle.inner.compositor.al_salidas(move |ahora| {
            let previas = antes.replace(Some(ahora.to_vec()));
            let nueva = previas.is_some_and(|p| {
                crate::compositor::nuevas(&p, ahora)
                    .iter()
                    .any(|n| monitor_nuevo(n))
            });
            if !yo.inner.apagadas.get() || !nueva {
                return;
            }
            let yo = yo.clone();
            glib::timeout_add_local_once(RECONEXION, move || {
                if yo.inner.apagadas.get() {
                    eprintln!("morgan: idle: un monitor se reconectó; se lo apaga otra vez");
                    yo.inner.compositor.dpms(false);
                }
            });
        });
        let yo = idle.clone();
        glib::MainContext::default().spawn_local(async move { yo.arrancar().await });
        idle
    }

    /// Si otro tiene `org.freedesktop.ScreenSaver`, caffeine queda marcado pero no frena nada.
    pub fn activo(&self) -> bool {
        self.inner.activo.get()
    }

    pub fn caffeine(&self) -> bool {
        self.inner.caffeine.get()
    }

    pub fn set_caffeine(&self, si: bool) {
        if self.inner.caffeine.replace(si) != si {
            if si {
                self.prender();
            }
            self.recalcular();
            self.avisar();
        }
    }

    /// Quiénes frenan ahora el apagado y el bloqueo (vacío: nadie). Un inhibidor de Wayland
    /// sin ventana conocida (Umbriel no dice cuál) es «una ventana».
    pub fn quienes(&self) -> Vec<String> {
        let i = &self.inner;
        let ventanas = i.ventanas.borrow();
        let generica = [tr!("Una ventana").to_owned()];
        let wayland: &[String] = match (i.wayland.get(), ventanas.is_empty()) {
            (false, _) => &[],
            (true, true) => &generica,
            (true, false) => &ventanas,
        };
        juntar(
            i.caffeine.get(),
            &[&i.dbus.borrow(), &i.logind_inhibe.borrow(), wayland],
        )
    }

    /// Quiénes van a evitar que la PC se suspenda sola; vacío si nada lo evita o si la
    /// suspensión por inactividad está apagada.
    pub fn sin_suspender(&self) -> Vec<String> {
        if self.inner.config.borrow().suspender == 0 {
            return Vec::new();
        }
        self.quienes()
    }

    pub fn titulos_en_bloqueo(&self) -> bool {
        self.inner.config.borrow().titulos_de_eventos
    }

    fn avisar(&self) {
        let oyentes = self.inner.oyentes.borrow().clone();
        for f in oyentes {
            f();
        }
    }

    pub fn al_cambiar(&self, f: impl Fn() + 'static) {
        self.inner.oyentes.borrow_mut().push(Rc::new(f));
    }

    pub fn aplicar_config(&self, c: &config::Idle) {
        *self.inner.config.borrow_mut() = c.clone();
        self.recalcular();
    }

    async fn arrancar(&self) {
        let (tx, rx) = async_channel::unbounded();
        match screensaver::levantar(tx).await {
            Ok(c) => {
                self.inner._screensaver.replace(Some(c));
            }
            Err(e) => {
                eprintln!(
                    "morgan: idle: {} es de otro ({e}); el idle no es de morgan",
                    screensaver::NOMBRE
                );
                return;
            }
        }
        let yo = self.clone();
        let notificador = Notificador::conectar(move |a, inactivo| yo.evento(a, inactivo));
        match notificador {
            Ok(n) => {
                self.inner.notificador.replace(Some(n));
            }
            Err(e) => {
                eprintln!("morgan: idle: {e}");
                return;
            }
        }
        self.inner.activo.set(true);
        if std::env::var_os("MORGAN_SIN_LOGIND").is_none_or(|v| v.is_empty()) {
            self.conectar_logind();
        }
        // Con un compositor de versión 1 los tiempos ya respetan los inhibidores de Wayland.
        if let Some(n) = self.inner.notificador.borrow().as_ref()
            && n.con_entrada()
        {
            n.pedir_respetando(Accion::Pulso, PULSO_MS);
            n.pedir_entrada(Accion::PulsoEntrada, PULSO_MS);
        }
        self.recalcular();
        self.avisar();
        while let Ok(pedido) = rx.recv().await {
            match pedido {
                screensaver::Pedido::Inhiben(apps) => self.dbus(apps),
                screensaver::Pedido::Actividad => self.actividad(),
            }
        }
    }

    /// Como una tecla: prende lo apagado y las cuentas arrancan de cero.
    fn actividad(&self) {
        self.prender();
        self.recalcular();
        if self.inner.bloqueada.get()
            && let Some(n) = self.inner.notificador.borrow().as_ref()
        {
            n.pedir_entrada(Accion::Bloqueada, APAGAR_BLOQUEADA_MS);
        }
    }

    /// Una app que suelta su inhibidor y lo retoma enseguida no reinicia la cuenta (`SOLTAR_DBUS`).
    fn dbus(&self, apps: Vec<String>) {
        if let Some(id) = self.inner.soltar_dbus.take() {
            id.remove();
        }
        if apps.is_empty() && !self.inner.dbus.borrow().is_empty() {
            let yo = self.clone();
            let id = glib::timeout_add_local_once(SOLTAR_DBUS, move || {
                yo.inner.soltar_dbus.take();
                yo.poner_dbus(Vec::new());
            });
            self.inner.soltar_dbus.replace(Some(id));
            return;
        }
        self.poner_dbus(apps);
    }

    fn poner_dbus(&self, apps: Vec<String>) {
        let antes = self.inner.dbus.replace(apps);
        let ahora = self.inner.dbus.borrow().clone();
        if antes.is_empty() != ahora.is_empty() {
            self.recalcular();
        }
        if antes != ahora {
            self.avisar();
        }
    }

    fn inhibido(&self) -> bool {
        let i = &self.inner;
        i.caffeine.get()
            || !i.dbus.borrow().is_empty()
            || !i.logind_inhibe.borrow().is_empty()
            || i.wayland.get()
    }

    /// Un inhibidor nuevo frena la cuenta pero no prende unas pantallas ya apagadas: eso es
    /// solo de la entrada (`Despertar`). Un fundido a mitad de camino se cancela (un video que
    /// arranca no se tapa).
    fn recalcular(&self) {
        self.cancelar_fundido();
        self.no_suspender();
        if let Some(n) = self.inner.notificador.borrow().as_ref() {
            n.poner(&tiempos(&self.inner.config.borrow(), self.inhibido()));
        }
    }

    fn evento(&self, accion: Accion, inactivo: bool) {
        match (accion, inactivo) {
            (Accion::Apagar | Accion::Bloquear, true) => self.fundir(accion),
            (Accion::Bloqueada, true) => self.apagar(),
            // La entrada volvió: el fundido se cancela, y el velo que quedó también se va.
            (Accion::Apagar | Accion::Bloquear, false) => {
                self.cancelar_fundido();
                if !self.inner.apagadas.get() {
                    self.inner.velo.take();
                }
                // Sin notificaciones de entrada, el `resumed` es lo único que hay.
                if accion == Accion::Apagar && !self.con_entrada() {
                    self.prender();
                }
            }
            (Accion::Despertar, false) => self.prender(),
            (Accion::Suspender, true) => {
                self.inner.por_suspender.set(true);
                self.suspender_por_idle();
            }
            (Accion::Suspender, false) => self.no_suspender(),
            (Accion::Pulso, si) => {
                self.inner.pulso.set(si);
                if si {
                    self.cambio_pulso();
                    self.poner_wayland(false);
                } else if self.inner.pulso_entrada.get() {
                    self.cambio_pulso();
                    self.vigilar_pulso();
                }
            }
            (Accion::PulsoEntrada, si) => {
                self.inner.pulso_entrada.set(si);
                self.cambio_pulso();
                if si && !self.inner.pulso.get() {
                    self.vigilar_pulso();
                }
            }
            _ => {}
        }
    }

    /// Cualquier cambio del pulso suelta la espera que había.
    fn cambio_pulso(&self) {
        if let Some(id) = self.inner.pulso_firme.take() {
            id.remove();
        }
    }

    /// Sin entrada y con la mitad que respeta inhibidores activa: si sigue así `PULSO_FIRME`,
    /// hay un inhibidor de Wayland. Con entrada, el estado queda como estaba: moverse mientras
    /// mpv reproduce no lo suelta (lo suelta solo `Pulso` inactivo, que dice que no hay ninguno).
    fn vigilar_pulso(&self) {
        let yo = self.clone();
        let id = glib::timeout_add_local_once(PULSO_FIRME, move || {
            yo.inner.pulso_firme.take();
            if yo.inner.pulso_entrada.get() && !yo.inner.pulso.get() {
                yo.poner_wayland(true);
            }
        });
        self.inner.pulso_firme.replace(Some(id));
    }

    fn poner_wayland(&self, si: bool) {
        if self.inner.wayland.replace(si) == si {
            return;
        }
        eprintln!(
            "morgan: idle: inhibidor de Wayland {}",
            if si { "puesto" } else { "suelto" } // no-tr
        );
        self.inner.ventanas.borrow_mut().clear();
        self.recalcular();
        self.avisar();
        if si {
            let yo = self.clone();
            glib::MainContext::default().spawn_local(async move {
                let v: Vec<String> = yo
                    .inner
                    .compositor
                    .clientes()
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| c.inhibe && !c.clase.is_empty())
                    .map(|c| c.clase)
                    .collect();
                if yo.inner.wayland.get() && !v.is_empty() {
                    *yo.inner.ventanas.borrow_mut() = v;
                    yo.avisar();
                }
            });
        }
    }

    /// Con las pantallas ya apagadas, o sin fundido, se actúa en el momento. Un segundo tiempo
    /// que se cumple mientras funde se suma a lo que se hace al llegar a negro.
    fn fundir(&self, accion: Accion) {
        let i = &self.inner;
        if !i.fundiendo.borrow().is_empty() {
            i.fundiendo.borrow_mut().push(accion);
            return;
        }
        if !i.config.borrow().fundido || i.apagadas.get() || i.velo.borrow().is_some() {
            return self.actuar(accion);
        }
        match Velo::abrir(FUNDIDO) {
            Ok(v) => {
                i.velo.replace(Some(v));
            }
            Err(e) => {
                eprintln!("morgan: idle: sin fundido: {e}");
                return self.actuar(accion);
            }
        }
        i.fundiendo.borrow_mut().push(accion);
        let yo = self.clone();
        let id = glib::timeout_add_local_once(FUNDIDO, move || {
            yo.inner.fin_fundido.take();
            let acciones = std::mem::take(&mut *yo.inner.fundiendo.borrow_mut());
            for a in acciones {
                yo.actuar(a);
            }
        });
        i.fin_fundido.replace(Some(id));
    }

    fn actuar(&self, accion: Accion) {
        match accion {
            Accion::Apagar => self.apagar(),
            Accion::Bloquear => {
                self.bloquear();
                // El velo se va cuando la sesión queda bloqueada (`releer_bloqueo`); si eso no
                // llega, igual.
                if self.inner.velo.borrow().is_some() {
                    let yo = self.clone();
                    glib::timeout_add_local_once(VELO_SIN_BLOQUEO, move || {
                        if !yo.inner.apagadas.get() && yo.inner.fundiendo.borrow().is_empty() {
                            yo.inner.velo.take();
                        }
                    });
                }
            }
            _ => {}
        }
    }

    fn cancelar_fundido(&self) {
        let i = &self.inner;
        if let Some(id) = i.fin_fundido.take() {
            id.remove();
            i.fundiendo.borrow_mut().clear();
            i.velo.take();
        }
    }

    fn con_entrada(&self) -> bool {
        let n = self.inner.notificador.borrow();
        n.as_ref().is_some_and(|n| n.con_entrada())
    }

    fn apagar(&self) {
        if self.inner.apagadas.replace(true) {
            return;
        }
        eprintln!("morgan: idle: pantallas apagadas");
        self.inner.compositor.dpms(false);
        if let Some(n) = self.inner.notificador.borrow().as_ref() {
            n.pedir_entrada(Accion::Despertar, DESPERTAR_MS);
        }
    }

    fn prender(&self) {
        self.inner.velo.take();
        if let Some(n) = self.inner.notificador.borrow().as_ref() {
            n.soltar_entrada(Accion::Despertar);
        }
        if self.inner.apagadas.replace(false) {
            eprintln!("morgan: idle: pantallas prendidas");
            self.inner.compositor.dpms(true);
        }
    }

    /// Primero el bloqueo y después la suspensión: si la sesión no queda bloqueada, la máquina
    /// sigue prendida y se avisa. Sin logind no hace nada: suspendería la máquina.
    fn suspender_por_idle(&self) {
        let yo = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let Some(l) = yo.inner.logind.borrow().clone() else {
                return;
            };
            let bloqueada = yo.asegurar_bloqueo(&l, ESPERA_BLOQUEO_IDLE).await;
            if !yo.inner.por_suspender.get() {
                return;
            }
            if !bloqueada {
                eprintln!("morgan: idle: la sesión no se bloqueó; no se suspende");
                yo.fallar(Falla::NoSuspendio);
                return;
            }
            yo.inner.pedida.set(true);
            if let Err(e) = l.suspender().await {
                yo.inner.pedida.set(false);
                eprintln!("morgan: idle: suspender: {e}");
            }
        });
    }

    /// Algo frenó la suspensión por inactividad: tampoco se reintenta, y si el sistema ya la
    /// había rechazado se dice ahora.
    fn no_suspender(&self) {
        self.inner.por_suspender.set(false);
        if let Some(id) = self.inner.reintento.take() {
            id.remove();
        }
        self.avisar_rechazos();
    }

    fn avisar_rechazos(&self) {
        let n = self.inner.rechazos.take();
        if n > 0 {
            self.fallar(Falla::NoDurmio(n));
        }
    }

    /// El sistema rechazó la suspensión. La que pidió el usuario se avisa y nada más; la de
    /// inactividad se vuelve a intentar mientras nadie toque nada, y se avisa al final.
    fn no_durmio(&self) {
        let i = &self.inner;
        eprintln!("morgan: idle: el sistema rechazó la suspensión");
        i.rechazos.set(i.rechazos.get() + 1);
        let por_idle = i.pedida.get() && i.por_suspender.get();
        if !por_idle || i.rechazos.get() >= dormir::INTENTOS {
            return self.avisar_rechazos();
        }
        let yo = self.clone();
        let id = glib::timeout_add_local_once(dormir::REINTENTO, move || {
            yo.inner.reintento.take();
            yo.suspender_por_idle();
        });
        if let Some(viejo) = i.reintento.replace(Some(id)) {
            viejo.remove();
        }
    }

    /// Pide el bloqueo si hace falta y espera a que la sesión quede bloqueada. Dice si quedó.
    async fn asegurar_bloqueo(&self, l: &Logind, tope: Duration) -> bool {
        if l.bloqueada().await.unwrap_or(false) {
            return true;
        }
        let (tx, rx) = async_channel::bounded(1);
        self.inner.esperando.borrow_mut().push(tx);
        if let Err(e) = l.bloquear().await {
            eprintln!("morgan: idle: bloquear antes de suspender: {e}");
        }
        // `LockedHint` pudo cambiar antes de que se armara la espera.
        if l.bloqueada().await.unwrap_or(false) {
            return true;
        }
        futures_lite::future::or(
            async {
                let _ = rx.recv().await;
            },
            async {
                glib::timeout_future(tope).await;
            },
        )
        .await;
        l.bloqueada().await.unwrap_or(false)
    }

    /// Quién avisa lo que salió mal al suspender.
    pub fn al_fallar(&self, f: impl Fn(Falla) + 'static) {
        self.inner.al_fallar.replace(Some(Rc::new(f)));
    }

    fn fallar(&self, f: Falla) {
        let oyente = self.inner.al_fallar.borrow().clone();
        if let Some(o) = oyente {
            o(f);
        }
    }

    /// Lo que corre a la vez que arranca `morgan-lock`: el bloqueo no lo espera. Lo que hace
    /// antes de su primer `await` ocurre antes de pedir el arranque.
    pub fn al_bloquear<F, Fut>(&self, f: F)
    where
        F: Fn() -> Fut + 'static,
        Fut: std::future::Future<Output = ()> + 'static,
    {
        self.inner
            .al_bloquear
            .replace(Some(Rc::new(move || Box::pin(f()))));
    }

    async fn acompanar_bloqueo(&self) {
        let f = self.inner.al_bloquear.borrow().clone();
        if let Some(f) = f {
            f().await;
        }
    }

    /// La señal `Lock` que vuelve es la que arranca `morgan-lock`.
    pub fn bloquear(&self) {
        let logind = self.inner.logind.borrow().clone();
        glib::MainContext::default().spawn_local(async move {
            match logind {
                Some(l) => {
                    if let Err(e) = l.bloquear().await {
                        eprintln!("morgan: idle: bloquear: {e}");
                    }
                }
                None => lanzar_sin_logind(),
            }
        });
    }

    fn conectar_logind(&self) {
        let yo = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let l = match Logind::conectar().await {
                Ok(l) => Rc::new(l),
                Err(e) => {
                    eprintln!("morgan: idle: logind: {e}");
                    return;
                }
            };
            yo.inner.logind.replace(Some(l.clone()));
            match Unidad::conectar().await {
                Ok(u) => {
                    let u = Rc::new(u);
                    let y = yo.clone();
                    let u2 = u.clone();
                    glib::MainContext::default().spawn_local(async move {
                        let r = u2
                            .al_cambiar(move || {
                                let y = y.clone();
                                glib::MainContext::default()
                                    .spawn_local(async move { y.revisar_marca().await });
                            })
                            .await;
                        if let Err(e) = r {
                            eprintln!("morgan: idle: morgan-lock.service: {e}");
                        }
                    });
                    yo.inner.unidad.replace(Some(u));
                }
                Err(e) => eprintln!("morgan: idle: morgan-lock.service: {e}"),
            }
            yo.revisar_marca().await;
            yo.releer_bloqueo(&l).await;
            yo.tomar_inhibidor().await;
            yo.releer_inhibidores().await;
            // Cada escucha en su tarea, con su copia de la conexión.
            let ctx = glib::MainContext::default();
            let (l1, l2, l3, l4) = (l.clone(), l.clone(), l.clone(), l);
            let (y1, y2, y3, y4) = (yo.clone(), yo.clone(), yo.clone(), yo);
            ctx.spawn_local(async move {
                registrar(
                    l1.al_lock(move || {
                        let y = y1.clone();
                        glib::MainContext::default().spawn_local(async move {
                            futures_lite::future::zip(
                                y.acompanar_bloqueo(),
                                arrancar_morgan_lock(),
                            )
                            .await;
                        });
                    })
                    .await,
                );
            });
            ctx.spawn_local(async move {
                registrar(l2.al_suspender(move |antes| y2.suspender(antes)).await);
            });
            ctx.spawn_local(async move {
                registrar(l3.al_cambiar_bloqueo(move || y3.cambio_bloqueo()).await);
            });
            ctx.spawn_local(async move {
                let r = l4
                    .al_cambiar_inhibidores(move || {
                        let y = y4.clone();
                        glib::MainContext::default()
                            .spawn_local(async move { y.releer_inhibidores().await });
                    })
                    .await;
                registrar(r);
            });
        });
    }

    async fn tomar_inhibidor(&self) {
        let Some(l) = self.inner.logind.borrow().clone() else {
            return;
        };
        match l.inhibir_suspension().await {
            Ok(fd) => {
                self.inner.inhibidor.replace(Some(fd));
            }
            Err(e) => eprintln!("morgan: idle: inhibidor de suspensión: {e}"),
        }
    }

    async fn releer_inhibidores(&self) {
        let Some(l) = self.inner.logind.borrow().clone() else {
            return;
        };
        let v = match l.inhibidores_idle().await {
            Ok(v) => v,
            Err(e) => {
                eprintln!("morgan: idle: ListInhibitors: {e}");
                return;
            }
        };
        let antes = self.inner.logind_inhibe.replace(v);
        let ahora = self.inner.logind_inhibe.borrow().clone();
        if antes.is_empty() != ahora.is_empty() {
            self.recalcular();
        }
        if antes != ahora {
            self.avisar();
        }
    }

    /// Soltar el inhibidor recién con la sesión bloqueada (o al tope de espera: un inhibidor
    /// `delay` no puede frenar la suspensión, solo demorarla).
    fn suspender(&self, antes: bool) {
        if antes {
            self.inner.dormido.set(dormir::dormido());
        }
        let yo = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let Some(l) = yo.inner.logind.borrow().clone() else {
                return;
            };
            if !antes {
                let durmio = dormir::durmio(yo.inner.dormido.get(), dormir::dormido());
                if !durmio && yo.inner.apagadas.get() {
                    // Nadie tocó nada: siguen apagadas, por si el intento las prendió.
                    yo.inner.compositor.dpms(false);
                } else {
                    // Al despertar, prendidas aunque morgan las creyera prendidas.
                    yo.inner.apagadas.set(true);
                    yo.prender();
                }
                yo.tomar_inhibidor().await;
                let sin_bloqueo = yo.inner.sin_bloqueo.replace(false);
                if sin_bloqueo && !l.bloqueada().await.unwrap_or(false) {
                    yo.bloquear();
                }
                if !durmio {
                    yo.no_durmio();
                } else {
                    yo.inner.rechazos.set(0);
                    if sin_bloqueo {
                        yo.fallar(Falla::SuspendioSinBloquear);
                    }
                }
                yo.inner.pedida.set(false);
                return;
            }
            if !yo.asegurar_bloqueo(&l, ESPERA_BLOQUEO).await {
                eprintln!("morgan: idle: se suspende sin que la sesión se haya bloqueado");
                yo.inner.sin_bloqueo.set(true);
            }
            yo.inner.inhibidor.take();
        });
    }

    fn cambio_bloqueo(&self) {
        let Some(l) = self.inner.logind.borrow().clone() else {
            return;
        };
        let yo = self.clone();
        glib::MainContext::default().spawn_local(async move {
            yo.revisar_marca().await;
            yo.releer_bloqueo(&l).await;
            if yo.inner.bloqueada.get() {
                for tx in yo.inner.esperando.take() {
                    let _ = tx.try_send(());
                }
            }
        });
    }

    /// `LockedHint` sin `morgan-lock.service` corriendo es una marca huérfana (ver `unidad`):
    /// se saca, y el cambio de la propiedad vuelve a pasar por `releer_bloqueo`.
    async fn revisar_marca(&self) {
        let Some(l) = self.inner.logind.borrow().clone() else {
            return;
        };
        let Some(u) = self.inner.unidad.borrow().clone() else {
            return;
        };
        if !l.bloqueada().await.unwrap_or(false) {
            return;
        }
        match u.parada().await {
            Ok(Some(true)) => {
                eprintln!(
                    "morgan: idle: la sesión figuraba bloqueada sin morgan-lock corriendo; se saca la marca"
                );
                if let Err(e) = l.desmarcar_bloqueada().await {
                    eprintln!("morgan: idle: SetLockedHint: {e}");
                }
            }
            Ok(_) => {}
            Err(e) => eprintln!("morgan: idle: morgan-lock.service: {e}"),
        }
    }

    async fn releer_bloqueo(&self, l: &Logind) {
        let si = l.bloqueada().await.unwrap_or(false);
        if self.inner.bloqueada.replace(si) == si {
            return;
        }
        if si {
            self.inner.velo.take();
        }
        if let Some(n) = self.inner.notificador.borrow().as_ref() {
            if si {
                n.pedir_entrada(Accion::Bloqueada, APAGAR_BLOQUEADA_MS);
            } else {
                n.soltar_entrada(Accion::Bloqueada);
            }
        }
    }
}

/// Muchos monitores, al quedarse sin señal, se desconectan y vuelven a los pocos segundos.
/// Hyprland prende al que vuelve aunque DPMS esté apagado: lo corrigió en 0.55.3 y lo perdió en
/// 0.56.0. `FALLBACK` es el que Hyprland pone mientras no hay ninguno.
/// La salida de respaldo de Hyprland (sin monitores) no cuenta.
fn monitor_nuevo(nombre: &str) -> bool {
    nombre != "FALLBACK"
}

fn registrar(r: zbus::Result<()>) {
    if let Err(e) = r {
        eprintln!("morgan: idle: logind: {e}");
    }
}

/// Fuera del cgroup de morgan, y arrancar una unidad activa no hace nada: dos bloqueos no se
/// apilan.
async fn arrancar_morgan_lock() {
    let r: zbus::Result<OwnedObjectPath> = async {
        let c = zbus::Connection::session().await?;
        let p = Proxy::new(
            &c,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
        )
        .await?;
        p.call("StartUnit", &("morgan-lock.service", "replace"))
            .await
    }
    .await;
    if let Err(e) = r {
        eprintln!("morgan: idle: arrancar morgan-lock: {e}");
    }
}

fn lanzar_sin_logind() {
    crate::comando::lanzar(&["morgan-lock", "--pam", "vlock", "--sin-logind"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn por_defecto() {
        let t = tiempos(&config::Idle::default(), false);
        assert_eq!(
            t,
            [
                (Accion::Apagar, 598_000),
                (Accion::Bloquear, 1_198_000),
                (Accion::Suspender, 3_600_000)
            ],
            "apagar y bloquear, el fundido antes"
        );
        let sin = config::Idle {
            fundido: false,
            ..Default::default()
        };
        assert_eq!(tiempos(&sin, false)[0], (Accion::Apagar, 600_000));
    }

    #[test]
    fn quienes_sin_repetir_y_caffeine_primero() {
        let dbus = ["firefox".to_owned()];
        let logind = ["Steam".to_owned(), "Firefox".to_owned()];
        assert_eq!(
            juntar(true, &[&dbus, &logind]),
            ["Caffeine", "firefox", "Steam"]
        );
        assert!(juntar(false, &[&[], &[]]).is_empty());
    }

    #[test]
    fn inhibido_no_corre_ninguno() {
        assert!(tiempos(&config::Idle::default(), true).is_empty());
    }

    #[test]
    fn monitor_que_vuelve() {
        assert!(monitor_nuevo("DP-3"));
        assert!(!monitor_nuevo("FALLBACK"));
    }

    #[test]
    fn cero_es_nunca() {
        let c = config::Idle {
            apagar: 0,
            bloquear: 5,
            suspender: 0,
            fundido: false,
            titulos_de_eventos: true,
        };
        assert_eq!(tiempos(&c, false), [(Accion::Bloquear, 300_000)]);
        let c = config::Idle { suspender: 60, ..c };
        assert_eq!(
            tiempos(&c, false),
            [(Accion::Bloquear, 300_000), (Accion::Suspender, 3_600_000)]
        );
    }
}
