//! El globo de un agente al apuntar su cuota, en la barra y en el dock: el del dock para una app
//! (el marco y las medidas de `forma::menu`), con el nombre en negrita arriba y cada grupo de
//! modelos en su recuadro. Solo texto, en tres columnas: la ventana, lo que queda y cuándo se
//! renueva. Ninguna fila responde al puntero.

use morgan_motor::color::{Color, Paleta, con_alfa, pincel};
use morgan_motor::forma::marco;
use morgan_motor::forma::menu::{
    BORDE_Y_RELLENO, ENTRE, ENTRE_BLOQUES, FILA_Y, GLOBO_X, LISTA, PX, RADIO_RECUADRO, SOMBRA,
    TINTE_RECUADRO,
};
use morgan_motor::parley::Layout;
use morgan_motor::texto::{self, Textos};
use morgan_motor::vello::Scene;
use morgan_motor::vello::kurbo::{Affine, Rect, RoundedRect};
use morgan_motor::vello::peniko::Fill;

use crate::cuotas::{Marca, Vista};
use morgan_motor::vello::kurbo::Point;
use morgan_motor::vello::peniko::{Brush, Gradient};

/// El pincel del logo de un agente (`l`, su glifo armado): en `error` bajo el umbral; si no, el
/// color de su marca o, sin marca, `base`. Todo con `alfa` encima (lo que descansa, lo atenuado).
pub fn pincel_logo(v: &Vista, l: &Layout<u8>, base: Color, alfa: f32, p: &Paleta) -> Brush {
    let con = |c: &Color| pincel(&con_alfa(c, c[3] * alfa));
    if v.alerta {
        return con(&p.error).into();
    }
    match v.agente.marca() {
        None => con(&base).into(),
        Some(Marca::Color(c)) => con(&c).into(),
        Some(Marca::Degrade(cs)) => {
            let [x0, y0, x1, y1] = texto::tinta(l).unwrap_or([0.0, 0.0, 1.0, 1.0]);
            Gradient::new_linear(Point::new(x0, y0), Point::new(x1, y1))
                .with_stops([con(&cs[0]), con(&cs[1]), con(&cs[2])].as_slice())
                .into()
        }
    }
}

/// El tinte del canal de la raya de una cuota (`outline_variant`), en la barra y en el dock.
pub const CANAL: f32 = 0.6;

const ROL: u8 = 0;
/// Lo atenuado (de cuándo es el dato, cuándo se renueva): como en las filas del centro.
const ATENUADO: f32 = 0.5;

struct Fila {
    nombre: Layout<u8>,
    porcentaje: Layout<u8>,
    renueva: Option<Layout<u8>>,
    alerta: bool,
    apagada: bool,
}

struct Bloque {
    /// El nombre del grupo («otros modelos»); el principal va sin.
    nombre: Option<Layout<u8>>,
    filas: Vec<Fila>,
}

pub struct Globo {
    titulo: Layout<u8>,
    hace: Option<Layout<u8>>,
    bloques: Vec<Bloque>,
    alto_fila: f64,
    /// El ancho de cada columna (la ventana, lo que queda, la renovación), en lógicos.
    columnas: [f64; 3],
    /// El globo sin la sombra, en lógicos.
    pub caja: (f64, f64),
}

