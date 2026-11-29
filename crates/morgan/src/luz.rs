//! Tres modos, como los perfiles de energía: apagada, encendida y automática. Automática es el
//! horario de la config (`[nightlight] schedule`): sigue al sol (`sol.rs`, con la ciudad del
//! clima) o a las horas fijas. Elegir encendida o apagada en el centro sale de automática;
//! `morganctl nightlight toggle` con automática vale hasta el próximo cambio de horario.
//!
//! Fuera de Hyprland, en vez de `hyprsunset` corre `morgan nightlight` (`gama.rs`), con el
//! mismo trato.
//!
//! Hyprland funde cada cambio de la CTM y no deja preguntar si está en identidad, así que
//! prendida es que `hyprsunset` corre: al prender se lanza con la temperatura (funde de neutro
//! a cálido) y al apagar se le pide `identity` y se lo termina cuando acabó el fundido.
//!
//! Corre como unidad propia y no como hijo: en el cgroup de morgan, reiniciar morgan la
//! apagaría de golpe. Así sobrevive al reinicio, y el estado del arranque sale de preguntarle a
//! systemd.
//!
//! Un solo timeout hasta el próximo cambio de horario, con tope de 15 minutos para que una
//! suspensión o un cambio de hora no lo desfasen (el reloj de glib es monótono).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crate::comando;
use crate::config;
use crate::osd::{Aviso, Osd};

const UNIDAD: &str = "morgan-nightlight";
/// El nombre hasta 0.1.1: una luz prendida con él antes de actualizar también se apaga.
const UNIDAD_VIEJA: &str = "morgan-luz";

/// La velocidad 5 son 500 ms, con un poco de margen.
const FUNDIDO: Duration = Duration::from_millis(600);

/// La ventana puede cruzar la medianoche. `prender == apagar` es nunca.
pub fn plan(ahora: u32, prender: u32, apagar: u32) -> (bool, u32) {
    const DIA: u32 = 24 * 60;
    if prender == apagar {
        return (false, DIA);
    }
    let dentro = if prender < apagar {
        (prender..apagar).contains(&ahora)
    } else {
        ahora >= prender || ahora < apagar
    };
    let proximo = if dentro { apagar } else { prender };
    (dentro, (proximo + DIA - ahora) % DIA)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    Apagada,
    Encendida,
    Automatica,
}

impl Modo {
    pub const TODOS: [Modo; 3] = [Modo::Apagada, Modo::Encendida, Modo::Automatica];

    /// El glifo y el nombre, para la tarjeta y su lista: un sol, una luna y un atardecer.
    pub fn etiqueta(self) -> (&'static str, &'static str) {
        match self {
            Modo::Apagada => ("󰖙", tr!("Apagada")),
            Modo::Encendida => ("󰖔", tr!("Encendida")),
            Modo::Automatica => ("󰖚", tr!("Automática")),
        }
    }
}

/// Cuándo se prende y se apaga hoy, en minutos del día: la puesta y la salida del sol, o las
/// horas fijas si no hay ciudad, no se pide el sol o ese día no sale (noche o día polar).
pub fn horario_de_hoy(
    c: &config::Luz,
    coordenadas: Option<(f64, f64)>,
    fecha: (i32, u32, u32),
    offset_min: i32,
) -> (u32, u32) {
    if c.sol
        && let Some((lat, lon)) = coordenadas
        && let Some((sale, se_pone)) = crate::sol::salida_y_puesta(lat, lon, fecha, offset_min)
    {
        return (se_pone, sale);
    }
    (
        config::minutos_del_dia(&c.prender),
        config::minutos_del_dia(&c.apagar),
    )
}

pub fn hora(minutos: u32) -> String {
    format!("{:02}:{:02}", minutos / 60 % 24, minutos % 60)
}

pub fn aviso(prendida: bool, temperatura: u32) -> Aviso {
    let texto = if prendida {
        trf!("Activada · {} K", temperatura)
    } else {
        tr!("Desactivada").to_owned()
    };
    Aviso::estado("󰖔", tr!("Luz nocturna"), &texto, prendida, 2000)
}

