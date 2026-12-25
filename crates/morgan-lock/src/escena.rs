//! Lo que se ve, como función del tiempo. El hilo principal declara cada cambio con su
//! instante (`Cambio`) y el de render camina las animaciones solo, a ritmo de pantalla: si el
//! principal se traba, los fundidos siguen. Acá no hay Wayland ni GPU, solo el modelo; lo
//! dibuja `tarjetas.rs`.

use std::sync::OnceLock;
use std::time::Instant;

use crate::eleccion::Eleccion;
use crate::tarjetas::{Accion, Toque};

/// Los fundidos de entrada y de salida, y el destello del acierto.
pub const ENTRADA_MS: i64 = 200;
pub const SALIDA_MS: i64 = 200;
pub const DESTELLO_MS: i64 = 380;
pub const FALLO_MS: i64 = 2000;
/// El punto que entra con un salto corto, el aclarado de una fila tocable y el cambio de
/// dígitos de la hora.
pub const PUNTO_MS: i64 = 120;
pub const HOVER_MS: i64 = 100;
pub const RELOJ_MS: i64 = 200;
/// Cuánto sigue latiendo el cursor después de la última acción; pasado eso queda fijo, para no
/// pedir cuadros con la pantalla quieta.
pub const CURSOR_ACTIVO_MS: i64 = 10_000;

pub const MS: i64 = 1000;

/// Microsegundos desde el arranque, el mismo reloj en los dos hilos.
pub fn ahora() -> i64 {
    static CERO: OnceLock<Instant> = OnceLock::new();
    CERO.get_or_init(Instant::now).elapsed().as_micros() as i64
}

pub(crate) fn seg(us: i64) -> f32 {
    us as f32 / 1e6
}

pub(crate) use morgan_motor::curva::{acotar, bezier};
pub use morgan_motor::forma::Borde;

pub use morgan_motor::color::{BLANCO, Color, Paleta, con_alfa, mezclar};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Modo {
    Normal,
    Verificando,
    Fallo(u32),
    Saliendo,
}

/// Una transición lineal entre dos valores, para no depender del dt del cuadro.
#[derive(Clone, Copy)]
pub struct Tramo<T> {
    pub de: T,
    pub a: T,
    pub t0: i64,
    pub dura: i64,
}

impl Tramo<f32> {
    pub fn valor(&self, t: i64) -> f32 {
        let f = acotar((t - self.t0) as f32 / self.dura.max(1) as f32, 0.0, 1.0);
        self.de + (self.a - self.de) * f
    }
}

impl Tramo<[Color; 2]> {
    pub fn valor(&self, t: i64) -> [Color; 2] {
        let f = acotar((t - self.t0) as f32 / self.dura.max(1) as f32, 0.0, 1.0);
        [
            mezclar(&self.de[0], &self.a[0], f),
            mezclar(&self.de[1], &self.a[1], f),
        ]
    }
}