impl Globo {
    pub fn armar(t: &mut Textos, v: &Vista, escala: f32) -> Self {
        let e = f64::from(escala);
        let linea =
            |t: &mut Textos, s: &str, peso: f32| t.armar_con_peso(&[(s, ROL)], PX, peso, escala);
        let ancho = |l: &Layout<u8>| texto::caja(l).0 / e;
        let titulo = linea(t, v.agente.nombre(), 700.0);
        let hace = v.hace.as_deref().map(|h| linea(t, h, 400.0));
        let alto_fila = FILA_Y * 2.0 + (texto::alto_de_linea(&titulo) / e).ceil();
        let bloques: Vec<Bloque> = v
            .grupos
            .iter()
            .map(|g| Bloque {
                nombre: g.nombre.as_deref().map(|n| linea(t, n, 400.0)),
                filas: g
                    .filas
                    .iter()
                    .map(|f| Fila {
                        nombre: linea(t, &f.nombre, 400.0),
                        porcentaje: linea(t, &f.porcentaje, 700.0),
                        renueva: (!f.renueva.is_empty()).then(|| linea(t, &f.renueva, 400.0)),
                        alerta: f.alerta,
                        apagada: f.apagada,
                    })
                    .collect(),
            })
            .collect();
        let mut columnas = [0.0_f64; 3];
        for f in bloques.iter().flat_map(|b| &b.filas) {
            columnas[0] = columnas[0].max(ancho(&f.nombre));
            columnas[1] = columnas[1].max(ancho(&f.porcentaje));
            columnas[2] = columnas[2].max(f.renueva.as_ref().map_or(0.0, ancho));
        }
        let filas_w = columnas[0]
            + ENTRE
            + columnas[1]
            + if columnas[2] > 0.0 {
                ENTRE + columnas[2]
            } else {
                0.0
            };
        let arriba_w = ancho(&titulo) + hace.as_ref().map_or(0.0, |h| ENTRE + ancho(h));
        let grupos_w = bloques
            .iter()
            .filter_map(|b| b.nombre.as_ref().map(ancho))
            .fold(0.0, f64::max);
        let w = (filas_w.max(arriba_w).max(grupos_w) + 2.0 * GLOBO_X).ceil();
        let mut h = 2.0 * BORDE_Y_RELLENO + alto_fila;
        for b in &bloques {
            if b.nombre.is_some() {
                h += ENTRE_BLOQUES + alto_fila;
            }
            h += ENTRE_BLOQUES + 2.0 * LISTA + b.filas.len() as f64 * alto_fila;
        }
        Globo {
            titulo,
            hace,
            bloques,
            alto_fila,
            columnas,
            caja: (w, h.ceil()),
        }
    }

    /// El tamaño de la superficie, con la sombra.
    pub fn tam(&self) -> (u32, u32) {
        (
            (self.caja.0 + 2.0 * SOMBRA).ceil() as u32,
            (self.caja.1 + 2.0 * SOMBRA).ceil() as u32,
        )
    }

