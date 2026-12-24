//! La disposición del bloqueo y del greeter: tarjetas en columnas (boceto N, Roberto,
//! 2026-12-21). Es solo geometría, sin dibujo ni estado: qué tarjetas hay, cuánto mide cada una
//! y dónde cae. La escala es cerrada (letras 14, 18, 24 y 48; relleno 20; espacio entre
//! tarjetas 12 y entre filas 8; filas de 56) y vive acá, en un solo lugar; los tests fijan que
//! ninguna tarjeta se pisa y que la separación es siempre la misma.
//!
//! Las medidas son las del boceto, sobre una pantalla de referencia de 1600×900 lógicos;
//! `factor` agranda o achica el bloque entero según la pantalla real, sin tocar la escala.

/// Lo que mide el bloque en la pantalla de referencia.
pub const REF_ANCHO: f32 = 1600.0;
pub const REF_ALTO: f32 = 900.0;

pub const ANCHO_COL: f32 = 360.0;
/// Entre tarjetas, en las dos direcciones.
pub const ESPACIO: f32 = 12.0;
/// Del borde de una tarjeta a lo de adentro.
pub const RELLENO: f32 = 20.0;
/// Entre dos filas, y entre la caja de la clave y la primera cuenta.
pub const ESPACIO_FILA: f32 = 8.0;
pub const FILA: f32 = 56.0;
/// El cuadrado de ícono o inicial de una fila.
pub const ICONO_CAJA: f32 = 40.0;
pub const ICONO: f32 = 22.0;
pub const AVATAR: f32 = 64.0;
pub const RADIO_TARJETA: f32 = 8.0;
pub const RADIO_FILA: f32 = 4.0;
/// Una fila de calendario.
pub const DIA: f32 = 36.0;
/// La carátula del reproductor (la del centro de control).
pub const CARATULA: f32 = 72.0;

pub const T_ETIQUETA: f32 = 14.0;
pub const T_CUERPO: f32 = 18.0;
pub const T_TITULO: f32 = 24.0;
pub const T_RELOJ: f32 = 48.0;

/// Entre el título de una tarjeta (la etiqueta en versalitas) y su contenido.
const BAJO_ETIQUETA: f32 = 12.0;
/// Entre la hora y la fecha.
const HORA_FECHA: f32 = 8.0;
/// Entre la cabecera de la cuenta y la caja de la clave.
const BAJO_CABECERA: f32 = 20.0;

/// El alto de la caja de una línea de texto de `px`: lo que ocupa en la tarjeta y adentro de
/// lo que el dibujo centra el texto.
pub fn linea(px: f32) -> f32 {
    (px * 1.25).ceil()
}

/// `n` filas apiladas con el espacio de fila entre ellas.
pub fn filas(n: u8) -> f32 {
    match n {
        0 => 0.0,
        n => n as f32 * FILA + (n - 1) as f32 * ESPACIO_FILA,
    }
}

/// Cada tarjeta que puede haber. Lo que varía con los datos (cuántas cuentas, cuántas semanas
/// tiene el mes) va en la variante, porque el alto depende de eso y de nada más.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pieza {
    /// Hora y fecha.
    Reloj,
    /// El mes: una fila de iniciales de día, `semanas` filas de días y, debajo, los próximos
    /// eventos de la agenda.
    Calendario { semanas: u8, eventos: u8 },
    Clima,
    /// La cuenta con la clave; las `otras` cuentas, abajo, como filas.
    Cuenta { otras: u8 },
    Sesion,
    Energia,
    /// Wi-Fi, batería y teclado: una fila cada uno.
    Estado { filas: u8 },
    Reproduccion,
    Avisos { filas: u8 },
}

impl Pieza {
    pub fn alto(self) -> f32 {
        let con_etiqueta = |n: u8| RELLENO + linea(T_ETIQUETA) + BAJO_ETIQUETA + filas(n) + RELLENO;
        match self {
            Pieza::Reloj => {
                RELLENO + linea(T_RELOJ) + HORA_FECHA + linea(T_CUERPO) + RELLENO
            }
            Pieza::Calendario { semanas, eventos } => {
                let proximos = if eventos == 0 {
                    0.0
                } else {
                    ESPACIO_FILA + filas(eventos)
                };
                RELLENO
                    + linea(T_ETIQUETA)
                    + BAJO_ETIQUETA
                    + (1 + semanas as u32) as f32 * DIA
                    + proximos
                    + RELLENO
            }
            // La carátula con los textos y, debajo, los tres botones.
            Pieza::Reproduccion => {
                RELLENO
                    + linea(T_ETIQUETA)
                    + BAJO_ETIQUETA
                    + CARATULA
                    + ESPACIO_FILA
                    + ICONO_CAJA
                    + RELLENO
            }
            Pieza::Cuenta { otras } => {
                let abajo = if otras == 0 {
                    0.0
                } else {
                    ESPACIO_FILA + filas(otras)
                };
                RELLENO + AVATAR + BAJO_CABECERA + FILA + abajo + RELLENO
            }
            Pieza::Clima | Pieza::Sesion => con_etiqueta(1),
            Pieza::Energia => con_etiqueta(3),
            Pieza::Estado { filas } | Pieza::Avisos { filas } => con_etiqueta(filas),
        }
    }
}