/// Lo que el hilo principal le declara al de render. Cada uno trae su instante.
#[derive(Debug, Clone, PartialEq)]
pub enum Cambio {
    Agregar {
        campo: Campo,
        t: i64,
    },
    Quitar {
        campo: Campo,
        t: i64,
    },
    /// Se movió el cursor, o cambió el lugar que hay para la clave.
    Cursor {
        campo: Campo,
        t: i64,
    },
    /// El campo se vació por el envío, no por un borrado.
    Vaciar {
        t: i64,
    },
    Normal {
        t: i64,
    },
    Verificando {
        t: i64,
    },
    Fallo {
        n: u32,
        t: i64,
    },
    /// El destello, y después el fundido de salida: los dos quedan declarados acá.
    Acierto {
        t: i64,
    },
    Mayus {
        si: bool,
        t: i64,
    },
    Reloj {
        hora: String,
        minutos: String,
        fecha: String,
    },
    Aviso(Option<String>),
    /// Los datos de estado del greeter, que llegan cuando el sistema contesta (`sistema.rs`):
    /// la primera pantalla no los espera.
    Foto(Box<morgan_ipc::foto::Foto>),
    /// El contenido pasa a esta salida (el puntero entró a su superficie, o el teclado
    /// mientras el puntero no se movió).
    Duena {
        id: u32,
        t: i64,
    },
    /// El greeter: las cuentas y sesiones, y por cuáles empieza (`eleccion.rs`).
    Elegir {
        usuarios: Vec<String>,
        sesiones: Vec<String>,
        u: usize,
        s: usize,
    },
    /// Tocar la sesión: pasa a la `i`.
    Sesion {
        i: usize,
        t: i64,
    },
    /// Una acción de energía espera su segundo toque (o ya no).
    Armar {
        que: Option<Accion>,
        t: i64,
    },
    /// El ojo de la clave: abierto la muestra.
    Ojo {
        si: bool,
        t: i64,
    },
    /// Lo que el puntero tiene encima (para aclarar la fila).
    Hover {
        que: Option<Toque>,
        t: i64,
    },
    /// Tocar la fila `fila` de las otras cuentas: intercambia.
    Canje {
        fila: usize,
        t: i64,
    },
}

/// Cuánto se ve el contenido (reloj, fecha, aviso, campo) en una salida. Con varias, solo la
/// del puntero lo muestra; las otras, el fondo. Entra y sale con los dos fundidos del bloqueo,
/// y un cambio a mitad de camino sigue desde el valor que había: sin saltos.
#[derive(Clone, Copy, Debug)]
pub struct Presencia {
    de: f32,
    a: f32,
    t0: i64,
}

impl Presencia {
    fn fija(v: f32) -> Self {
        Presencia { de: v, a: v, t0: 0 }
    }

    fn dura(&self) -> i64 {
        if self.a > self.de {
            ENTRADA_MS * MS
        } else {
            SALIDA_MS * MS
        }
    }

    pub fn valor(&self, t: i64) -> f32 {
        if self.a == self.de {
            return self.a;
        }
        let f = seg(t - self.t0) / seg(self.dura());
        // Los extremos, exactos: la curva da 1e-7 de más o de menos.
        if f <= 0.0 {
            return self.de;
        }
        if f >= 1.0 {
            return self.a;
        }
        let k = if self.a > self.de {
            curva_entra(f)
        } else {
            curva_sale(f)
        };
        self.de + (self.a - self.de) * k
    }

    fn hacia(&mut self, a: f32, t: i64) {
        if a != self.a {
            *self = Presencia {
                de: self.valor(t),
                a,
                t0: t,
            };
        }
    }

    /// Con margen, como los fundidos de `animando`: el último cuadro llega a su valor final.
    fn moviendo(&self, t: i64) -> bool {
        self.a != self.de && t - self.t0 < self.dura() + 50 * MS
    }
}

/// Los dos fundidos de la hoja de `morgan-lock`: el de entrada y el de salida.
fn curva_entra(f: f32) -> f32 {
    bezier(0.5, 1.0, 0.89, 1.0, f)
}

fn curva_sale(f: f32) -> f32 {
    bezier(0.33, 1.0, 0.68, 1.0, f)
}

/// El campo de la clave como se dibuja: cuántos caracteres hay, dónde está el cursor y cuál es
/// el primero que se ve (una clave larga se corre, `tarjetas::ventana`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Campo {
    pub n: usize,
    pub pos: usize,
    pub primero: usize,
}

impl Campo {
    /// Con el cursor al final y todo a la vista.
    #[cfg(test)]
    pub fn al_final(n: usize) -> Self {
        Campo { n, pos: n, primero: 0 }
    }
}

