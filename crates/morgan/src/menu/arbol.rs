//! Lo que el menú marca como activo sale siempre de lo que se lee o de la configuración ya
//! releída, nunca del click.

use std::sync::Arc;

use super::cursores::Muestra;
use crate::config::Config;
use crate::launcher::busqueda::{self, Entrada, Orden};
use crate::sonidos::{MUESTRAS, TemaSonido};
use morgan_idioma as idioma;
use morgan_ipc::bloqueo::{Bloqueo, Escritura, Verificar};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Categoria {
    Apariencia,
    Shell,
    Compositor,
    Atajos,
    Pantalla,
    Notificaciones,
    Sonido,
    Aplicaciones,
    Sistema,
}

impl Categoria {
    pub const TODAS: [Categoria; 9] = [
        Categoria::Apariencia,
        Categoria::Shell,
        Categoria::Compositor,
        Categoria::Atajos,
        Categoria::Pantalla,
        Categoria::Notificaciones,
        Categoria::Sonido,
        Categoria::Aplicaciones,
        Categoria::Sistema,
    ];

    pub fn titulo(self) -> &'static str {
        match self {
            Categoria::Apariencia => tr!("Apariencia"),
            Categoria::Shell => tr!("Shell"),
            Categoria::Compositor => tr!("Compositor"),
            Categoria::Atajos => tr!("Atajos"),
            Categoria::Aplicaciones => tr!("Aplicaciones"),
            Categoria::Sistema => tr!("Sistema"),
            Categoria::Sonido => tr!("Sonido"),
            Categoria::Pantalla => tr!("Pantalla y energía"),
            Categoria::Notificaciones => tr!("Notificaciones"),
        }
    }

    pub fn glifo(self) -> char {
        let c = match self {
            Categoria::Apariencia => 0xF03D8,
            Categoria::Shell => 0xF062E,
            Categoria::Compositor => 0xF05B2,
            Categoria::Atajos => 0xF030C,
            Categoria::Aplicaciones => 0xF003B,
            Categoria::Sistema => 0xF02FD,
            Categoria::Sonido => 0xF057E,
            Categoria::Pantalla => 0xF0379,
            Categoria::Notificaciones => 0xF009A,
        };
        char::from_u32(c).unwrap_or('?')
    }

    pub fn secciones(self) -> &'static [&'static str] {
        match self {
            Categoria::Apariencia => &[
                tr_const!("Tema y colores"),
                tr_const!("Fondos"),
                tr_const!("Fuentes"),
                tr_const!("Íconos y cursor"),
                tr_const!("Animaciones"),
                tr_const!("Sombras"),
                tr_const!("Desenfoque"),
            ],
            Categoria::Shell => &[
                tr_const!("Superficies"),
                tr_const!("Dock"),
                tr_const!("Clima y calendario"),
                tr_const!("Pantalla de bloqueo"),
            ],
            Categoria::Compositor => &[
                tr_const!("Ventanas"),
                tr_const!("Distribución"),
                tr_const!("Grupos"),
                tr_const!("Foco y cursor"),
                tr_const!("Teclado"),
                tr_const!("Mouse y touchpad"),
                tr_const!("Reglas por app"),
            ],
            Categoria::Atajos => super::atajos::secciones(),
            Categoria::Aplicaciones => &[
                tr_const!("Predeterminadas"),
                tr_const!("Autoarranque"),
                tr_const!("Capturas de pantalla"),
            ],
            // Snapshots, solo con snapper instalado.
            Categoria::Sistema if super::sistema::hay_snapper() => &[
                tr_const!("Equipo"),
                tr_const!("Idioma y región"),
                tr_const!("Fecha y hora"),
                tr_const!("Snapshots"),
                tr_const!("Privacidad"),
            ],
            Categoria::Sistema => &[
                tr_const!("Equipo"),
                tr_const!("Idioma y región"),
                tr_const!("Fecha y hora"),
                tr_const!("Privacidad"),
            ],
            Categoria::Sonido => &[
                tr_const!("Volumen"),
                tr_const!("Salidas"),
                tr_const!("Tema"),
                tr_const!("Sonidos del sistema"),
            ],
            Categoria::Pantalla => &[
                tr_const!("Monitores"),
                tr_const!("Luz nocturna"),
                tr_const!("Inactividad"),
            ],
            Categoria::Notificaciones => &[
                tr_const!("Generales"),
                tr_const!("Modo juego"),
                tr_const!("Por app"),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Que {
    Aplicar(Vec<String>),
    /// El modo de color de todo el shell (`true`, oscuro): pasa al tema par del otro modo.
    Modo(bool),
    Fondos,
    Ubicacion,
    Calendario,
    Carpetas(std::path::PathBuf),
    Config(Cambio),
    Apariencia(crate::apariencia::Cambio),
    Compositor(String, Option<super::compositor::Valor>),
    Predeterminada(String, Vec<String>),
    Autoarranque(String, bool),
    BorrarRecientes,
    /// El dock vuelve al orden de siempre.
    RestaurarDock,
    ElegirTemaSonido(String, String),
    Sonar(String),
    GrabarTecla(String),
    Monitor(String, super::monitores::Campo),
    Hora(super::hora::Cambio),
    Region(super::region::Cambio),
    MantenerMonitores,
    VolverMonitores,
}

impl Que {
    /// La acción de un [`Control::Texto`] con lo escrito.
    pub fn con_texto(&self, t: &str) -> Que {
        match self {
            Que::Monitor(s, super::monitores::Campo::Apodo(_)) => {
                Que::Monitor(s.clone(), super::monitores::Campo::Apodo(t.to_owned()))
            }
            Que::Config(Cambio::NuevoPropio { modo, app, .. }) if app.is_empty() => {
                Que::Config(Cambio::NuevoPropio {
                    modo: *modo,
                    app: String::new(),
                    comando: t.to_owned(),
                })
            }
            Que::Config(Cambio::NuevoModo(_)) => Que::Config(Cambio::NuevoModo(t.to_owned())),
            Que::Hora(super::hora::Cambio::Fecha(_)) => {
                Que::Hora(super::hora::Cambio::Fecha(t.to_owned()))
            }
            Que::Hora(super::hora::Cambio::Reloj(_)) => {
                Que::Hora(super::hora::Cambio::Reloj(t.to_owned()))
            }
            otro => otro.clone(),
        }
    }
}

/// Dónde va el dock: abajo, integrado a la barra o en ninguna parte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LugarDock {
    Abajo,
    Barra,
    Apagado,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cambio {
    Opacidad(f64),
    Idioma(String),
    Esquina(bool),
    DockLugar(LugarDock),
    DockPorEspacio(bool),
    DockCajon(bool),
    DockOcultar(bool),
    DockUsadas(usize),
    Bloqueo(CambioBloqueo),
    Retencion(u32),
    ModoApp(String, ModoApp),
    SonidoNotificaciones(bool),
    Paso(u32),
    Amplificar(bool),
    OcultarSalida(String, bool),
    SonidoSistema(SonidoSistema, bool),
    Temperatura(u32),
    Horario(bool),
    Animacion(String),
    Velocidad(String),
    Sombra(String),
    Ubicacion(crate::config::Clima),
    CarpetaFondos(String),
    RotarFondos(u32),
    PrenderLuz(String),
    SolLuz(bool),
    ApagarLuz(String),
    MatugenTipo(String),
    MatugenModo(String),
    MatugenContraste(f64),
    Capturas(crate::config::Capturas),
    /// De una vez: reasignar una tecla de otro bind de morgan lo deja sin ella.
    Teclas(Vec<(String, String)>),
    Multimedia(bool),
    /// Una regla por app, por su lugar en la lista.
    Regla(usize, super::reglas::Campo),
    NuevaRegla(String),
    QuitarRegla(usize),
    /// Un atajo propio, por su lugar en la lista.
    Propio(Donde, CampoPropio),
    /// Una app (id del `.desktop`) o un comando.
    NuevoPropio {
        /// `None`: suelto; `Some(m)`: adentro del modo `m`.
        modo: Option<usize>,
        app: String,
        comando: String,
    },
    QuitarPropio(Donde),
    NuevoModo(String),
    /// Si sale solo después de cada atajo.
    ModoUnaVez(usize, bool),
    QuitarModo(usize),
    Resumen(bool),
    Apagar(u32),
    Bloquear(u32),
    Suspender(u32),
    Fundido(bool),
}

/// Dónde está un atajo propio: suelto o adentro de un modo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Donde {
    Suelto(usize),
    EnModo(usize, usize),
}

impl Donde {
    fn lista(
        self,
        a: &mut crate::config::Atajos,
    ) -> Option<(&mut Vec<crate::config::AtajoPropio>, usize)> {
        match self {
            Donde::Suelto(n) => Some((&mut a.propios, n)),
            Donde::EnModo(m, n) => Some((&mut a.modos.get_mut(m)?.binds, n)),
        }
    }

    /// Para `Atajos::tecla_mut`.
    pub fn id(self) -> String {
        match self {
            Donde::Suelto(n) => format!("{}{n}", crate::config::PROPIO),
            Donde::EnModo(m, n) => format!("{}{m}:{n}", crate::config::MODO),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CampoPropio {
    NuevaVentana(bool),
    Cuando(crate::config::Cuando),
    Repetir(bool),
    Bloqueada(bool),
    SinConsumir(bool),
}

impl CampoPropio {
    fn aplicar(self, p: &mut crate::config::AtajoPropio) {
        match self {
            CampoPropio::NuevaVentana(v) => p.new_window = v,
            CampoPropio::Cuando(v) => {
                p.when = v;
                // Hyprland no acepta repetir con soltar ni con mantener.
                if v != crate::config::Cuando::Press {
                    p.repeat = false;
                }
            }
            CampoPropio::Repetir(v) => p.repeat = v,
            CampoPropio::Bloqueada(v) => p.locked = v,
            CampoPropio::SinConsumir(v) => p.non_consuming = v,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CambioBloqueo {
    Escritura(Escritura),
    Chispa(bool),
    Verificar(Verificar),
    Sacudida(bool),
    Rojo(bool),
    Reaccion(bool),
    Destello(bool),
}

impl CambioBloqueo {
    fn aplicar(self, b: &mut Bloqueo) {
        match self {
            CambioBloqueo::Escritura(v) => b.escritura = v,
            CambioBloqueo::Chispa(v) => b.chispa = v,
            CambioBloqueo::Verificar(v) => b.verificar = v,
            CambioBloqueo::Sacudida(v) => b.sacudida = v,
            CambioBloqueo::Rojo(v) => b.rojo = v,
            CambioBloqueo::Reaccion(v) => b.reaccion = v,
            CambioBloqueo::Destello(v) => b.destello = v,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SonidoSistema {
    Volumen,
    Dispositivos,
    Red,
    Bloqueo,
    Grabacion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoApp {
    Normal,
    SinSonido,
    UnaSola,
    Silenciada,
}

impl Cambio {
    pub fn aplicar(&self, c: &mut Config) {
        match self {
            Cambio::Opacidad(v) => c.shell.opacidad = *v,
            Cambio::Idioma(v) => c.shell.idioma = v.clone(),
            Cambio::Esquina(v) => c.shell.esquina = *v,
            Cambio::DockLugar(l) => {
                c.dock.mostrar = *l != LugarDock::Apagado;
                c.dock.en_barra = *l == LugarDock::Barra;
            }
            Cambio::DockPorEspacio(v) => c.dock.por_espacio = *v,
            Cambio::DockCajon(v) => c.dock.cajon = *v,
            Cambio::DockOcultar(v) => c.dock.ocultar = *v,
            Cambio::DockUsadas(v) => c.dock.usadas = *v,
            Cambio::Bloqueo(b) => b.aplicar(&mut c.bloqueo),
            Cambio::Retencion(d) => c.notificaciones.retencion_dias = *d,
            Cambio::Resumen(v) => c.juego.resumen = *v,
            Cambio::Apagar(m) => c.idle.apagar = *m,
            Cambio::Bloquear(m) => c.idle.bloquear = *m,
            Cambio::Suspender(m) => c.idle.suspender = *m,
            Cambio::Fundido(v) => c.idle.fundido = *v,
            Cambio::SonidoNotificaciones(v) => c.notificaciones.sonido = *v,
            Cambio::Paso(p) => c.sonido.paso = *p,
            Cambio::Amplificar(v) => c.sonido.amplificar = *v,
            Cambio::OcultarSalida(nombre, ocultar) => {
                let o = &mut c.sonido.ocultas;
                o.retain(|s| s != nombre);
                if *ocultar {
                    o.push(nombre.clone());
                }
            }
            Cambio::SonidoSistema(q, v) => {
                let s = &mut c.sonido;
                *match q {
                    SonidoSistema::Volumen => &mut s.al_cambiar_volumen,
                    SonidoSistema::Dispositivos => &mut s.dispositivos,
                    SonidoSistema::Red => &mut s.red,
                    SonidoSistema::Bloqueo => &mut s.bloqueo,
                    SonidoSistema::Grabacion => &mut s.grabacion,
                } = *v;
            }
            Cambio::Temperatura(k) => c.luz.temperatura = *k,
            Cambio::Animacion(id) => c.apariencia.animacion = id.clone(),
            Cambio::Velocidad(id) => c.apariencia.velocidad = id.clone(),
            Cambio::Sombra(id) => c.apariencia.sombra = id.clone(),
            Cambio::Ubicacion(u) => c.clima = u.clone(),
            Cambio::CarpetaFondos(r) => c.fondos.carpeta = r.clone(),
            Cambio::RotarFondos(h) => c.fondos.rotar = *h,
            Cambio::Horario(v) => c.luz.horario = *v,
            Cambio::PrenderLuz(h) => c.luz.prender = h.clone(),
            Cambio::SolLuz(v) => c.luz.sol = *v,
            Cambio::ApagarLuz(h) => c.luz.apagar = h.clone(),
            Cambio::MatugenTipo(t) => c.matugen.tipo = t.clone(),
            Cambio::MatugenModo(m) => c.matugen.modo = m.clone(),
            Cambio::MatugenContraste(v) => c.matugen.contraste = *v,
            Cambio::Capturas(v) => c.capturas = v.clone(),
            Cambio::Teclas(v) => {
                for (id, tecla) in v {
                    if let Some(t) = c.atajos.tecla_mut(id) {
                        *t = tecla.clone();
                    }
                }
            }
            Cambio::Multimedia(v) => c.atajos.multimedia = *v,
            Cambio::Regla(n, campo) => {
                if let Some(r) = c.reglas.get_mut(*n) {
                    campo.aplicar(r);
                }
            }
            Cambio::NuevaRegla(app) => {
                if !c.reglas.iter().any(|r| &r.app == app) {
                    c.reglas.push(crate::config::ReglaApp {
                        app: app.clone(),
                        ..Default::default()
                    });
                }
            }
            Cambio::QuitarRegla(n) => {
                if *n < c.reglas.len() {
                    c.reglas.remove(*n);
                }
            }
            Cambio::Propio(donde, campo) => {
                if let Some((v, n)) = donde.lista(&mut c.atajos)
                    && let Some(p) = v.get_mut(n)
                {
                    campo.aplicar(p);
                }
            }
            Cambio::NuevoPropio { modo, app, comando } => {
                let lista = match modo {
                    None => Some(&mut c.atajos.propios),
                    Some(m) => c.atajos.modos.get_mut(*m).map(|m| &mut m.binds),
                };
                if let Some(v) = lista
                    && (!app.is_empty() || !comando.trim().is_empty())
                {
                    v.push(crate::config::AtajoPropio {
                        app: app.clone(),
                        command: comando.trim().to_owned(),
                        ..Default::default()
                    });
                }
            }
            Cambio::NuevoModo(nombre) => {
                if !nombre.trim().is_empty() {
                    c.atajos.modos.push(crate::config::Modo {
                        name: nombre.trim().to_owned(),
                        ..Default::default()
                    });
                }
            }
            Cambio::ModoUnaVez(m, v) => {
                if let Some(m) = c.atajos.modos.get_mut(*m) {
                    m.once = *v;
                }
            }
            Cambio::QuitarModo(m) => {
                if *m < c.atajos.modos.len() {
                    c.atajos.modos.remove(*m);
                }
            }
            Cambio::QuitarPropio(donde) => {
                if let Some((v, n)) = donde.lista(&mut c.atajos)
                    && n < v.len()
                {
                    v.remove(n);
                }
            }
            Cambio::ModoApp(app, modo) => {
                let n = &mut c.notificaciones;
                n.silenciadas.retain(|a| !a.eq_ignore_ascii_case(app));
                n.sin_sonido.retain(|a| !a.eq_ignore_ascii_case(app));
                n.una_sola.retain(|a| !a.eq_ignore_ascii_case(app));
                match modo {
                    ModoApp::Normal => {}
                    ModoApp::SinSonido => n.sin_sonido.push(app.clone()),
                    ModoApp::UnaSola => n.una_sola.push(app.clone()),
                    ModoApp::Silenciada => n.silenciadas.push(app.clone()),
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Opcion {
    pub titulo: String,
    pub sub: String,
    pub activa: bool,
    pub que: Que,
    pub fuente: Option<String>,
    pub cursor: Option<Arc<[Muestra]>>,
    /// Texto corto a la derecha, atenuado; solo lo dibuja el desplegable, que no muestra `sub`.
    pub nota: String,
}

pub fn opcion(titulo: &str, sub: &str, que: Que) -> Opcion {
    Opcion {
        titulo: titulo.into(),
        sub: sub.into(),
        activa: false,
        que,
        fuente: None,
        cursor: None,
        nota: String::new(),
    }
}

impl Opcion {
    pub fn activa(mut self, v: bool) -> Self {
        self.activa = v;
        self
    }

    pub fn nota(mut self, n: &str) -> Self {
        self.nota = n.into();
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    Casilla {
        activa: bool,
        que: Que,
    },
    Lista(Vec<Opcion>),
    Boton(Que),
    /// El primer toque pide confirmar, el segundo lo hace.
    Confirmar(Que),
    /// El toque abre la caja del buscador debajo de la fila; Enter guarda lo escrito con
    /// [`Que::con_texto`], Escape lo deja.
    Texto {
        valor: String,
        pista: String,
        que: Que,
    },
    Nada,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fila {
    Ajuste {
        titulo: String,
        sub: String,
        control: Control,
        nota: String,
    },
    Galeria {
        titulo: Option<String>,
        opciones: Vec<Opcion>,
    },
    /// Los monitores a escala, para ubicarlos arrastrándolos.
    Disposicion(Vec<super::monitores::Pantalla>),
}

pub fn ajuste(titulo: &str, sub: &str, control: Control) -> Fila {
    Fila::Ajuste {
        titulo: titulo.into(),
        sub: sub.into(),
        control,
        nota: String::new(),
    }
}

/// Lo que en este compositor no se puede cambiar desde morgan: a la vista, sin control y con el
/// porqué (nunca escondido).
pub fn solo_hyprland(compositor: &str) -> Fila {
    let sub = if compositor.is_empty() {
        tr!("en este compositor se cambia desde su propia config").to_owned()
    } else {
        trf!("en {} se cambia desde su propia config", compositor)
    };
    ajuste(tr!("Solo con Hyprland"), &sub, Control::Nada)
}

/// Cada sección de la página con la fila de [`solo_hyprland`].
pub fn pagina_solo_hyprland(cat: Categoria, compositor: &str) -> Vec<Seccion> {
    armar(
        cat,
        cat.secciones().iter().map(|_| vec![solo_hyprland(compositor)]).collect(),
    )
}

pub fn con_nota(fila: Fila, texto: &str) -> Fila {
    match fila {
        Fila::Ajuste {
            titulo,
            sub,
            control,
            ..
        } => Fila::Ajuste {
            titulo,
            sub,
            control,
            nota: texto.into(),
        },
        otra => otra,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Seccion {
    pub titulo: &'static str,
    pub filas: Vec<Fila>,
}

pub fn armar(cat: Categoria, filas: Vec<Vec<Fila>>) -> Vec<Seccion> {
    debug_assert_eq!(cat.secciones().len(), filas.len());
    cat.secciones()
        .iter()
        .zip(filas)
        .map(|(t, filas)| Seccion {
            titulo: idioma::t(t),
            filas,
        })
        .collect()
}

pub fn pagina_fija(cat: Categoria, c: &Config, apps_historial: &[String]) -> Option<Vec<Seccion>> {
    let filas = match cat {
        Categoria::Apariencia
        | Categoria::Compositor
        | Categoria::Atajos
        | Categoria::Aplicaciones
        | Categoria::Sonido
        | Categoria::Sistema => return None,
        Categoria::Shell => vec![
            vec![
                ajuste(
                    tr!("Esquina activa"),
                    tr!("el mouse en la esquina superior izquierda abre la vista de ventanas"),
                    Control::Casilla {
                        activa: c.shell.esquina,
                        que: Que::Config(Cambio::Esquina(!c.shell.esquina)),
                    },
                ),
            ],
            filas_dock(c),
            vec![
                ajuste(
                    tr!("Clima"),
                    &if c.clima.latitud.is_some() && !c.clima.lugar.is_empty() {
                        trf!("el pronóstico del calendario · {}", c.clima.lugar)
                    } else {
                        tr!("sin ubicación · el calendario no muestra el pronóstico").into()
                    },
                    Control::Boton(Que::Ubicacion),
                ),
                ajuste(
                    tr!("Calendario"),
                    &match crate::agenda::resumen_calendarios() {
                        Some(r) => trf!("los eventos del calendario · {}", r),
                        None => {
                            tr!("sin calendario · los eventos de Google, Outlook o cualquier iCal")
                                .into()
                        }
                    },
                    Control::Boton(Que::Calendario),
                ),
            ],
            bloqueo(&c.bloqueo),
        ],
        Categoria::Notificaciones => vec![
            vec![
                ajuste(
                    tr!("Retención del historial"),
                    &dias(c.notificaciones.retencion_dias),
                    Control::Lista(
                        RETENCIONES
                            .iter()
                            .map(|&d| {
                                opcion(&dias(d), "", Que::Config(Cambio::Retencion(d)))
                                    .activa(d == c.notificaciones.retencion_dias)
                            })
                            .collect(),
                    ),
                ),
                ajuste(
                    tr!("Sonido al llegar"),
                    tr!("el de mensaje nuevo del tema de sonidos; las críticas, el de advertencia"),
                    Control::Casilla {
                        activa: c.notificaciones.sonido,
                        que: Que::Config(Cambio::SonidoNotificaciones(!c.notificaciones.sonido)),
                    },
                ),
            ],
            juego(c),
            por_app(apps_historial, c),
        ],
        // Los monitores salen de Hyprland: los pone `lectura::monitores`.
        Categoria::Pantalla => vec![
            Vec::new(),
            luz(c),
            vec![
                ajuste(
                    tr!("Apagar pantallas"),
                    &trf!("sin actividad · {}", minutos(c.idle.apagar)),
                    Control::Lista(opciones_idle(c.idle.apagar, Cambio::Apagar)),
                ),
                ajuste(
                    tr!("Bloquear"),
                    &trf!("sin actividad · {}", minutos(c.idle.bloquear)),
                    Control::Lista(opciones_idle(c.idle.bloquear, Cambio::Bloquear)),
                ),
                ajuste(
                    tr!("Suspender"),
                    &trf!("sin actividad · {}", minutos(c.idle.suspender)),
                    Control::Lista(
                        [0, 30, 60, 120]
                            .iter()
                            .map(|&m| {
                                opcion(&minutos(m), "", Que::Config(Cambio::Suspender(m)))
                                    .activa(m == c.idle.suspender)
                            })
                            .collect(),
                    ),
                ),
                ajuste(
                    tr!("Fundido antes"),
                    tr!("la pantalla se oscurece 2 s antes de apagarse o bloquearse; una tecla lo cancela"),
                    Control::Casilla {
                        activa: c.idle.fundido,
                        que: Que::Config(Cambio::Fundido(!c.idle.fundido)),
                    },
                ),
            ],
        ],
    };
    Some(armar(cat, filas))
}

/// El modo juego es automático: lo único que se elige es qué pasa con lo que llegó mientras.
fn juego(c: &Config) -> Vec<Fila> {
    let r = c.juego.resumen;
    vec![ajuste(
        tr!("Resumen al volver"),
        tr!("al salir del juego, un solo aviso con lo que llegó mientras tanto"),
        Control::Casilla {
            activa: r,
            que: Que::Config(Cambio::Resumen(!r)),
        },
    )]
}

pub type MuestrasCursor = std::collections::HashMap<String, Arc<[Muestra]>>;

#[derive(Debug, Default)]
pub struct Lecturas {
    pub temas: Vec<morgan_temas::Tema>,
    pub tema_activo: String,
    pub carpeta: std::path::PathBuf,
    pub carpeta_vista: String,
    pub duracion: String,
    pub fuente_sistema: String,
    pub fuentes_sistema: Vec<(String, String)>,
    pub fuente_terminal: String,
    pub fuentes_terminal: Vec<(String, String)>,
    pub iconos: Vec<String>,
    pub icono: String,
    pub cursores: Vec<String>,
    pub cursor: (String, u32),
    pub muestras_cursor: MuestrasCursor,
}

fn aplicar(args: &[&str]) -> Que {
    Que::Aplicar(args.iter().map(|a| (*a).to_owned()).collect())
}

/// El modo de lo que se ve: el del tema curado activo, o el de la configuración si el activo es
/// Matugen (que se genera en el modo que se le pide) o no se conoce.
fn modo_vigente(l: &Lecturas, c: &Config) -> bool {
    match l.temas.iter().find(|t| t.nombre == l.tema_activo) {
        Some(t) if t.nombre != morgan_temas::MATUGEN => t.oscuro,
        _ => c.matugen.modo != "light",
    }
}

/// La opacidad del fondo de las superficies del shell y, en Umbriel, de las ventanas
/// (`morgan-base.toml`). En un tema claro el shell vela menos (`tema::opacidad_efectiva`): se
/// dice cuánto, porque es otro número que el elegido.
fn opacidad(c: &Config, oscuro: bool, umbriel: bool) -> Fila {
    let o = c.shell.opacidad;
    let mut sub = if umbriel {
        trf!("fondo del shell y de las ventanas · {}", porcentaje(o))
    } else {
        trf!("fondo de las superficies · {}", porcentaje(o))
    };
    let claro = crate::tema::opacidad_clara(o);
    if !oscuro && (claro - o).abs() > 0.001 {
        sub = trf!("{} · con un tema claro, {}", sub, porcentaje(claro));
    }
    ajuste(
        tr!("Opacidad"),
        &sub,
        Control::Lista(
            OPACIDADES
                .iter()
                .map(|&v| opcion(&porcentaje(v), "", Que::Config(Cambio::Opacidad(v))).activa((v - o).abs() < 0.001))
                .collect(),
        ),
    )
}

/// El desenfoque lo lee el compositor (`lectura::desenfoque`).
pub fn apariencia(l: &Lecturas, c: &Config, desenfoque: Vec<Fila>) -> Vec<Seccion> {
    let oscuro = modo_vigente(l, c);
    // Los curados son de un solo modo; Matugen sirve en los dos, porque se genera en el modo
    // elegido.
    let temas = l
        .temas
        .iter()
        .filter(|t| t.nombre == morgan_temas::MATUGEN || t.oscuro == oscuro)
        .map(|t| {
            let n = &t.nombre;
            let sub = if n == "matugen" {
                tr!("generado del fondo")
            } else {
                tr!("curado")
            };
            opcion(
                &bonito(n),
                sub,
                aplicar(&["morganctl", "theme", "apply", n]),
            )
            .activa(*n == l.tema_activo)
        })
        .collect();
    let modo = ajuste(
        tr!("Modo"),
        &trf!(
            "{} · pasa al tema par del otro modo, o a Matugen si el actual no tiene",
            if oscuro { tr!("oscuro") } else { tr!("claro") }
        ),
        Control::Lista(
            [(true, tr!("Oscuro")), (false, tr!("Claro"))]
                .into_iter()
                .map(|(v, t)| opcion(t, "", Que::Modo(v)).activa(v == oscuro))
                .collect(),
        ),
    );

    let duracion = DURACIONES
        .iter()
        .find(|(v, _)| *v == l.duracion)
        .map_or(l.duracion.as_str(), |(_, t)| idioma::t(t));
    let fondos = vec![
        ajuste(
            tr!("Selector"),
            tr!("elegir entre los fondos de la carpeta · recalcula los colores"),
            Control::Boton(Que::Fondos),
        ),
        con_nota(
            ajuste(
                tr!("Carpeta"),
                &l.carpeta_vista,
                Control::Boton(Que::Carpetas(l.carpeta.clone())),
            ),
            tr!("con miles de imágenes, la primera vez las miniaturas aparecen de a poco"),
        ),
        ajuste(
            tr!("Cambio automático"),
            &trf!("cada cuánto cambia solo · {}", duracion.to_lowercase()),
            Control::Lista(
                DURACIONES
                    .iter()
                    .map(|(v, t)| {
                        let horas = v.parse().unwrap_or(0);
                        opcion(idioma::t(t), "", Que::Config(Cambio::RotarFondos(horas)))
                            .activa(*v == l.duracion)
                    })
                    .collect(),
            ),
        ),
    ];

    use crate::apariencia::{Ambito, Cambio as Ap};
    let fuentes =
        |ambito: Ambito, activa: &str, lista: &[(String, String)], titulo: &str| Fila::Galeria {
            titulo: Some(titulo.into()),
            opciones: lista
                .iter()
                .map(|(f, sub)| {
                    let que = Que::Apariencia(Ap::Fuente(ambito, f.clone()));
                    let mut o = opcion(f, sub, que).activa(f == activa);
                    o.fuente = Some(f.clone());
                    o
                })
                .collect(),
        };

    let iconos: Vec<Opcion> = l
        .iconos
        .iter()
        .map(|n| {
            let sub = if crate::apariencia::iconos::tiene_variantes(n) {
                tr!("sigue el color del tema")
            } else {
                tr!("sin variantes de color")
            };
            opcion(&bonito(n), sub, Que::Apariencia(Ap::Iconos(n.clone()))).activa(*n == l.icono)
        })
        .collect();
    let (cursor, tamano) = (&l.cursor.0, l.cursor.1);
    let mut cursores: Vec<Opcion> = l
        .cursores
        .iter()
        .map(|n| {
            opcion(
                &bonito(n),
                n,
                Que::Apariencia(Ap::Cursor(n.clone(), tamano)),
            )
            .activa(n == cursor)
        })
        .collect();
    for (o, n) in cursores.iter_mut().zip(&l.cursores) {
        o.cursor = l.muestras_cursor.get(n).filter(|m| !m.is_empty()).cloned();
    }
    // Lo puesto que ya no existe se marca como el default, que es lo que vale.
    let animacion = crate::animaciones::por_id(&c.apariencia.animacion).id;
    let animaciones = crate::animaciones::COMPOSICIONES
        .iter()
        .map(|a| {
            opcion(
                idioma::t(a.nombre),
                idioma::t(a.descripcion),
                Que::Config(Cambio::Animacion(a.id.into())),
            )
            .activa(a.id == animacion)
        })
        .collect();
    let velocidad = crate::animaciones::velocidad(&c.apariencia.velocidad).id;
    let velocidades = crate::animaciones::VELOCIDADES
        .iter()
        .map(|v| {
            opcion(
                idioma::t(v.nombre),
                idioma::t(v.descripcion),
                Que::Config(Cambio::Velocidad(v.id.into())),
            )
            .activa(v.id == velocidad)
        })
        .collect();
    let sombras_ = crate::hypr_cfg::SOMBRAS;
    let sombra = sombras_
        .iter()
        .find(|s| s.0 == c.apariencia.sombra)
        .map_or(sombras_[0].0, |s| s.0);
    let sombras = sombras_
        .iter()
        .map(|(id, nombre, desc, _)| {
            opcion(
                idioma::t(nombre),
                idioma::t(desc),
                Que::Config(Cambio::Sombra((*id).into())),
            )
            .activa(*id == sombra)
        })
        .collect();

    let galeria = |opciones| Fila::Galeria {
        titulo: None,
        opciones,
    };
    armar(
        Categoria::Apariencia,
        vec![
            [modo, opacidad(c, oscuro, morgan_ipc::compositor::actual() == morgan_ipc::compositor::Tipo::Umbriel)]
                .into_iter()
                .chain([galeria(temas)])
                .chain(matugen(c))
                .collect(),
            fondos,
            vec![
                fuentes(
                    Ambito::Sistema,
                    &l.fuente_sistema,
                    &l.fuentes_sistema,
                    tr!("Sistema · apps GTK y Qt"),
                ),
                fuentes(
                    Ambito::Terminal,
                    &l.fuente_terminal,
                    &l.fuentes_terminal,
                    tr!("Terminal · kitty"),
                ),
            ],
            vec![
                Fila::Galeria {
                    titulo: Some(tr!("Íconos").into()),
                    opciones: iconos,
                },
                Fila::Galeria {
                    titulo: Some(tr!("Cursor").into()),
                    opciones: cursores,
                },
                tamano_cursor(&l.cursor),
            ],
            vec![
                Fila::Galeria {
                    titulo: Some(tr!("Estilo").into()),
                    opciones: animaciones,
                },
                Fila::Galeria {
                    titulo: Some(tr!("Velocidad").into()),
                    opciones: velocidades,
                },
            ],
            vec![galeria(sombras)],
            desenfoque,
        ],
    )
}

fn tamano_cursor((tema, tamano): &(String, u32)) -> Fila {
    let tamano = *tamano;
    ajuste(
        tr!("Tamaño del cursor"),
        &if tamano > 0 {
            trf!("{} px", tamano)
        } else {
            String::new()
        },
        Control::Lista(
            [16, 20, 24, 32, 40, 48]
                .iter()
                .map(|&t| {
                    opcion(
                        &trf!("{} px", t),
                        "",
                        Que::Apariencia(crate::apariencia::Cambio::Cursor(tema.clone(), t)),
                    )
                    .activa(t == tamano)
                })
                .collect(),
        ),
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    pub categoria: Categoria,
    pub seccion: usize,
    pub fila: Option<usize>,
    pub titulo: String,
    pub donde: String,
}

pub fn buscar(paginas: &[(Categoria, &[Seccion])], consulta: &str) -> Vec<Resultado> {
    let mut resultados = Vec::new();
    let mut entradas = Vec::new();
    for (cat, secciones) in paginas {
        for (si, s) in secciones.iter().enumerate() {
            let donde = format!("{} › {}", cat.titulo(), s.titulo);
            let mut sumar = |titulo: &str, campos: &[&str], fila: Option<usize>| {
                entradas.push(Entrada::new("", titulo, campos));
                resultados.push(Resultado {
                    categoria: *cat,
                    seccion: si,
                    fila,
                    titulo: titulo.into(),
                    donde: donde.clone(),
                });
            };
            sumar(s.titulo, &[cat.titulo()], None);
            for (fi, f) in s.filas.iter().enumerate() {
                match f {
                    Fila::Ajuste { titulo, sub, .. } => sumar(titulo, &[sub], Some(fi)),
                    Fila::Galeria { titulo, opciones } => {
                        if let Some(t) = titulo {
                            sumar(t, &[], Some(fi));
                        }
                        for o in opciones {
                            sumar(&o.titulo, &[&o.sub], Some(fi));
                        }
                    }
                    Fila::Disposicion(_) => {}
                }
            }
        }
    }
    busqueda::filtrar(&entradas, consulta, Orden::Original)
        .into_iter()
        .map(|i| resultados[i].clone())
        .collect()
}

/// Con tope en el 70 % de la salida.
pub fn tamano(ancho_salida: i32, alto_salida: i32) -> (i32, i32) {
    let tope = |medida: i32, salida: i32| medida.min(salida * 7 / 10);
    (tope(ANCHO, ancho_salida), tope(ALTO, alto_salida))
}

pub const ANCHO: i32 = 960;
pub const ALTO: i32 = 620;

/// Vale desde el próximo bloqueo: `morgan-lock` lee `[lock]` al arrancar.
fn bloqueo(b: &Bloqueo) -> Vec<Fila> {
    let con = |c: CambioBloqueo| Que::Config(Cambio::Bloqueo(c));
    let casilla = |titulo: &str, sub: &str, activa: bool, c: fn(bool) -> CambioBloqueo| {
        ajuste(
            titulo,
            sub,
            Control::Casilla {
                activa,
                que: con(c(!activa)),
            },
        )
    };
    const ESCRITURAS: [(Escritura, &str, &str); 4] = [
        (
            Escritura::Onda,
            tr_const!("Onda"),
            tr_const!("cada tecla golpea una línea; no muestra el largo"),
        ),
        (
            Escritura::Puntos,
            tr_const!("Puntos"),
            tr_const!("como hyprlock: cada punto crece y la fila se centra"),
        ),
        (
            Escritura::Simbolos,
            tr_const!("Símbolos"),
            tr_const!("cada carácter se revuelve y queda en un glifo"),
        ),
        (
            Escritura::Fijo,
            tr_const!("Fijo"),
            tr_const!("un glifo por carácter, sin animar"),
        ),
    ];
    const VERIFICAR: [(Verificar, &str, &str); 4] = [
        (
            Verificar::Anillo,
            tr_const!("Anillo girando"),
            tr_const!("dos tramos de luz por el borde"),
        ),
        (
            Verificar::Latido,
            tr_const!("Latido"),
            tr_const!("lo tipeado queda latiendo"),
        ),
        (
            Verificar::Ambos,
            tr_const!("Los dos"),
            tr_const!("el giro y el latido"),
        ),
        (
            Verificar::Borde,
            tr_const!("Solo el borde"),
            tr_const!("el borde invertido y el texto"),
        ),
    ];
    fn nombre<T: PartialEq>(l: &[(T, &'static str, &str)], v: T) -> &'static str {
        l.iter().find(|(x, _, _)| *x == v).map_or("", |(_, t, _)| t)
    }
    vec![
        ajuste(
            tr!("Al escribir"),
            &trf!(
                "lo que se ve en el campo · {}",
                idioma::t(nombre(&ESCRITURAS, b.escritura)).to_lowercase()
            ),
            Control::Lista(
                ESCRITURAS
                    .iter()
                    .map(|&(v, t, s)| {
                        opcion(idioma::t(t), idioma::t(s), con(CambioBloqueo::Escritura(v)))
                            .activa(v == b.escritura)
                    })
                    .collect(),
            ),
        ),
        casilla(
            tr!("Chispa sobre el anillo"),
            tr!("cada tecla larga un destello que recorre el borde"),
            b.chispa,
            CambioBloqueo::Chispa,
        ),
        ajuste(
            tr!("Mientras verifica"),
            &trf!(
                "lo que se mueve hasta que responde la contraseña · {}",
                idioma::t(nombre(&VERIFICAR, b.verificar)).to_lowercase()
            ),
            Control::Lista(
                VERIFICAR
                    .iter()
                    .map(|&(v, t, s)| {
                        opcion(idioma::t(t), idioma::t(s), con(CambioBloqueo::Verificar(v)))
                            .activa(v == b.verificar)
                    })
                    .collect(),
            ),
        ),
        casilla(
            tr!("Sacudida al fallar"),
            tr!("el campo va y vuelve tres veces"),
            b.sacudida,
            CambioBloqueo::Sacudida,
        ),
        casilla(
            tr!("Rojo que se apaga"),
            tr!("al fallar, el brillo en rojo arranca fuerte y baja"),
            b.rojo,
            CambioBloqueo::Rojo,
        ),
        casilla(
            tr!("Reacción de lo tipeado"),
            tr!("al fallar, la onda da un golpe rojo, los puntos caen, los símbolos se tachan"),
            b.reaccion,
            CambioBloqueo::Reaccion,
        ),
        casilla(
            tr!("Destello al acertar"),
            tr!("el anillo se completa antes de que la pantalla se vaya"),
            b.destello,
            CambioBloqueo::Destello,
        ),
        ajuste(
            tr!("Probar"),
            tr!("bloquea la sesión con lo elegido; se sale con la contraseña"),
            Control::Boton(aplicar(&["loginctl", "lock-session"])),
        ),
    ]
}

const OPACIDADES: &[f64] = &[0.7, 0.75, 0.8, 0.85, 0.9, 0.95, 1.0];
/// De a tres: la mitad de una fila de 12 para arriba y para abajo.
const USADAS_DOCK: &[usize] = &[6, 9, 12, 15, 18];

/// Shell › Dock: dónde va, y lo de ese lugar.
fn filas_dock(c: &Config) -> Vec<Fila> {
    let lugar = if !c.dock.mostrar {
        LugarDock::Apagado
    } else if c.dock.en_barra {
        LugarDock::Barra
    } else {
        LugarDock::Abajo
    };
    let modalidades = [
        (
            LugarDock::Abajo,
            tr!("Independiente"),
            tr!("las apps más usadas y las abiertas, abajo; nunca sobre un juego"),
        ),
        (
            LugarDock::Barra,
            tr!("Integrado a la barra"),
            tr!("las apps abiertas a la izquierda de la barra y la bandeja a la derecha"),
        ),
        (
            LugarDock::Apagado,
            tr!("Sin dock"),
            tr!("la bandeja queda en la barra, detrás de la flecha"),
        ),
    ];
    let mut v = vec![Fila::Galeria {
        titulo: None,
        opciones: modalidades
            .iter()
            .map(|(l, nombre, sub)| {
                opcion(nombre, sub, Que::Config(Cambio::DockLugar(*l))).activa(*l == lugar)
            })
            .collect(),
    }];
    match lugar {
        LugarDock::Abajo => v.extend([
            ajuste(
                tr!("Apps fijas del dock"),
                &trf!(
                    "las más usadas, abiertas o no; las otras abiertas van después · {}",
                    c.dock.usadas
                ),
                Control::Lista(
                    USADAS_DOCK
                        .iter()
                        .map(|&n| {
                            opcion(&n.to_string(), "", Que::Config(Cambio::DockUsadas(n)))
                                .activa(n == c.dock.usadas)
                        })
                        .collect(),
                ),
            ),
            ajuste(
                tr!("Ocultar el dock"),
                tr!("aparece al llevar el mouse al borde de abajo y no les quita lugar a las ventanas"),
                Control::Casilla {
                    activa: c.dock.ocultar,
                    que: Que::Config(Cambio::DockOcultar(!c.dock.ocultar)),
                },
            ),
            ajuste(
                tr!("Restaurar el orden del dock"),
                tr!("las apps se ordenan arrastrándolas; esto vuelve a las más usadas primero"),
                Control::Confirmar(Que::RestaurarDock),
            ),
        ]),
        LugarDock::Barra => v.extend([
            ajuste(
                tr!("Agrupar por workspace"),
                tr!("cada app junto al workspace donde tiene ventanas"),
                Control::Casilla {
                    activa: c.dock.por_espacio,
                    que: Que::Config(Cambio::DockPorEspacio(!c.dock.por_espacio)),
                },
            ),
            ajuste(
                tr!("Bandeja"),
                if c.dock.cajon {
                    tr!("detrás de la flecha: se abre al pasar el mouse")
                } else {
                    tr!("siempre a la vista, junto a la campana")
                },
                Control::Lista(
                    [(false, tr!("Fija")), (true, tr!("Desplegable"))]
                        .iter()
                        .map(|(cajon, nombre)| {
                            opcion(nombre, "", Que::Config(Cambio::DockCajon(*cajon)))
                                .activa(*cajon == c.dock.cajon)
                        })
                        .collect(),
                ),
            ),
        ]),
        LugarDock::Apagado => {}
    }
    v
}
const RETENCIONES: &[u32] = &[1, 3, 7, 14, 30, 90, 365];
const MINUTOS_IDLE: &[u32] = &[0, 5, 10, 15, 20, 30, 45, 60];

fn minutos(m: u32) -> String {
    match m {
        0 => tr!("nunca").into(),
        1 => tr!("1 minuto").into(),
        m => trf!("{} minutos", m),
    }
}

fn opciones_idle(actual: u32, cambio: fn(u32) -> Cambio) -> Vec<Opcion> {
    MINUTOS_IDLE
        .iter()
        .map(|&m| opcion(&minutos(m), "", Que::Config(cambio(m))).activa(m == actual))
        .collect()
}

fn porcentaje(v: f64) -> String {
    format!("{} %", (v * 100.0).round() as i64)
}

fn dias(d: u32) -> String {
    if d == 1 {
        tr!("1 día").into()
    } else {
        trf!("{} días", d)
    }
}

pub fn por_app(apps_historial: &[String], c: &Config) -> Vec<Fila> {
    let n = &c.notificaciones;
    let mut apps: Vec<String> = apps_historial.to_vec();
    for s in n.silenciadas.iter().chain(&n.sin_sonido).chain(&n.una_sola) {
        if !apps.iter().any(|a| a.eq_ignore_ascii_case(s)) {
            apps.push(s.clone());
        }
    }
    if apps.is_empty() {
        return vec![ajuste(
            tr!("Ninguna app en el historial"),
            tr!("las que manden notificaciones van a aparecer acá"),
            Control::Nada,
        )];
    }
    apps.sort_by_key(|a| a.to_lowercase());
    apps.into_iter()
        .map(|a| {
            let modo = if n.silenciada(&a) {
                ModoApp::Silenciada
            } else if n.sin_sonido(&a) {
                ModoApp::SinSonido
            } else if n.una_sola(&a) {
                ModoApp::UnaSola
            } else {
                ModoApp::Normal
            };
            let modos = [
                (ModoApp::Normal, tr!("flota y suena")),
                (ModoApp::SinSonido, tr!("flota, sin sonido")),
                (ModoApp::UnaSola, tr!("flota y suena · sin acumular")),
                (
                    ModoApp::Silenciada,
                    tr!("silenciada · directo al historial"),
                ),
            ];
            let sub = modos
                .iter()
                .find(|(m, _)| *m == modo)
                .map_or("", |(_, t)| t);
            ajuste(
                &a,
                sub,
                Control::Lista(
                    modos
                        .iter()
                        .map(|(m, t)| {
                            opcion(t, "", Que::Config(Cambio::ModoApp(a.clone(), *m)))
                                .activa(*m == modo)
                        })
                        .collect(),
                ),
            )
        })
        .collect()
}

/// Las ocultas que no están conectadas también van, para poder volver a mostrarlas.
fn salidas(c: &Config, conectadas: &[(String, String)]) -> Vec<Fila> {
    let s = &c.sonido;
    let casilla = |nombre: &str, titulo: &str, conectada: bool| {
        let oculta = s.oculta(nombre);
        let sub = match (oculta, conectada) {
            (false, _) => tr!("se ofrece en el centro"),
            (true, true) => tr!("oculta en el centro"),
            (true, false) => tr!("oculta en el centro · no está conectada"),
        };
        ajuste(
            titulo,
            sub,
            Control::Casilla {
                activa: !oculta,
                que: Que::Config(Cambio::OcultarSalida(nombre.into(), !oculta)),
            },
        )
    };
    let mut v: Vec<Fila> = conectadas
        .iter()
        .map(|(n, d)| casilla(n, d, true))
        .collect();
    for n in &s.ocultas {
        if !conectadas.iter().any(|(c, _)| c == n) {
            v.push(casilla(n, n, false));
        }
    }
    if v.is_empty() {
        v.push(ajuste(tr!("Sin salidas de audio"), "", Control::Nada));
    }
    v
}

pub fn sonido(
    c: &Config,
    temas: &[TemaSonido],
    puesto: &str,
    conectadas: &[(String, String)],
) -> Vec<Seccion> {
    let s = &c.sonido;
    let volumen = vec![
        ajuste(
            tr!("Paso de las teclas de volumen"),
            &format!("{} %", s.paso),
            Control::Lista(
                [2, 5, 10]
                    .iter()
                    .map(|&p| {
                        opcion(&format!("{p} %"), "", Que::Config(Cambio::Paso(p)))
                            .activa(p == s.paso)
                    })
                    .collect(),
            ),
        ),
        ajuste(
            tr!("Permitir más de 100 %"),
            tr!("las teclas suben hasta 150 %; puede distorsionar"),
            Control::Casilla {
                activa: s.amplificar,
                que: Que::Config(Cambio::Amplificar(!s.amplificar)),
            },
        ),
    ];
    let casilla = |titulo: &str, sub: &str, q: SonidoSistema, v: bool| {
        ajuste(
            titulo,
            sub,
            Control::Casilla {
                activa: v,
                que: Que::Config(Cambio::SonidoSistema(q, !v)),
            },
        )
    };
    let sistema = vec![
        casilla(
            tr!("Al cambiar el volumen con las teclas"),
            tr!("para oír el nivel nuevo"),
            SonidoSistema::Volumen,
            s.al_cambiar_volumen,
        ),
        casilla(
            tr!("Al conectar o desconectar un dispositivo"),
            tr!("pendrives, discos y salidas de audio, como auriculares bluetooth"),
            SonidoSistema::Dispositivos,
            s.dispositivos,
        ),
        casilla(
            tr!("Al conectarse o perder la red"),
            "",
            SonidoSistema::Red,
            s.red,
        ),
        casilla(
            tr!("Al bloquear y desbloquear"),
            "",
            SonidoSistema::Bloqueo,
            s.bloqueo,
        ),
        casilla(
            tr!("Al terminar una grabación"),
            tr!("GPU Screen Recorder; el replay no cuenta"),
            SonidoSistema::Grabacion,
            s.grabacion,
        ),
    ];
    let total = MUESTRAS.len();
    let opciones = temas
        .iter()
        .map(|t| {
            opcion(
                &t.nombre,
                &trf!("{} de {} propios", t.propios.len(), total),
                Que::ElegirTemaSonido(t.carpeta.clone(), t.demo.into()),
            )
            .activa(t.carpeta == puesto)
        })
        .collect();
    let propios = temas
        .iter()
        .find(|t| t.carpeta == puesto)
        .map_or(&[][..], |t| &t.propios[..]);
    let escuchar = MUESTRAS
        .iter()
        .map(|(id, titulo)| {
            let de = if propios.contains(id) {
                tr!("propio")
            } else {
                tr!("del Default")
            };
            opcion(idioma::t(titulo), "", Que::Sonar((*id).into())).nota(de)
        })
        .chain([opcion(
            tr!("Señal de prueba"),
            "",
            Que::Sonar("audio-test-signal".into()),
        )])
        .collect();
    let tema = vec![
        Fila::Galeria {
            titulo: None,
            opciones,
        },
        ajuste(
            tr!("Escuchar"),
            tr!(
                "cada sonido de morgan con el tema puesto; lo que no trae propio, suena del Default"
            ),
            Control::Lista(escuchar),
        ),
    ];
    armar(
        Categoria::Sonido,
        vec![volumen, salidas(c, conectadas), tema, sistema],
    )
}

fn horas(desde: u32, hasta: u32) -> Vec<String> {
    (desde * 2..=hasta * 2)
        .map(|m| format!("{:02}:{:02}", (m / 2) % 24, (m % 2) * 30))
        .collect()
}

fn luz(c: &Config) -> Vec<Fila> {
    let l = &c.luz;
    let color = vec![ajuste(
        tr!("Temperatura"),
        &trf!("{} K · más baja, más cálida", l.temperatura),
        Control::Lista(
            [2500, 3000, 3500, 4000, 4500, 5000, 5500, 6000]
                .iter()
                .map(|&k| {
                    let t = match k {
                        2500 => tr!("2500 K · muy cálida").to_owned(),
                        4000 => tr!("4000 K · la de siempre").to_owned(),
                        k => trf!("{} K", k),
                    };
                    opcion(&t, "", Que::Config(Cambio::Temperatura(k))).activa(k == l.temperatura)
                })
                .collect(),
        ),
    )];
    let lista = |actual: &str, opciones: Vec<String>, cambio: fn(String) -> Cambio| {
        Control::Lista(
            opciones
                .into_iter()
                .map(|h| {
                    let si = h == actual;
                    opcion(&h, "", Que::Config(cambio(h.clone()))).activa(si)
                })
                .collect(),
        )
    };
    let mut filas = color;
    filas.push(ajuste(
        tr!("Automática"),
        tr!("se prende y se apaga sola; también se elige en el centro"),
        Control::Casilla {
            activa: l.horario,
            que: Que::Config(Cambio::Horario(!l.horario)),
        },
    ));
    let con_ciudad = c.clima.coordenadas().is_some();
    if l.horario {
        let sol = if con_ciudad {
            tr!("con la puesta y la salida del sol, en la ciudad del clima")
        } else {
            tr!("falta la ciudad del clima: usa las horas fijas")
        };
        filas.push(ajuste(
            tr!("Horario"),
            if l.sol { tr!("Sigue al sol") } else { tr!("Horas fijas") },
            Control::Lista(vec![
                opcion(tr!("Sigue al sol"), sol, Que::Config(Cambio::SolLuz(true))).activa(l.sol),
                opcion(tr!("Horas fijas"), "", Que::Config(Cambio::SolLuz(false))).activa(!l.sol),
            ]),
        ));
    }
    if l.horario && (!l.sol || !con_ciudad) {
        filas.push(ajuste(
            tr!("Se prende a las"),
            &l.prender,
            lista(&l.prender, horas(17, 23), Cambio::PrenderLuz),
        ));
        filas.push(ajuste(
            tr!("Se apaga a las"),
            &l.apagar,
            lista(&l.apagar, horas(5, 10), Cambio::ApagarLuz),
        ));
    }
    filas
}

fn matugen(c: &Config) -> Vec<Fila> {
    let m = &c.matugen;
    fn nombre(t: &str) -> &str {
        match t {
            "scheme-tonal-spot" => tr!("Tonal · la de siempre"),
            "scheme-content" => tr!("Fiel a la imagen"),
            "scheme-fidelity" => tr!("Fidelidad"),
            "scheme-expressive" => tr!("Expresiva"),
            "scheme-vibrant" => tr!("Vibrante"),
            "scheme-fruit-salad" => tr!("Ensalada de frutas"),
            "scheme-rainbow" => tr!("Arcoíris"),
            "scheme-neutral" => tr!("Neutra"),
            "scheme-monochrome" => tr!("Monocromo"),
            "scheme-smart" => tr!("Inteligente"),
            otro => otro,
        }
    }
    let contraste = |v: f64| match v {
        v if v < -0.25 => tr!("bajo"),
        v if v > 0.75 => tr!("máximo"),
        v if v > 0.25 => tr!("alto"),
        _ => tr!("estándar"),
    };
    vec![
        ajuste(
            tr!("Paleta de matugen"),
            &trf!(
                "{} · con el tema Matugen, se regenera al cambiar",
                nombre(&m.tipo)
            ),
            Control::Lista(
                crate::config::TIPOS_MATUGEN
                    .iter()
                    .map(|t| {
                        opcion(nombre(t), "", Que::Config(Cambio::MatugenTipo((*t).into())))
                            .activa(*t == m.tipo)
                    })
                    .collect(),
            ),
        ),
        ajuste(
            tr!("Contraste"),
            contraste(m.contraste),
            Control::Lista(
                [-0.5, 0.0, 0.5, 1.0]
                    .iter()
                    .map(|&v| {
                        opcion(contraste(v), "", Que::Config(Cambio::MatugenContraste(v)))
                            .activa((v - m.contraste).abs() < 1e-6)
                    })
                    .collect(),
            ),
        ),
    ]
}

pub fn privacidad(portapapeles: usize, recientes: usize) -> Vec<Fila> {
    vec![
        ajuste(
            tr!("Borrar el historial del portapapeles"),
            &trf!(
                "{} guardadas por cliphist",
                plural(portapapeles, tr!("entrada"), tr!("entradas"))
            ),
            Control::Confirmar(Que::Aplicar(vec!["cliphist".into(), "wipe".into()])),
        ),
        ajuste(
            tr!("Borrar la lista de archivos recientes"),
            &trf!(
                "{} en la lista que comparten las apps GTK",
                plural(recientes, tr!("archivo"), tr!("archivos"))
            ),
            Control::Confirmar(Que::BorrarRecientes),
        ),
    ]
}

pub fn bonito(nombre: &str) -> String {
    nombre
        .split(['_', '-', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub const DURACIONES: &[(&str, &str)] = &[
    ("off", tr_const!("Desactivado")),
    ("3", tr_const!("3 horas")),
    ("6", tr_const!("6 horas")),
    ("12", tr_const!("12 horas")),
];

pub fn plural(n: usize, sing: &str, plur: &str) -> String {
    format!("{n} {}", if n == 1 { sing } else { plur })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tema_prueba(carpeta: &str, propios: &[&'static str]) -> TemaSonido {
        TemaSonido {
            carpeta: carpeta.into(),
            nombre: carpeta.to_uppercase(),
            propios: propios.to_vec(),
            demo: "service-login",
        }
    }

    #[test]
    fn el_tema_de_sonidos_puesto_y_lo_que_trae() {
        let c = Config::default();
        let temas = [
            tema_prueba("COSMIC", &[]),
            tema_prueba("freedesktop", &MUESTRAS.iter().map(|(id, _)| *id).collect::<Vec<_>>()),
            tema_prueba("ocean", &["service-login", "complete"]),
        ];
        let p = sonido(&c, &temas, "ocean", &[]);
        let Fila::Galeria { opciones, .. } = &p[2].filas[0] else {
            panic!("el tema no es una galería")
        };
        assert_eq!(activas(opciones), ["OCEAN"]);
        let subs: Vec<_> = opciones.iter().map(|o| o.sub.as_str()).collect();
        assert_eq!(
            subs,
            ["0 de 10 propios", "10 de 10 propios", "2 de 10 propios"]
        );
        assert_eq!(
            opciones[2].que,
            Que::ElegirTemaSonido("ocean".into(), "service-login".into())
        );
        // Escuchar: cada sonido de morgan y la señal de prueba, sin nada marcado.
        let escuchar = lista(&p, 2, 1);
        assert_eq!(escuchar.len(), MUESTRAS.len() + 1);
        assert!(activas(escuchar).is_empty());
        assert_eq!(escuchar[0].que, Que::Sonar("message-new-instant".into()));
        // Cada uno dice si lo trae el tema puesto o lo rellena el Default.
        let de = |id: &str| {
            let i = MUESTRAS.iter().position(|(m, _)| *m == id).unwrap();
            escuchar[i].nota.as_str()
        };
        assert_eq!((de("complete"), de("device-added")), ("propio", "del Default"));
        assert_eq!(escuchar[MUESTRAS.len()].nota, "");
    }

    fn lista(secciones: &[Seccion], s: usize, f: usize) -> &[Opcion] {
        match &secciones[s].filas[f] {
            Fila::Ajuste {
                control: Control::Lista(v),
                ..
            } => v,
            otra => panic!("no es una lista: {otra:?}"),
        }
    }

    fn activas(v: &[Opcion]) -> Vec<&str> {
        v.iter()
            .filter(|o| o.activa)
            .map(|o| o.titulo.as_str())
            .collect()
    }

    #[test]
    fn cada_pagina_tiene_sus_secciones() {
        let c = Config::default();
        for cat in Categoria::TODAS {
            let p = match (pagina_fija(cat, &c, &[]), cat) {
                // Los monitores los pone la lectura de Hyprland.
                (Some(mut p), Categoria::Pantalla) => {
                    p[0].filas = super::super::monitores::filas(&[], &Default::default(), true);
                    p
                }
                (Some(p), _) => p,
                (None, Categoria::Compositor) => {
                    let mut p = super::super::compositor::pagina(
                        &Default::default(),
                        &Default::default(),
                        &[],
                    );
                    p.push(super::super::reglas::seccion(&[], &[]));
                    p
                }
                (None, Categoria::Atajos) => super::super::atajos::pagina(&[], &[], &c.atajos, &[]),
                (None, Categoria::Aplicaciones) => super::super::sistema::aplicaciones(
                    &vec![Default::default(); super::super::sistema::PREDETERMINADAS.len()],
                    &[],
                    &Default::default(),
                    "/home/r/Imágenes",
                ),
                (None, Categoria::Sonido) => sonido(&c, &[tema_prueba("ocean", &[])], "ocean", &[]),
                (None, Categoria::Sistema) => {
                    let l = super::super::hora::Lectura {
                        zona: "UTC".into(),
                        zonas: vec!["UTC".into()],
                        ..Default::default()
                    };
                    let mut filas = vec![
                        super::super::sistema::equipo(&[("Kernel", "7.2".into())]),
                        super::super::region::filas(&Default::default()),
                        super::super::hora::filas(&l, None, chrono::Utc::now()),
                    ];
                    if super::super::sistema::hay_snapper() {
                        filas.push(super::super::sistema::snapshots(None));
                    }
                    filas.push(privacidad(0, 0));
                    armar(cat, filas)
                }
                (None, _) => apariencia(
                    &Lecturas::default(),
                    &c,
                    super::super::compositor::desenfoque(&Default::default(), &Default::default(), false),
                ),
            };
            let titulos: Vec<_> = p.iter().map(|s| s.titulo).collect();
            assert_eq!(titulos, cat.secciones(), "{cat:?}");
            assert!(
                p.iter().all(|s| !s.filas.is_empty()),
                "{cat:?}: sección vacía"
            );
        }
    }

    #[test]
    fn lo_marcado_sale_de_la_config() {
        let mut c = Config::default();
        let opacidad = |c: &Config| apariencia(&Lecturas::default(), c, vec![solo_hyprland("")]);
        let p = opacidad(&c);
        assert_eq!(activas(lista(&p, 0, 1)), ["85 %"]);
        c.shell.opacidad = 1.0;
        c.notificaciones.retencion_dias = 30;
        let p = opacidad(&c);
        assert_eq!(activas(lista(&p, 0, 1)), ["100 %"]);
        let p = pagina_fija(Categoria::Notificaciones, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 0, 0)), ["30 días"]);
        // Una opacidad escrita a mano que no está en la lista no marca ninguna.
        c.shell.opacidad = 0.33;
        let p = opacidad(&c);
        assert!(activas(lista(&p, 0, 1)).is_empty());
    }

    #[test]
    fn el_bloqueo_marca_lo_puesto_y_cambia_solo_lo_suyo() {
        let mut c = Config::default();
        let p = pagina_fija(Categoria::Shell, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 3, 0)), ["Onda"]);
        assert_eq!(activas(lista(&p, 3, 2)), ["Los dos"]);
        let puntos = lista(&p, 3, 0)
            .iter()
            .find(|o| o.titulo == "Puntos")
            .unwrap();
        let Que::Config(cambio) = &puntos.que else {
            panic!()
        };
        cambio.aplicar(&mut c);
        assert_eq!(c.bloqueo.escritura, Escritura::Puntos);
        assert_eq!(c.bloqueo.verificar, Verificar::Ambos);
        // Una casilla lleva el valor contrario al puesto, sin tocar lo demás.
        let Fila::Ajuste {
            control:
                Control::Casilla {
                    activa,
                    que: Que::Config(cambio),
                },
            ..
        } = &p[3].filas[1]
        else {
            panic!("la chispa no es una casilla")
        };
        assert!(*activa);
        cambio.aplicar(&mut c);
        assert!(!c.bloqueo.chispa);
        // Aunque la casilla sea de la página de antes, no deshace el cambio anterior.
        assert_eq!(c.bloqueo.escritura, Escritura::Puntos);
    }

    #[test]
    fn idle_marca_y_cambia() {
        let mut c = Config::default();
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 2, 0)), ["10 minutos"]);
        assert_eq!(activas(lista(&p, 2, 1)), ["20 minutos"]);
        let nunca = &lista(&p, 2, 1)[0];
        assert_eq!(nunca.titulo, "nunca");
        let Que::Config(cambio) = &nunca.que else {
            panic!()
        };
        cambio.aplicar(&mut c);
        assert_eq!(c.idle.bloquear, 0);
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 2, 1)), ["nunca"]);
    }

    #[test]
    fn resumen_alterna() {
        let mut c = Config::default();
        let casilla = |c: &Config| match &pagina_fija(Categoria::Notificaciones, c, &[]).unwrap()[1]
            .filas[0]
        {
            Fila::Ajuste {
                control: Control::Casilla { activa, que },
                ..
            } => (*activa, que.clone()),
            otra => panic!("{otra:?}"),
        };
        let (activa, que) = casilla(&c);
        assert!(activa);
        let Que::Config(cambio) = que else { panic!() };
        cambio.aplicar(&mut c);
        assert!(!c.juego.resumen);
        assert!(!casilla(&c).0);
    }

    #[test]
    fn modo_por_app() {
        let mut c = Config::default();
        c.notificaciones.silenciadas = vec!["Steam".into()];
        let apps = vec!["discord".to_owned(), "steam".to_owned()];
        let v = por_app(&apps, &c);
        // "Steam" ya está como "steam" en el historial: no se repite.
        assert_eq!(v.len(), 2);
        let puesta = |f: &Fila| match f {
            Fila::Ajuste {
                control: Control::Lista(o),
                ..
            } => o.iter().find(|o| o.activa).unwrap().titulo.clone(),
            _ => panic!(),
        };
        assert_eq!(puesta(&v[0]), "flota y suena");
        assert_eq!(puesta(&v[1]), "silenciada · directo al historial");
        // Un modo saca al otro: una app no queda silenciada y sin sonido a la vez.
        Cambio::ModoApp("STEAM".into(), ModoApp::SinSonido).aplicar(&mut c);
        Cambio::ModoApp("discord".into(), ModoApp::Silenciada).aplicar(&mut c);
        assert_eq!(c.notificaciones.silenciadas, ["discord"]);
        assert_eq!(c.notificaciones.sin_sonido, ["STEAM"]);
        Cambio::ModoApp("steam".into(), ModoApp::Normal).aplicar(&mut c);
        assert!(c.notificaciones.sin_sonido.is_empty());
        Cambio::ModoApp("kitty".into(), ModoApp::UnaSola).aplicar(&mut c);
        assert_eq!(c.notificaciones.una_sola, ["kitty"]);
        let v = por_app(&[], &c);
        assert_eq!(puesta(&v[1]), "flota y suena · sin acumular");
        Cambio::ModoApp("KITTY".into(), ModoApp::Silenciada).aplicar(&mut c);
        assert!(c.notificaciones.una_sola.is_empty());
    }

    #[test]
    fn sonido_y_suspender() {
        let mut c = Config::default();
        let p = sonido(&c, &[], "freedesktop", &[]);
        assert_eq!(activas(lista(&p, 0, 0)), ["5 %"]);
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 2, 2)), ["60 minutos"]);
        Cambio::Suspender(120).aplicar(&mut c);
        Cambio::Paso(10).aplicar(&mut c);
        Cambio::Amplificar(true).aplicar(&mut c);
        Cambio::SonidoSistema(SonidoSistema::Red, false).aplicar(&mut c);
        assert_eq!(c.sonido.tope(), 150.0);
        assert!(!c.sonido.red && c.sonido.bloqueo);
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 2, 2)), ["120 minutos"]);
    }

    #[test]
    fn salidas_que_se_ofrecen_en_el_centro() {
        let mut c = Config::default();
        let conectadas = [
            ("alsa_output.a".to_owned(), "Auriculares".to_owned()),
            ("alsa_output.hdmi".to_owned(), "HDMI".to_owned()),
        ];
        let casillas = |c: &Config| -> Vec<(String, bool, Que)> {
            sonido(c, &[], "freedesktop", &conectadas)[1]
                .filas
                .iter()
                .map(|f| match f {
                    Fila::Ajuste {
                        titulo,
                        control: Control::Casilla { activa, que },
                        ..
                    } => (titulo.clone(), *activa, que.clone()),
                    otra => panic!("{otra:?}"),
                })
                .collect()
        };
        let v = casillas(&c);
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|(_, activa, _)| *activa));
        let Que::Config(ocultar) = &v[1].2 else {
            panic!()
        };
        ocultar.aplicar(&mut c);
        assert_eq!(c.sonido.ocultas, ["alsa_output.hdmi"]);
        // Desconectada, sigue en la lista para poder volver a mostrarla.
        c.sonido.ocultas.push("alsa_output.vieja".into());
        let v = casillas(&c);
        assert_eq!(
            v.iter()
                .map(|(t, a, _)| (t.as_str(), *a))
                .collect::<Vec<_>>(),
            [
                ("Auriculares", true),
                ("HDMI", false),
                ("alsa_output.vieja", false)
            ]
        );
        let Que::Config(mostrar) = &v[1].2 else {
            panic!()
        };
        mostrar.aplicar(&mut c);
        assert_eq!(c.sonido.ocultas, ["alsa_output.vieja"]);
    }

    #[test]
    fn fondos_en_la_config() {
        let mut c = Config::default();
        Cambio::RotarFondos(6).aplicar(&mut c);
        Cambio::CarpetaFondos("/f".into()).aplicar(&mut c);
        assert_eq!((c.fondos.rotar, c.fondos.carpeta.as_str()), (6, "/f"));
    }

    #[test]
    fn luz_nocturna() {
        let mut c = Config::default();
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 1, 0)), ["4000 K · la de siempre"]);
        // Sin horario no se muestran las horas: temperatura y la casilla.
        assert_eq!(p[1].filas.len(), 2);
        Cambio::Horario(true).aplicar(&mut c);
        // Automática sigue al sol; sin ciudad en el clima, valen las horas fijas y se muestran.
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 1, 2)), ["Sigue al sol"]);
        assert_eq!(p[1].filas.len(), 5);
        c.clima.latitud = Some(-34.6);
        c.clima.longitud = Some(-58.4);
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(p[1].filas.len(), 3, "con ciudad y sol, sin horas");
        Cambio::SolLuz(false).aplicar(&mut c);
        Cambio::PrenderLuz("21:30".into()).aplicar(&mut c);
        let p = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        assert_eq!(activas(lista(&p, 1, 3)), ["21:30"]);
        assert_eq!(activas(lista(&p, 1, 4)), ["07:00"]);
        assert_eq!(horas(22, 23), ["22:00", "22:30", "23:00"]);
    }

    fn tema(nombre: &str, oscuro: bool) -> morgan_temas::Tema {
        morgan_temas::Tema { nombre: nombre.into(), oscuro, par: None }
    }

    fn nombres_de_la_galeria(p: &[Seccion]) -> Vec<String> {
        match &p[0].filas[2] {
            Fila::Galeria { opciones, .. } => opciones.iter().map(|o| o.titulo.clone()).collect(),
            otra => panic!("{otra:?}"),
        }
    }

    #[test]
    fn la_galeria_ofrece_los_temas_del_modo_vigente() {
        let temas = vec![
            tema("everforest", true),
            tema("everforest-light", false),
            tema("nord", true),
            tema("solarized-light", false),
            tema("matugen", true),
        ];
        let mut l = Lecturas { temas, tema_activo: "nord".into(), ..Default::default() };
        let p = apariencia(&l, &Config::default(), vec![solo_hyprland("")]);
        assert_eq!(activas(lista(&p, 0, 0)), ["Oscuro"]);
        assert_eq!(nombres_de_la_galeria(&p), ["Everforest", "Nord", "Matugen"]);
        // El modo es el del tema activo, no el de la configuración de matugen.
        l.tema_activo = "solarized-light".into();
        let p = apariencia(&l, &Config::default(), vec![solo_hyprland("")]);
        assert_eq!(activas(lista(&p, 0, 0)), ["Claro"]);
        assert_eq!(nombres_de_la_galeria(&p), ["Everforest Light", "Solarized Light", "Matugen"]);
        // Con Matugen activo manda la configuración.
        l.tema_activo = "matugen".into();
        let mut c = Config::default();
        Cambio::MatugenModo("light".into()).aplicar(&mut c);
        let p = apariencia(&l, &c, vec![solo_hyprland("")]);
        assert_eq!(nombres_de_la_galeria(&p), ["Everforest Light", "Solarized Light", "Matugen"]);
        // Cada modo pide el suyo.
        let Fila::Ajuste { control: Control::Lista(o), .. } = &p[0].filas[0] else { panic!() };
        assert_eq!(o.iter().map(|o| o.que.clone()).collect::<Vec<_>>(), [Que::Modo(true), Que::Modo(false)]);
    }

    #[test]
    fn la_opacidad_dice_lo_que_se_ve_en_un_tema_claro() {
        let mut c = Config::default();
        c.shell.opacidad = 0.7;
        let sub = |f: &Fila| match f {
            Fila::Ajuste { sub, .. } => sub.clone(),
            otra => panic!("{otra:?}"),
        };
        assert!(!sub(&opacidad(&c, true, false)).contains("claro"));
        assert!(sub(&opacidad(&c, false, false)).ends_with("90 %"), "{}", sub(&opacidad(&c, false, false)));
        assert!(sub(&opacidad(&c, true, true)).contains("ventanas"));
        c.shell.opacidad = 1.0;
        assert!(!sub(&opacidad(&c, false, false)).contains("claro"));
    }

    #[test]
    fn paleta_de_matugen() {
        let mut c = Config::default();
        let p = apariencia(&Lecturas::default(), &c, vec![solo_hyprland("")]);
        // Tema y colores: el modo, la opacidad, la galería y la paleta y el contraste de matugen.
        assert_eq!(p[0].filas.len(), 5);
        assert_eq!(activas(lista(&p, 0, 0)), ["Oscuro"]);
        assert_eq!(activas(lista(&p, 0, 3)), ["Tonal · la de siempre"]);
        Cambio::MatugenModo("light".into()).aplicar(&mut c);
        Cambio::MatugenContraste(0.5).aplicar(&mut c);
        let p = apariencia(&Lecturas::default(), &c, vec![solo_hyprland("")]);
        assert_eq!(activas(lista(&p, 0, 0)), ["Claro"]);
        assert_eq!(activas(lista(&p, 0, 4)), ["alto"]);
    }

    #[test]
    fn tamano_del_cursor() {
        let f = tamano_cursor(&("Bibata-Original-Classic".into(), 24));
        let Fila::Ajuste {
            control: Control::Lista(o),
            ..
        } = &f
        else {
            panic!()
        };
        assert_eq!(activas(o), ["24 px"]);
        assert_eq!(
            o[0].que,
            Que::Apariencia(crate::apariencia::Cambio::Cursor(
                "Bibata-Original-Classic".into(),
                16
            ))
        );
    }

    #[test]
    fn apariencia_marca_lo_puesto() {
        let l = Lecturas {
            temas: vec![tema("gruvbox-dark-medium", true), tema("matugen", true)],
            tema_activo: "matugen".into(),
            duracion: "6".into(),
            fuente_sistema: "Inter".into(),
            fuentes_sistema: vec![
                ("Inter".into(), "20 variantes".into()),
                ("Arial".into(), String::new()),
            ],
            iconos: vec!["Tela-circle".into(), "Papirus".into()],
            icono: "Papirus".into(),
            ..Default::default()
        };
        let p = apariencia(&l, &Config::default(), vec![solo_hyprland("")]);
        let galeria = |s: usize, f: usize| match &p[s].filas[f] {
            Fila::Galeria { opciones, .. } => opciones.clone(),
            otra => panic!("{otra:?}"),
        };
        assert_eq!(activas(&galeria(0, 2)), ["Matugen"]);
        assert_eq!(activas(lista(&p, 1, 2)), ["6 horas"]);
        let fuentes = galeria(2, 0);
        assert_eq!(activas(&fuentes), ["Inter"]);
        assert_eq!(fuentes[1].fuente.as_deref(), Some("Arial"));
        assert_eq!(activas(&galeria(3, 0)), ["Papirus"]);
    }

    #[test]
    fn busca_en_todas_las_paginas() {
        let c = Config::default();
        let ap = apariencia(
            &Lecturas {
                iconos: vec!["Tela-circle".into(), "Papirus".into()],
                icono: "Papirus".into(),
                ..Default::default()
            },
            &c,
            vec![solo_hyprland("")],
        );
        let en = pagina_fija(Categoria::Pantalla, &c, &[]).unwrap();
        let paginas = [
            (Categoria::Apariencia, &ap[..]),
            (Categoria::Pantalla, &en[..]),
        ];
        let r = buscar(&paginas, "papirus");
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].categoria, r[0].seccion, r[0].fila),
            (Categoria::Apariencia, 3, Some(0))
        );
        assert_eq!(r[0].donde, "Apariencia › Íconos y cursor");
        // Sin tildes, y por el subtítulo.
        let r = buscar(&paginas, "inactividad");
        assert_eq!(r[0].fila, None);
        let r = buscar(&paginas, "sin actividad");
        assert_eq!(
            r.iter().map(|r| r.titulo.as_str()).collect::<Vec<_>>(),
            ["Apagar pantallas", "Bloquear", "Suspender"]
        );
        assert!(
            buscar(&paginas, "fondos")
                .iter()
                .any(|r| r.titulo == "Fondos" && r.fila.is_none())
        );
        // El título de una galería lleva a su fila.
        let r = buscar(&paginas, "velocidad");
        assert_eq!(r[0].titulo, "Velocidad");
        assert_eq!(r[0].donde, "Apariencia › Animaciones");
        assert_eq!(r[0].fila, Some(1));
    }

    #[test]
    fn tamano_con_tope() {
        assert_eq!(tamano(2560, 1440), (960, 620));
        assert_eq!(tamano(1280, 720), (896, 504));
    }

    #[test]
    fn nombres_bonitos() {
        assert_eq!(bonito("vertical"), "Vertical");
        assert_eq!(bonito("diablo-1"), "Diablo 1");
        assert_eq!(bonito("gruvbox-dark_medium"), "Gruvbox Dark Medium");
    }
}