/// La caja de la clave dentro de la tarjeta de la cuenta `caja`.
pub fn clave(caja: Caja) -> Caja {
    Caja {
        x: caja.x + RELLENO,
        y: caja.y + RELLENO + AVATAR + BAJO_CABECERA,
        w: caja.w - 2.0 * RELLENO,
        h: FILA,
    }
}

/// La fila de la `i`-ésima de las otras cuentas, a 8 de la caja de la clave.
pub fn otra(caja: Caja, i: usize) -> Caja {
    let c = clave(caja);
    Caja {
        y: c.abajo() + ESPACIO_FILA + i as f32 * (FILA + ESPACIO_FILA),
        ..c
    }
}

/// Un rectángulo en píxeles lógicos, con el origen arriba a la izquierda de la pantalla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caja {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Caja {
    pub fn der(&self) -> f32 {
        self.x + self.w
    }

    pub fn abajo(&self) -> f32 {
        self.y + self.h
    }

    /// Si dos cajas comparten área (compartir solo un borde no cuenta).
    #[cfg(test)]
    fn pisa(&self, o: &Caja) -> bool {
        self.x < o.der() && o.x < self.der() && self.y < o.abajo() && o.y < self.abajo()
    }
}

/// Qué va en cada columna, de arriba abajo. Las columnas van de izquierda a derecha.
pub type Columnas = Vec<Vec<Pieza>>;

/// El bloqueo (boceto G con el orden del 2026-12-21): la hora y el calendario con el clima, la
/// cuenta con la energía y el estado debajo, y lo familiar (reproducción y avisos) a la derecha.
pub fn bloqueo(semanas: u8, eventos: u8, estado: u8, avisos: u8) -> Columnas {
    vec![
        vec![Pieza::Reloj, Pieza::Calendario { semanas, eventos }, Pieza::Clima],
        vec![
            Pieza::Cuenta { otras: 0 },
            Pieza::Energia,
            Pieza::Estado { filas: estado },
        ],
        vec![Pieza::Reproduccion, Pieza::Avisos { filas: avisos }],
    ]
}

/// El greeter (boceto N): hora y calendario; cuenta (con las otras cuentas adentro) y sesión;
/// estado y energía.
pub fn greeter(semanas: u8, otras: u8, estado: u8) -> Columnas {
    vec![
        vec![Pieza::Reloj, Pieza::Calendario { semanas, eventos: 0 }],
        vec![Pieza::Cuenta { otras }, Pieza::Sesion],
        vec![Pieza::Estado { filas: estado }, Pieza::Energia],
    ]
}

/// Lo máximo que se agranda el bloque (Roberto, 2026-12-21: con ×2 se veía gigante y con ×1,25 aún grande).
const FACTOR_MAX: f32 = 1.0;

/// Cuánto se agranda (o achica) el bloque entero en una pantalla de `ancho` × `alto` lógicos.
/// Sigue al lado más justo, nunca pasa de 1 ni baja de 0,75.
pub fn factor(ancho: f32, alto: f32) -> f32 {
    (alto / REF_ALTO).min(ancho / REF_ANCHO).clamp(0.75, FACTOR_MAX)
}

/// Lo que mide el bloque sin escalar: ancho y alto de la columna más alta.
pub fn medida(cols: &Columnas) -> (f32, f32) {
    let ancho = cols.len() as f32 * ANCHO_COL + cols.len().saturating_sub(1) as f32 * ESPACIO;
    let alto = cols
        .iter()
        .map(|c| {
            c.iter().map(|p| p.alto()).sum::<f32>() + c.len().saturating_sub(1) as f32 * ESPACIO
        })
        .fold(0.0, f32::max);
    (ancho, alto)
}