pub struct Estado {
    /// La de lo que va sobre el fondo de pantalla (reloj, fecha, rótulos): siempre de noche.
    pub paleta: Paleta,
    /// Con un tema claro, la del tema tal cual: el campo es de papel.
    pub papel: Option<Paleta>,
    /// Lo de afuera del anillo de la cuenta: sigue a la sombra de las ventanas.
    pub borde: Borde,
    pub modo: Modo,
    pub t_modo: i64,
    pub t_fallo: i64,
    pub t_acierto: i64,
    pub campo: Campo,
    /// Cuándo entró el último carácter, y la última vez que pasó algo (para el cursor).
    pub t_agregado: i64,
    pub t_actividad: i64,
    /// Lo que tiene el puntero encima, lo que tuvo antes y desde cuándo.
    pub hover: Option<Toque>,
    /// El ojo abierto y la clave que se muestra (`Orden::Revelar`).
    pub ojo: bool,
    pub texto: Option<crate::clave::Secreto>,
    /// La acción de energía que espera confirmación.
    pub armada: Option<Accion>,
    hover_previo: Option<Toque>,
    t_hover: i64,
    /// La hora de antes y cuándo cambió, para el fundido de los dígitos.
    pub hora_previa: (String, String),
    pub t_reloj: i64,
    pub mayus: bool,
    /// 1 mientras dura el fallo: tiñe de `error` el rótulo del paso de la clave.
    pub rojo: Tramo<f32>,
    pub hora: String,
    pub minutos: String,
    pub fecha: String,
    pub aviso: Option<String>,
    /// Desde el primer cuadro: la entrada empieza cuando se ve algo, no al pedir el bloqueo.
    pub t_entrada: Option<i64>,
    /// Sube con cada cambio de texto: quien arma los textos sabe cuándo rehacerlos.
    pub version_textos: u64,
    /// La salida que muestra el contenido. La primera que aparece, hasta que el puntero diga
    /// otra cosa.
    duena: Option<u32>,
    presencias: Vec<(u32, Presencia)>,
    /// Solo en el greeter.
    pub eleccion: Option<Eleccion>,
    /// Los datos que morgan dejó al bloquear (`morgan_ipc::foto`); vacía en el greeter.
    pub foto: morgan_ipc::foto::Foto,
}

impl Estado {
    pub fn new(tema: Paleta) -> Self {
        let papel = crate::perfil::es_claro(&tema).then_some(tema);
        let paleta = crate::perfil::de_noche(tema);
        Estado {
            paleta,
            papel,
            borde: Borde::Sombra,
            modo: Modo::Normal,
            t_modo: 0,
            t_fallo: i64::MIN / 2,
            t_acierto: i64::MIN / 2,
            campo: Campo::default(),
            t_agregado: i64::MIN / 2,
            t_actividad: 0,
            hover: None,
            ojo: false,
            texto: None,
            armada: None,
            hover_previo: None,
            t_hover: i64::MIN / 2,
            hora_previa: (String::new(), String::new()),
            t_reloj: i64::MIN / 2,
            mayus: false,
            rojo: Tramo {
                de: 0.0,
                a: 0.0,
                t0: 0,
                dura: 1,
            },
            hora: String::new(),
            minutos: String::new(),
            fecha: String::new(),
            aviso: None,
            t_entrada: None,
            version_textos: 0,
            duena: None,
            presencias: Vec::new(),
            eleccion: None,
            foto: Default::default(),
        }
    }

    /// Una superficie nueva. La primera es la dueña desde ya (con una sola salida, todo como
    /// siempre); las demás empiezan sin contenido, salvo que ya la hayan nombrado dueña.
    pub fn salida_nueva(&mut self, id: u32, t: i64) {
        if self.presencias.iter().any(|(i, _)| *i == id) {
            return;
        }
        if self.presencias.is_empty() {
            self.duena = Some(id);
            self.presencias.push((id, Presencia::fija(1.0)));
            return;
        }
        self.presencias.push((id, Presencia::fija(0.0)));
        match self.duena {
            // La nombraron antes de que tuviera superficie: ahora el contenido pasa.
            Some(d) if d == id => {
                for (i, p) in &mut self.presencias {
                    p.hacia(if *i == id { 1.0 } else { 0.0 }, t);
                }
            }
            Some(_) => {}
            None => self.nombrar(id, t),
        }
    }