type AlAutomatica = Rc<dyn Fn(bool)>;

#[derive(Clone)]
pub struct Luz {
    inner: Rc<Inner>,
}

struct Inner {
    config: RefCell<config::Luz>,
    /// Las del clima, para seguir al sol.
    coordenadas: Cell<Option<(f64, f64)>>,
    /// Guarda el horario en la config (lo hace el menú, dueño del archivo).
    al_automatica: RefCell<Option<AlAutomatica>>,
    osd: Osd,
    turno: Cell<u64>,
    estado: Cell<Option<bool>>,
    prendida: Cell<bool>,
    /// Sube con cada prender o apagar: un apagado que espera el fundido no termina el proceso si
    /// en el medio se volvió a prender.
    orden: Cell<u64>,
    oyentes: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl Luz {
    pub fn new(c: &config::Luz, coordenadas: Option<(f64, f64)>, osd: Osd) -> Self {
        let luz = Luz {
            inner: Rc::new(Inner {
                config: RefCell::new(c.clone()),
                coordenadas: Cell::new(coordenadas),
                al_automatica: RefCell::default(),
                osd,
                turno: Cell::new(0),
                estado: Cell::new(None),
                prendida: Cell::new(false),
                orden: Cell::new(0),
                oyentes: RefCell::default(),
            }),
        };
        let yo = luz.clone();
        glib::MainContext::default().spawn_local(async move {
            if unidad_activa().await {
                yo.inner.prendida.set(true);
                yo.avisar_oyentes();
            }
            yo.armar();
        });
        luz
    }

    pub fn prendida(&self) -> bool {
        self.inner.prendida.get()
    }

    pub fn modo(&self) -> Modo {
        if self.inner.config.borrow().horario {
            Modo::Automatica
        } else if self.prendida() {
            Modo::Encendida
        } else {
            Modo::Apagada
        }
    }

    /// Con automática, el próximo cambio: `(se prende, "HH:MM")`.
    pub fn proximo(&self) -> Option<(bool, String)> {
        let c = self.inner.config.borrow();
        if !c.horario {
            return None;
        }
        let ahora = glib::DateTime::now_local().ok()?;
        let (prender, apagar) = self.horario(&c, &ahora);
        let minutos = ahora.hour() as u32 * 60 + ahora.minute() as u32;
        let (dentro, _) = plan(minutos, prender, apagar);
        Some((!dentro, hora(if dentro { apagar } else { prender })))
    }

    fn horario(&self, c: &config::Luz, ahora: &glib::DateTime) -> (u32, u32) {
        let fecha = (ahora.year(), ahora.month() as u32, ahora.day_of_month() as u32);
        let offset = (ahora.utc_offset().as_seconds() / 60) as i32;
        horario_de_hoy(c, self.inner.coordenadas.get(), fecha, offset)
    }

    pub fn al_automatica(&self, f: impl Fn(bool) + 'static) {
        self.inner.al_automatica.replace(Some(Rc::new(f)));
    }

    /// Desde la lista del centro. Automática guarda el horario y él decide; encendida o apagada
    /// lo sacan y ponen la luz así.
    pub fn elegir(&self, modo: Modo) {
        let automatica = modo == Modo::Automatica;
        if self.inner.config.borrow().horario != automatica {
            let f = self.inner.al_automatica.borrow().clone();
            match f {
                Some(f) => f(automatica),
                None => {
                    let mut c = self.inner.config.borrow().clone();
                    c.horario = automatica;
                    self.aplicar_config(&c, self.inner.coordenadas.get());
                }
            }
        }
        if !automatica {
            self.lanzar(modo == Modo::Encendida);
        }
        self.avisar_oyentes();
    }

    pub fn al_cambiar(&self, f: impl Fn() + 'static) {
        self.inner.oyentes.borrow_mut().push(Rc::new(f));
    }

    fn avisar_oyentes(&self) {
        let oyentes: Vec<_> = self.inner.oyentes.borrow().clone();
        for f in oyentes {
            f();
        }
    }

    pub async fn poner(&self, si: bool) -> Result<(), String> {
        let i = &self.inner;
        let orden = i.orden.get() + 1;
        i.orden.set(orden);
        let temperatura = i.config.borrow().temperatura;
        if si {
            prender(temperatura).await?;
        } else if unidad_activa().await {
            // Si ya no corre, no hay fundido que esperar.
            if es_hyprland() {
                let _ = comando::salida(&["hyprctl", "hyprsunset", "identity"]).await;
            } else {
                // `morgan nightlight` funde a neutro y sale solo.
                let _ =
                    comando::salida(&["systemctl", "--user", "kill", "--signal=SIGUSR1", UNIDAD])
                        .await;
            }
            glib::timeout_future(FUNDIDO).await;
            // `morgan nightlight` ya salió solo y systemd borró la unidad (`--collect`): parar
            // una que no existe da error, y antes eso dejaba la tarjeta en «Encendida».
            if i.orden.get() == orden
                && let Err(e) = comando::salida(&["systemctl", "--user", "stop", UNIDAD]).await
                && unidad_activa().await
            {
                return Err(e);
            }
            if i.orden.get() == orden {
                let _ = comando::salida(&["systemctl", "--user", "stop", UNIDAD_VIEJA]).await;
            }
        }
        // Un pedido posterior ya puso (o va a poner) su estado.
        if i.orden.get() != orden {
            return Ok(());
        }
        let cambio = i.prendida.replace(si) != si;
        if cambio {
            self.avisar_oyentes();
        }
        if si || cambio {
            i.osd.mostrar(&aviso(si, temperatura));
        }
        Ok(())
    }

    pub fn lanzar(&self, si: bool) {
        let yo = self.clone();
        glib::MainContext::default().spawn_local(async move {
            if let Err(e) = yo.poner(si).await {
                eprintln!("morgan: luz nocturna: {e}");
            }
        });
    }

    pub fn aplicar_config(&self, c: &config::Luz, coordenadas: Option<(f64, f64)>) {
        // El menú lo llama con cualquier cambio de la config: si `[nightlight]` y la ciudad no
        // cambiaron, nada.
        let antes = self.inner.config.replace(c.clone());
        let lugar = self.inner.coordenadas.replace(coordenadas) != coordenadas;
        if antes == *c && !lugar {
            return;
        }
        if antes.temperatura != c.temperatura && self.prendida() {
            self.lanzar(true);
        }
        let horario = |c: &config::Luz| (c.horario, c.sol, c.prender.clone(), c.apagar.clone());
        if horario(&antes) != horario(c) || (lugar && c.horario && c.sol) {
            self.inner.estado.set(None);
            self.armar();
        }
        self.avisar_oyentes();
    }

    fn armar(&self) {
        let i = &self.inner;
        i.turno.set(i.turno.get() + 1);
        let c = i.config.borrow().clone();
        if !c.horario {
            return;
        }
        let Ok(ahora) = glib::DateTime::now_local() else {
            return;
        };
        let minutos = ahora.hour() as u32 * 60 + ahora.minute() as u32;
        let (prender, apagar) = self.horario(&c, &ahora);
        let (dentro, faltan) = plan(minutos, prender, apagar);
        // Solo al cambiar: lo prendido o apagado a mano no se pisa a cada vuelta.
        if i.estado.replace(Some(dentro)) != Some(dentro) {
            self.lanzar(dentro);
        }
        let segundos = (faltan.min(15) * 60)
            .saturating_sub(ahora.second() as u32)
            .max(1);
        let turno = i.turno.get();
        let yo = self.clone();
        glib::timeout_add_local_once(Duration::from_secs(u64::from(segundos)), move || {
            if yo.inner.turno.get() == turno {
                yo.armar();
            }
        });
    }
}

async fn unidad_activa() -> bool {
    for u in [UNIDAD, UNIDAD_VIEJA] {
        if comando::salida(&["systemctl", "--user", "is-active", "--quiet", u])
            .await
            .is_ok()
        {
            return true;
        }
    }
    false
}

fn es_hyprland() -> bool {
    morgan_ipc::compositor::actual() == morgan_ipc::compositor::Tipo::Hyprland
}

/// Con el entorno de la sesión gráfica, que el gestor de systemd no tiene por qué tener. En
/// Hyprland, `hyprsunset`; en los demás, `morgan nightlight` (`gama.rs`, por
/// `wlr-gamma-control`).
async fn prender(temperatura: u32) -> Result<(), String> {
    let t = temperatura.to_string();
    let activa = unidad_activa().await;
    if activa && es_hyprland() {
        return comando::salida(&["hyprctl", "hyprsunset", "temperature", &t])
            .await
            .map(drop);
    }
    if activa {
        // La gama es de un solo dueño: el de antes sale sin fundido y entra el nuevo.
        let _ = comando::salida(&["systemctl", "--user", "kill", "--signal=SIGKILL", UNIDAD]).await;
        let _ = comando::salida(&["systemctl", "--user", "stop", UNIDAD]).await;
    }
    let unidad = format!("--unit={UNIDAD}");
    let morgan = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "morgan".into());
    let mut args = vec![
        "systemd-run",
        "--user",
        "--quiet",
        "--collect",
        &unidad,
        "-E",
        "WAYLAND_DISPLAY",
    ];
    if es_hyprland() {
        args.extend([
            "-E",
            "HYPRLAND_INSTANCE_SIGNATURE",
            "--",
            "hyprsunset",
            "-t",
            &t,
        ]);
    } else {
        args.extend(["--", &morgan, "nightlight", &t]);
    }
    comando::salida(&args).await.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ventana_que_cruza_la_medianoche() {
        let (p, a) = (20 * 60, 7 * 60);
        assert_eq!(plan(19 * 60, p, a), (false, 60));
        assert_eq!(plan(20 * 60, p, a), (true, 11 * 60));
        assert_eq!(plan(23 * 60 + 30, p, a), (true, 7 * 60 + 30));
        assert_eq!(plan(3 * 60, p, a), (true, 4 * 60));
        assert_eq!(plan(7 * 60, p, a), (false, 13 * 60));
    }