    /// En una superficie de `tam()`, con la caja a `SOMBRA` de cada borde.
    pub fn pintar(&self, s: &mut Scene, p: &Paleta, opacidad: f32, escala: f64) {
        s.reset();
        let tr = Affine::scale(escala);
        let (w, _) = self.caja;
        let caja = Rect::new(SOMBRA, SOMBRA, SOMBRA + self.caja.0, SOMBRA + self.caja.1);
        marco(s, tr, escala, p, opacidad, caja);
        let atenuado = con_alfa(&p.on_surface, p.on_surface[3] * ATENUADO);
        // Cada texto en un píxel entero del buffer, centrado en su fila.
        let escribir = |s: &mut Scene, l: &Layout<u8>, x: f64, y: f64, c: Color| {
            let alto = texto::alto_de_linea(l);
            let px = (x * escala).round();
            let py = (y * escala + (self.alto_fila * escala - alto) / 2.0).floor();
            texto::dibujar_en(s, l, Affine::translate((px, py)), |_| c, 1.0);
        };
        let ancho = |l: &Layout<u8>| texto::caja(l).0 / escala;
        let x0 = caja.x0 + GLOBO_X;
        let x1 = caja.x0 + w - GLOBO_X;
        let mut y = caja.y0 + BORDE_Y_RELLENO;
        escribir(s, &self.titulo, x0, y, p.on_surface);
        if let Some(h) = &self.hace {
            escribir(s, h, x1 - ancho(h), y, atenuado);
        }
        y += self.alto_fila;
        let wr = self.columnas[2];
        let fin_porcentaje = if wr > 0.0 { x1 - wr - ENTRE } else { x1 };
        for b in &self.bloques {
            if let Some(n) = &b.nombre {
                y += ENTRE_BLOQUES;
                escribir(s, n, x0, y, p.on_surface_variant);
                y += self.alto_fila;
            }
            y += ENTRE_BLOQUES;
            let alto = 2.0 * LISTA + b.filas.len() as f64 * self.alto_fila;
            s.fill(
                Fill::NonZero,
                tr,
                pincel(&con_alfa(&p.on_surface, p.on_surface[3] * TINTE_RECUADRO)),
                None,
                &RoundedRect::new(
                    caja.x0 + BORDE_Y_RELLENO,
                    y,
                    caja.x0 + w - BORDE_Y_RELLENO,
                    y + alto,
                    RADIO_RECUADRO,
                ),
            );
            let mut fy = y + LISTA;
            for f in &b.filas {
                let nombre = if f.alerta { p.error } else { p.on_surface };
                let porcentaje = if f.alerta {
                    p.error
                } else if f.apagada {
                    atenuado
                } else {
                    p.tertiary
                };
                escribir(s, &f.nombre, x0, fy, nombre);
                escribir(
                    s,
                    &f.porcentaje,
                    fin_porcentaje - ancho(&f.porcentaje),
                    fy,
                    porcentaje,
                );
                if let Some(r) = &f.renueva {
                    escribir(s, r, x1 - ancho(r), fy, atenuado);
                }
                fy += self.alto_fila;
            }
            y += alto;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cuotas::{Agente, Fila as FilaV, Grupo};

    fn fila(nombre: &str, porcentaje: &str, renueva: &str) -> FilaV {
        FilaV {
            nombre: nombre.into(),
            porcentaje: porcentaje.into(),
            renueva: renueva.into(),
            alerta: false,
            apagada: false,
        }
    }

    fn vista(grupos: Vec<Grupo>, hace: Option<&str>) -> Vista {
        Vista {
            agente: Agente::Gemini,
            tiempo: "2h03".into(),
            fraccion: Some(0.96),
            alerta: false,
            viejo: hace.is_some(),
            hace: hace.map(Into::into),
            grupos,
        }
    }

    #[test]
    fn cada_grupo_aparte_suma_su_nombre_y_su_recuadro() {
        let principal = Grupo {
            nombre: None,
            filas: vec![
                fila("5 h", "96%", "󰑓 2h03"),
                fila("semana", "13%", "󰑓 3d21"),
            ],
        };
        let uno = Globo::armar(
            &mut Textos::new(),
            &vista(vec![principal.clone()], None),
            1.0,
        );
        let otros = Grupo {
            nombre: Some("otros modelos".into()),
            filas: vec![fila("5 h", "100%", "")],
        };
        let dos = Globo::armar(
            &mut Textos::new(),
            &vista(vec![principal, otros], None),
            1.0,
        );
        let extra = 2.0 * ENTRE_BLOQUES + 2.0 * LISTA + 2.0 * uno.alto_fila;
        assert_eq!(dos.caja.1, (uno.caja.1 + extra).ceil());
    }

    #[test]
    fn el_dato_viejo_ensancha_el_titulo_y_no_las_filas() {
        let g = || Grupo {
            nombre: None,
            filas: vec![fila("30 d", "59%", "󰑓 11d")],
        };
        let mut t = Textos::new();
        let fresco = Globo::armar(&mut t, &vista(vec![g()], None), 1.0);
        let viejo = Globo::armar(&mut t, &vista(vec![g()], Some("hace 3 d")), 1.0);
        assert!(viejo.caja.0 >= fresco.caja.0);
        assert_eq!(viejo.caja.1, fresco.caja.1, "va en la línea del nombre");
        assert_eq!(viejo.tam().0 as f64, (viejo.caja.0 + 2.0 * SOMBRA).ceil());
    }
}