    /// Se fue una salida. Si era la dueña, el contenido pasa a la primera que queda (el
    /// principal puede nombrar otra después: la del teclado).
    pub fn salida_quitada(&mut self, id: u32, t: i64) {
        self.presencias.retain(|(i, _)| *i != id);
        if self.duena == Some(id) {
            self.duena = None;
            if let Some(&(otra, _)) = self.presencias.first() {
                self.nombrar(otra, t);
            }
        }
    }

    #[cfg(test)]
    pub fn duena(&self) -> Option<u32> {
        self.duena
    }

    /// Una salida que este modelo no conoce muestra todo: un desfase entre hilos no puede
    /// dejar la pantalla sin campo.
    pub fn presencia(&self, id: u32, t: i64) -> f32 {
        self.presencias
            .iter()
            .find(|(i, _)| *i == id)
            .map_or(1.0, |(_, p)| p.valor(t))
    }

    fn nombrar(&mut self, id: u32, t: i64) {
        if self.duena == Some(id) {
            return;
        }
        let conocida = self.presencias.iter().any(|(i, _)| *i == id);
        // Una dueña que todavía no tiene superficie: la toma cuando llegue (`salida_nueva`).
        // Hasta entonces, la anterior no suelta el contenido.
        self.duena = Some(id);
        if !conocida {
            return;
        }
        for (i, p) in &mut self.presencias {
            p.hacia(if *i == id { 1.0 } else { 0.0 }, t);
        }
    }

    pub fn aplicar(&mut self, c: Cambio) {
        match c {
            Cambio::Agregar { campo, t } => {
                self.campo = campo;
                self.t_agregado = t;
                self.t_actividad = t;
                if matches!(self.modo, Modo::Fallo(_)) {
                    self.cambiar(Modo::Normal, t);
                }
            }
            Cambio::Quitar { campo, t } | Cambio::Cursor { campo, t } => {
                self.campo = campo;
                // El salto de entrada es del carácter recién escrito, no del que quedó antes
                // del cursor.
                self.t_agregado = i64::MIN / 2;
                self.t_actividad = t;
            }
            Cambio::Vaciar { t } => {
                self.campo = Campo::default();
                self.t_actividad = t;
            }
            Cambio::Normal { t } => self.cambiar(Modo::Normal, t),
            Cambio::Verificando { t } => self.cambiar(Modo::Verificando, t),
            Cambio::Fallo { n, t } => {
                self.t_fallo = t;
                self.cambiar(Modo::Fallo(n), t);
            }
            Cambio::Acierto { t } => {
                self.t_acierto = t;
                self.cambiar(Modo::Saliendo, t);
            }
            Cambio::Mayus { si, .. } => self.mayus = si,
            Cambio::Reloj {
                hora,
                minutos,
                fecha,
            } => {
                if !self.hora.is_empty() && (self.hora != hora || self.minutos != minutos) {
                    self.hora_previa = (self.hora.clone(), self.minutos.clone());
                    self.t_reloj = ahora();
                }
                (self.hora, self.minutos, self.fecha) = (hora, minutos, fecha);
                self.version_textos += 1;
            }
            Cambio::Aviso(a) => {
                self.aviso = a;
                self.version_textos += 1;
            }
            Cambio::Foto(f) => {
                self.foto = *f;
                self.version_textos += 1;
            }
            Cambio::Duena { id, t } => self.nombrar(id, t),
            Cambio::Elegir {
                usuarios,
                sesiones,
                u,
                s,
            } => {
                self.eleccion = Some(Eleccion::new(usuarios, sesiones, u, s));
            }
            Cambio::Sesion { i, t } => {
                self.t_actividad = t;
                if let Some(e) = &mut self.eleccion {
                    e.elegir_sesion(i, t);
                }
            }
            Cambio::Ojo { si, t } => {
                self.ojo = si;
                self.t_actividad = t;
                if !si {
                    self.texto = None;
                }
            }
            Cambio::Armar { que, t } => {
                self.armada = que;
                self.t_actividad = t;
            }
            Cambio::Hover { que, t } => {
                if que != self.hover {
                    self.hover_previo = self.hover;
                    self.hover = que;
                    self.t_hover = t;
                }
            }
            Cambio::Canje { fila, t } => {
                self.t_actividad = t;
                if let Some(e) = &mut self.eleccion {
                    e.intercambiar(fila, t);
                }
            }
        }
    }