/// Dónde cae cada tarjeta, en el orden de `cols` (columna por columna), con el bloque
/// centrado en una pantalla de `ancho` × `alto` lógicos. Con `k` se escala todo el bloque:
/// las medidas de la escala no cambian, solo se multiplican.
pub fn colocar(cols: &Columnas, ancho: f32, alto: f32, k: f32) -> Vec<(Pieza, Caja)> {
    let (bw, bh) = medida(cols);
    let x0 = (ancho - bw * k) / 2.0;
    let y0 = ((alto - bh * k) / 2.0).max(0.0);
    let mut fuera = Vec::new();
    for (i, col) in cols.iter().enumerate() {
        let x = x0 + i as f32 * (ANCHO_COL + ESPACIO) * k;
        let mut y = y0;
        for &p in col {
            let h = p.alto() * k;
            fuera.push((
                p,
                Caja {
                    x,
                    y,
                    w: ANCHO_COL * k,
                    h,
                },
            ));
            y += h + ESPACIO * k;
        }
    }
    fuera
}

#[cfg(test)]
mod tests {
    use super::*;

    fn todas() -> Vec<Columnas> {
        vec![
            bloqueo(5, 0, 3, 2),
            bloqueo(6, 2, 4, 3),
            greeter(5, 2, 3),
            greeter(6, 0, 2),
        ]
    }

    #[test]
    fn ninguna_tarjeta_pisa_a_otra() {
        for cols in todas() {
            let cajas = colocar(&cols, 1600.0, 900.0, 1.0);
            for (i, (_, a)) in cajas.iter().enumerate() {
                for (_, b) in &cajas[i + 1..] {
                    assert!(!a.pisa(b), "{a:?} pisa a {b:?}");
                }
            }
        }
    }

    #[test]
    fn entre_tarjetas_hay_siempre_el_mismo_espacio() {
        for cols in todas() {
            for k in [0.75, 1.0, 1.5, 2.0] {
                let cajas = colocar(&cols, 3200.0, 1800.0, k);
                let mut n = 0;
                for col in &cols {
                    let propias = &cajas[n..n + col.len()];
                    n += col.len();
                    for par in propias.windows(2) {
                        let hueco = par[1].1.y - par[0].1.abajo();
                        assert!(
                            (hueco - ESPACIO * k).abs() < 0.01,
                            "hueco {hueco} con k {k}"
                        );
                    }
                }
                for par in cajas.windows(2) {
                    // Las primeras de dos columnas vecinas están a un espacio de distancia.
                    if (par[0].1.x - par[1].1.x).abs() > 1.0 {
                        let hueco = par[1].1.x - par[0].1.der();
                        assert!((hueco - ESPACIO * k).abs() < 0.01, "hueco {hueco}");
                    }
                }
            }
        }
    }

    #[test]
    fn el_bloque_queda_centrado_y_dentro_de_la_pantalla_de_referencia() {
        for cols in todas() {
            let (bw, bh) = medida(&cols);
            assert!(bw <= REF_ANCHO && bh <= REF_ALTO, "{bw}x{bh} no entra");
            let cajas = colocar(&cols, REF_ANCHO, REF_ALTO, 1.0);
            let izq = cajas.iter().map(|(_, c)| c.x).fold(f32::MAX, f32::min);
            let der = cajas.iter().map(|(_, c)| c.der()).fold(0.0, f32::max);
            assert!((izq - (REF_ANCHO - der)).abs() < 0.01);
            let arriba = cajas.iter().map(|(_, c)| c.y).fold(f32::MAX, f32::min);
            let abajo = cajas.iter().map(|(_, c)| c.abajo()).fold(0.0, f32::max);
            assert!((arriba - (REF_ALTO - abajo)).abs() < 0.01);
        }
    }

    #[test]
    fn las_alturas_salen_de_la_escala_y_dan_los_numeros_del_boceto() {
        // La cuenta con dos cuentas más abajo (boceto N): 20 + 64 + 20 + 56 + 8 + 120 + 20.
        assert_eq!(Pieza::Cuenta { otras: 2 }.alto(), 308.0);
        // Sin otras cuentas no queda hueco abajo.
        assert_eq!(Pieza::Cuenta { otras: 0 }.alto(), 180.0);
        // Una lista de tres filas con su etiqueta.
        assert_eq!(Pieza::Energia.alto(), 20.0 + 18.0 + 12.0 + 184.0 + 20.0);
        assert_eq!(filas(1), FILA);
        assert_eq!(filas(3), 3.0 * FILA + 2.0 * ESPACIO_FILA);
    }

    #[test]
    fn el_factor_sigue_al_lado_mas_justo_y_tiene_tope() {
        assert_eq!(factor(1600.0, 900.0), 1.0);
        assert_eq!(factor(3200.0, 1800.0), 1.0);
        assert_eq!(factor(5120.0, 2880.0), 1.0);
        assert!((factor(1366.0, 768.0) - 768.0 / 900.0).abs() < 1e-6);
        assert_eq!(factor(800.0, 450.0), 0.75);
        // Una pantalla ancha y baja se rige por el alto.
        assert_eq!(factor(3440.0, 900.0), 1.0);
    }
}