    #[test]
    fn horario_del_sol_o_las_horas_fijas() {
        let mut c = config::Luz {
            horario: true,
            ..Default::default()
        };
        let madrid = Some((40.417583, -3.739399));
        // Se prende con la puesta (17:48) y se apaga con la salida (08:22), ±2 min.
        let (p, a) = horario_de_hoy(&c, madrid, (2026, 12, 5), 60);
        assert!(p.abs_diff(17 * 60 + 48) <= 2 && a.abs_diff(8 * 60 + 22) <= 2, "{p} {a}");
        // Sin ciudad, sin sol pedido o en la noche polar: las horas fijas.
        let fijas = (20 * 60, 7 * 60);
        assert_eq!(horario_de_hoy(&c, None, (2026, 12, 5), 60), fijas);
        assert_eq!(horario_de_hoy(&c, Some((69.65, 18.94)), (2026, 12, 5), 60), fijas);
        c.sol = false;
        assert_eq!(horario_de_hoy(&c, madrid, (2026, 12, 5), 60), fijas);
        assert_eq!(hora(7 * 60 + 2), "07:02");
    }

    #[test]
    fn ventana_del_mismo_dia_y_nunca() {
        assert_eq!(plan(10 * 60, 9 * 60, 17 * 60), (true, 7 * 60));
        assert_eq!(plan(18 * 60, 9 * 60, 17 * 60), (false, 15 * 60));
        assert_eq!(plan(5, 600, 600), (false, 1440));
    }
}