    /// Cuándo empieza el fundido de salida: después del destello.
    pub fn t_salida(&self) -> Option<i64> {
        (self.modo == Modo::Saliendo).then(|| self.t_acierto + DESTELLO_MS * MS)
    }

    /// La opacidad de todo: los dos fundidos de la hoja de `morgan-lock`.
    pub fn opacidad(&self, t: i64) -> f32 {
        let entra = match self.t_entrada {
            Some(t0) => curva_entra(seg(t - t0) / seg(ENTRADA_MS * MS)),
            None => 0.0,
        };
        let sale = match self.t_salida() {
            Some(t0) if t >= t0 => 1.0 - curva_sale(seg(t - t0) / seg(SALIDA_MS * MS)),
            _ => 1.0,
        };
        entra * sale
    }

    /// La paleta del campo: el papel del tema claro, o la de siempre.
    pub fn de_campo(&self) -> Paleta {
        self.papel.unwrap_or(self.paleta)
    }

    /// Cuánto está aclarada la fila `que`, de 0 a 1.
    pub fn hover_valor(&self, que: Toque, t: i64) -> f32 {
        let f = acotar(seg(t - self.t_hover) / seg(HOVER_MS * MS), 0.0, 1.0);
        if self.hover == Some(que) {
            f
        } else if self.hover_previo == Some(que) {
            1.0 - f
        } else {
            0.0
        }
    }

    /// Cuánto se ve el cursor: late (un ciclo de 1,1 s) mientras pasa algo y se queda fijo
    /// después de `CURSOR_ACTIVO_MS`, con un fundido para que no salte. El latido arranca
    /// encendido en cada acción: al moverlo se ve enseguida dónde quedó.
    pub fn cursor_alfa(&self, t: i64) -> f32 {
        let quieto = seg(t - self.t_actividad) * 1000.0 / CURSOR_ACTIVO_MS as f32;
        let fijo = acotar((quieto - 0.9) / 0.1, 0.0, 1.0);
        let latido = 0.5 + 0.5 * (seg(t - self.t_actividad) * std::f32::consts::TAU / 1.1).cos();
        latido + (1.0 - latido) * fijo
    }

    fn cambiar(&mut self, m: Modo, t: i64) {
        self.modo = m;
        self.t_modo = t;
        self.t_actividad = t;
        let rojo = if matches!(m, Modo::Fallo(_)) {
            1.0
        } else {
            0.0
        };
        if rojo != self.rojo.a {
            self.rojo = Tramo {
                de: self.rojo.valor(t),
                a: rojo,
                t0: t,
                dura: 300 * MS,
            };
        }
    }

    /// Hace falta otro cuadro. Con todo quieto, no.
    pub fn animando(&self, t: i64) -> bool {
        let fundido = match (self.t_entrada, self.t_salida()) {
            (None, _) => true,
            (_, Some(t0)) => t - t0 < (SALIDA_MS + 50) * MS,
            (Some(t0), None) => t - t0 < (ENTRADA_MS + 50) * MS,
        };
        fundido
            || matches!(self.modo, Modo::Verificando | Modo::Saliendo)
            || t - self.rojo.t0 < self.rojo.dura
            || t - self.t_fallo < FALLO_MS * MS
            || self.presencias.iter().any(|(_, p)| p.moviendo(t))
            || self.eleccion.as_ref().is_some_and(|e| e.animando(t))
            || t - self.t_agregado < (PUNTO_MS + 50) * MS
            || t - self.t_hover < (HOVER_MS + 50) * MS
            || t - self.t_reloj < (RELOJ_MS + 50) * MS
            || t - self.t_actividad < CURSOR_ACTIVO_MS * MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estado() -> Estado {
        Estado::new(Paleta::desde_css(""))
    }

    #[test]
    fn bezier_va_de_cero_a_uno_y_sale_rapido() {
        assert!(bezier(0.33, 1.0, 0.68, 1.0, 0.0).abs() < 1e-4);
        assert!((bezier(0.33, 1.0, 0.68, 1.0, 1.0) - 1.0).abs() < 1e-4);
        assert!(bezier(0.33, 1.0, 0.68, 1.0, 0.5) > 0.8);
    }

    #[test]
    fn quieto_y_vacio_no_pide_cuadros() {
        let mut e = estado();
        assert!(
            e.animando(0),
            "sin primer cuadro, la entrada está pendiente"
        );
        e.t_entrada = Some(0);
        let t = 30_000 * MS;
        assert!(!e.animando(t));
        e.aplicar(Cambio::Agregar { campo: Campo::al_final(1), t });
        assert!(e.animando(t + 1_000 * MS), "el cursor late mientras pasa algo");
        assert!(!e.animando(t + (CURSOR_ACTIVO_MS + 1_000) * MS), "y después queda fijo");
    }

    #[test]
    fn la_salida_queda_declarada_desde_el_acierto() {
        let mut e = estado();
        e.t_entrada = Some(0);
        let t = 5_000 * MS;
        e.aplicar(Cambio::Acierto { t });
        assert_eq!(e.t_salida(), Some(t + DESTELLO_MS * MS));
        assert!(e.opacidad(t + DESTELLO_MS * MS) > 0.999);
        assert!(e.opacidad(t + (DESTELLO_MS + SALIDA_MS) * MS) < 1e-3);
        assert!(
            e.animando(t + (DESTELLO_MS + SALIDA_MS) * MS),
            "el último cuadro, en cero"
        );
    }

    #[test]
    fn con_una_salida_el_contenido_esta_siempre() {
        let mut e = estado();
        e.salida_nueva(7, 0);
        assert_eq!(e.duena(), Some(7));
        assert_eq!(
            e.presencia(7, 0),
            1.0,
            "sin fundido propio: lo cubre el de entrada"
        );
        e.aplicar(Cambio::Duena { id: 7, t: 100 * MS });
        assert_eq!(e.presencia(7, 100 * MS), 1.0);
        e.t_entrada = Some(0);
        assert!(!e.animando(10_000 * MS));
    }

    #[test]
    fn el_contenido_se_va_con_el_puntero_a_otra_salida() {
        let mut e = estado();
        e.salida_nueva(1, 0);
        e.salida_nueva(2, 0);
        assert_eq!(e.presencia(2, 0), 0.0, "la segunda empieza sin contenido");
        let t = 1_000 * MS;
        e.aplicar(Cambio::Duena { id: 2, t });
        assert_eq!(e.duena(), Some(2));
        assert!(e.animando(t + 100 * MS));
        let a = |e: &Estado, ms| (e.presencia(1, t + ms * MS), e.presencia(2, t + ms * MS));
        assert_eq!(a(&e, 0), (1.0, 0.0));
        let (uno, dos) = a(&e, 100);
        assert!(uno < 1.0 && dos > 0.0, "a mitad: las dos a medias");
        assert_eq!(a(&e, SALIDA_MS.max(ENTRADA_MS)), (0.0, 1.0));
        e.t_entrada = Some(0);
        assert!(!e.animando(t + (CURSOR_ACTIVO_MS + 1_000) * MS));
    }

    #[test]
    fn ida_y_vuelta_rapida_no_salta() {
        let mut e = estado();
        e.salida_nueva(1, 0);
        e.salida_nueva(2, 0);
        let t = 1_000 * MS;
        e.aplicar(Cambio::Duena { id: 2, t });
        let vuelta = t + 60 * MS;
        let antes = (e.presencia(1, vuelta), e.presencia(2, vuelta));
        e.aplicar(Cambio::Duena { id: 1, t: vuelta });
        let despues = (e.presencia(1, vuelta), e.presencia(2, vuelta));
        assert!((antes.0 - despues.0).abs() < 1e-6 && (antes.1 - despues.1).abs() < 1e-6);
        let fin = vuelta + 1_000 * MS;
        assert_eq!((e.presencia(1, fin), e.presencia(2, fin)), (1.0, 0.0));
    }

    #[test]
    fn una_duena_sin_superficie_la_toma_al_llegar() {
        let mut e = estado();
        e.salida_nueva(1, 0);
        e.aplicar(Cambio::Duena { id: 2, t: 0 });
        assert_eq!(
            e.presencia(1, 500 * MS),
            1.0,
            "la anterior no suelta todavía"
        );
        e.salida_nueva(2, 1_000 * MS);
        let fin = 3_000 * MS;
        assert_eq!((e.presencia(1, fin), e.presencia(2, fin)), (0.0, 1.0));
    }

    #[test]
    fn si_se_va_la_duena_nadie_queda_sin_campo() {
        let mut e = estado();
        e.salida_nueva(1, 0);
        e.salida_nueva(2, 0);
        e.salida_quitada(1, 0);
        assert_eq!(e.duena(), Some(2), "pasa sola a la que queda");
        assert_eq!(e.presencia(2, 1_000 * MS), 1.0);
        e.salida_quitada(2, 0);
        assert_eq!(e.duena(), None);
        assert_eq!(e.presencia(99, 0), 1.0, "una desconocida muestra todo");
    }

    #[test]
    fn el_cursor_late_y_despues_queda_fijo() {
        let mut e = estado();
        e.aplicar(Cambio::Vaciar { t: 0 });
        let t = 3_000 * MS;
        let a = e.cursor_alfa(t);
        assert!((0.0..=1.0).contains(&a));
        assert!(e.animando(t), "late mientras pasa algo");
        let tarde = (CURSOR_ACTIVO_MS + 1_000) * MS;
        assert_eq!(e.cursor_alfa(tarde), 1.0);
        e.t_entrada = Some(0);
        assert!(!e.animando(tarde), "quieto no pide cuadros");
    }

    #[test]
    fn el_aclarado_de_una_fila_sube_y_baja() {
        let mut e = estado();
        let t = 1_000 * MS;
        assert_eq!(e.hover_valor(Toque::Sesion, t), 0.0);
        e.aplicar(Cambio::Hover { que: Some(Toque::Sesion), t });
        assert_eq!(e.hover_valor(Toque::Sesion, t), 0.0);
        assert!((e.hover_valor(Toque::Sesion, t + HOVER_MS * MS) - 1.0).abs() < 1e-6);
        e.aplicar(Cambio::Hover { que: None, t: t + 500 * MS });
        assert!((e.hover_valor(Toque::Sesion, t + 500 * MS) - 1.0).abs() < 1e-6);
        assert_eq!(e.hover_valor(Toque::Sesion, t + (500 + HOVER_MS) * MS), 0.0);
    }

    #[test]
    fn el_fallo_tiñe_de_rojo_y_tipear_lo_saca() {
        let mut e = estado();
        e.aplicar(Cambio::Fallo { n: 1, t: 0 });
        assert_eq!(e.rojo.a, 1.0);
        e.aplicar(Cambio::Agregar { campo: Campo::al_final(1), t: 10 });
        assert_eq!(e.modo, Modo::Normal);
        assert_eq!(e.rojo.a, 0.0);
    }
}
