//! Una salida entera en una `Scene` de vello: fondo, reloj, fecha, campo y aviso, a partir del
//! `Estado` y del instante del cuadro. Las medidas y los colores son los de la versión con GTK
//! (`vista.rs`, `lienzo.rs`, `estilo.css`); lo que GTK hacía con su blur se aproxima:
//!
//! - las sombras del campo, con el rectángulo redondeado desenfocado de vello (el mismo
//!   modelo que el `box-shadow` de GTK);
//! - el brillo de la onda (un blur de 4 sobre el trazo), con dos trazos más anchos y tenues;
//! - la sombra del texto (`text-shadow`) todavía no está.

use std::collections::HashMap;
use std::f32::consts::PI;

use vello::Scene;
use vello::kurbo::{Affine, BezPath, Cap, Circle, Join, Point, Rect, RoundedRect, Stroke};
use vello::peniko::{BlendMode, Fill, Gradient, ImageBrush, ImageData, ImageQuality};

use crate::caracteres;
use crate::eleccion::{Eleccion, Paso, Que, Zona};
use crate::escena::*;
use crate::hundido::{self, Hundido};
use crate::sombra::Sombra;
use crate::texto;
use morgan_ipc::bloqueo::Escritura;
use morgan_motor::color::pincel;

pub(crate) const BORDE: f64 = 2.0;
const RADIO: f64 = 4.0;
const ONDA_X0: f32 = 18.0;
const ONDA_X1: f32 = ANCHO - 18.0;

const BX: f32 = 1.0;
const BY: f32 = 1.0;
const BW: f32 = ANCHO - 2.0;
const BH: f32 = ALTO - 2.0;
pub(crate) const PERIMETRO: f32 = 2.0 * (BW + BH);

/// Dónde va el centro de cada pieza: tantos píxeles arriba del centro de la salida
/// (`en()` de `vista.rs`).
const Y_RELOJ: f64 = 170.0;
const Y_FECHA: f64 = 70.0;
pub const Y_CAMPO: f64 = -50.0;
const Y_AVISO: f64 = -105.0;

/// Roles de la paleta para el pincel del texto.
pub const ROL_PRIMARY: u8 = 0;
pub const ROL_TERTIARY: u8 = 1;
pub const ROL_VARIANTE: u8 = 2;
pub const ROL_TEXTO: u8 = 3;

pub fn rol(p: &Paleta, r: u8) -> Color {
    match r {
        ROL_PRIMARY => p.primary,
        ROL_TERTIARY => p.tertiary,
        ROL_VARIANTE => p.on_surface_variant,
        _ => p.on_surface,
    }
}

/// Los textos armados de una salida. Se rehacen cuando cambia la versión del estado.
pub struct Rotulos {
    pub version: u64,
    /// Hora, dos puntos y minutos, cada uno aparte como las etiquetas de GTK: juntos,
    /// JetBrains Mono sube los dos puntos entre números (`calt`) y quedaban más arriba.
    pub reloj: [parley::Layout<u8>; 3],
    pub fecha: parley::Layout<u8>,
    pub aviso: Option<parley::Layout<u8>>,
    /// Las sombras de las tres piezas del reloj, la fecha y el aviso, en ese orden; las pone
    /// el render (necesitan la GPU).
    pub sombras: [Vec<(Sombra, f64)>; 5],
    /// El texto del campo y su layout: cambia poco, se guarda el último.
    pub campo: Option<(String, parley::Layout<u8>)>,
    /// Los de la escritura `symbols`, armados la primera vez que salen.
    pub glifos: HashMap<char, parley::Layout<u8>>,
    /// La sombra y la luz de adentro del campo (`hundido.rs`), en píxeles del buffer.
    pub hundido: Option<(ImageData, ImageData)>,
    /// Los textos de la elección del greeter, por texto, rol y tamaño.
    pub sueltos: HashMap<(String, u8, u32), parley::Layout<u8>>,
}

impl Rotulos {
    pub fn armar(t: &mut texto::Textos, e: &Estado, escala: f32) -> Self {
        let mut pieza =
            |s: &str, rol| t.armar_con_peso(&[(s, rol)], texto::pt(96.0), PESO_RELOJ, escala);
        let reloj = [
            pieza(&e.hora, ROL_PRIMARY),
            pieza(":", ROL_VARIANTE),
            pieza(&e.minutos, ROL_TERTIARY),
        ];
        let fecha = t.armar(&[(&e.fecha, ROL_VARIANTE)], texto::pt(20.0), escala);
        let aviso = if e.mayus {
            Some(format!("󰘲  {}", tr!("Bloq Mayús activado")))
        } else {
            e.aviso.clone()
        }
        .map(|a| t.armar(&[(&a, ROL_TEXTO)], texto::pt(13.0), escala));
        Rotulos {
            sombras: Default::default(),
            version: e.version_textos,
            reloj,
            fecha,
            aviso,
            campo: None,
            glifos: HashMap::new(),
            sueltos: HashMap::new(),
            hundido: HUNDIDO.map(|hd| {
                let (w, h) = (ANCHO as f64 - 2.0 * BORDE, ALTO as f64 - 2.0 * BORDE);
                hundido::hacer(w, h, RADIO - BORDE / 2.0, escala as f64, &hd)
            }),
        }
    }

    /// Lo que lleva sombra, en el orden de `sombras` y `SOMBRAS`.
    pub fn capas(&self) -> [Option<&parley::Layout<u8>>; 5] {
        let [h, d, m] = &self.reloj;
        [
            Some(h),
            Some(d),
            Some(m),
            Some(&self.fecha),
            self.aviso.as_ref(),
        ]
    }

    /// La versión incluye Bloq Mayús: cambia el aviso.
    pub fn version_de(e: &Estado) -> u64 {
        e.version_textos * 2 + e.mayus as u64
    }
}

/// El fondo ya desenfocado, como lo quiere vello.
pub struct Fondo {
    pub imagen: ImageData,
    pub achicada: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn pintar(
    s: &mut Scene,
    e: &Estado,
    rot: &mut Rotulos,
    textos: &mut texto::Textos,
    fondo: Option<&Fondo>,
    (ancho, alto): (u32, u32),
    escala: f64,
    presencia: f32,
    t: i64,
) {
    s.reset();
    let (w, h) = (ancho as f64, alto as f64);
    let todo = Rect::new(0.0, 0.0, w * escala, h * escala);
    let opacidad = e.opacidad(t);
    if opacidad <= 0.001 {
        return;
    }
    s.push_layer(
        Fill::NonZero,
        BlendMode::default(),
        opacidad,
        Affine::IDENTITY,
        &todo,
    );

    match fondo {
        Some(f) => {
            let (iw, ih) = (
                f.imagen.width as f64 * f.achicada,
                f.imagen.height as f64 * f.achicada,
            );
            let k = (w * escala / iw).max(h * escala / ih);
            let tr = Affine::translate(((w * escala - iw * k) / 2.0, (h * escala - ih * k) / 2.0))
                * Affine::scale(k * f.achicada);
            let brocha = ImageBrush::new(f.imagen.clone()).with_quality(ImageQuality::Medium);
            s.draw_image(&brocha, tr);
        }
        None => s.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            pincel(&e.paleta.surface),
            None,
            &todo,
        ),
    }

    // Lo de encima del fondo solo en la salida del puntero (`Presencia`).
    if presencia <= 0.001 {
        s.pop_layer();
        return;
    }
    let capa = presencia < 0.999;
    if capa {
        s.push_layer(
            Fill::NonZero,
            BlendMode::default(),
            presencia,
            Affine::IDENTITY,
            &todo,
        );
    }

    let (cx, cy) = (w * escala / 2.0, h * escala / 2.0);
    let color = |r| rol(&e.paleta, r);
    // El reloj es una fila de tres cajas centrada, como el `GtkBox` de antes. El medio píxel
    // sobrante va abajo y a la derecha, al revés que en la fecha: así coincide con la versión
    // con GTK (medido en el anidado; sin redondear, o hacia el otro lado, se corre).
    let total: f64 = rot.reloj.iter().map(|l| texto::caja(l).0).sum();
    let mut x = (cx - total / 2.0).round();
    let yr = cy - Y_RELOJ * escala;
    for (l, sm) in rot.reloj.iter().zip(&rot.sombras) {
        let (w, h) = texto::caja(l);
        let esq = (x, (yr - h / 2.0).round());
        con_relieve(s, l, sm, esq, color, Some(&RELIEVE_RELOJ), escala);
        x += w;
    }
    let esq = texto::esquina(&rot.fecha, cx, cy - Y_FECHA * escala);
    con_relieve(
        s,
        &rot.fecha,
        &rot.sombras[3],
        esq,
        color,
        Some(&RELIEVE_FECHA),
        escala,
    );
    if let Some(a) = &rot.aviso {
        let esq = texto::esquina(a, cx, cy - Y_AVISO * escala);
        con_relieve(s, a, &rot.sombras[4], esq, color, None, escala);
    }

    if let Some(el) = &e.eleccion {
        renglon(s, e, el, rot, textos, (cx, cy), escala, t);
    }

    // El campo en sus coordenadas: (0, 0) es su esquina, en píxeles lógicos.
    let origen = Affine::scale(escala)
        * Affine::translate((
            (w / 2.0 - ANCHO as f64 / 2.0).round(),
            (h / 2.0 - Y_CAMPO - ALTO as f64 / 2.0).round(),
        ));
    campo(s, e, rot, textos, origen, escala as f32, t);

    if capa {
        s.pop_layer();
    }
    s.pop_layer();
}

/// El volumen del texto: la «Q» de una muestra que eligió Roberto (2026-10-23), entre el
/// texto plano de antes y un biselado que fue demasiado. Un espesor de pocos píxeles hacia
/// abajo (copias oscuras apiladas), sombra en dos capas debajo de ese espesor (una fina y
/// pegada, una amplia), una copia clara apenas arriba (el filo) y la cara con un degradé
/// vertical, más clara arriba.
pub struct Relieve {
    /// (sigma, alfa, cuánto baja), en píxeles lógicos: sombras negras desenfocadas.
    pub sombras: &'static [(f32, f32, f64)],
    /// Cuántos píxeles de espesor (una copia oscura por píxel) y cuánto negro llevan.
    pub espesor: (u32, f32),
    /// Cuánto sube la copia clara y cuánto blanco lleva.
    pub filo: (f64, f32),
    /// Cuánto blanco arriba, cuánto negro abajo y entre qué fracciones del alto del texto.
    pub degrade: (f32, f32, f64, f64),
}

const PESO_RELOJ: f32 = 500.0;

pub const RELIEVE_RELOJ: Relieve = Relieve {
    sombras: &[(1.2, 0.55, 4.0), (10.0, 0.45, 6.0)],
    espesor: (2, 0.55),
    filo: (1.5, 0.6),
    degrade: (0.35, 0.12, 20.0 / 169.0, 150.0 / 169.0),
};

/// La fecha, con lo mismo en menor medida (y su grosor regular). Sin espesor ni filo: en una
/// letra chica, las copias corridas un píxel engordaban cada trazo. La profundidad la da una
/// sombra nítida justo debajo («F2», elegida por Roberto entre muestras, 2026-10-23).
pub const RELIEVE_FECHA: Relieve = Relieve {
    sombras: &[(0.5, 0.6, 1.0), (4.0, 0.35, 2.0)],
    espesor: (0, 0.0),
    filo: (0.0, 0.0),
    degrade: (0.2, 0.08, 20.0 / 169.0, 150.0 / 169.0),
};

/// El aviso queda plano, con el `text-shadow` de 3 px de antes.
const SOMBRA_AVISO: &[(f32, f32, f64)] = &[(1.5, 0.6, 0.0)];

/// Las sombras de cada capa de `Rotulos::capas`, en el mismo orden.
pub fn sombras_de(i: usize) -> &'static [(f32, f32, f64)] {
    match i {
        0..=2 => RELIEVE_RELOJ.sombras,
        3 => RELIEVE_FECHA.sombras,
        _ => SOMBRA_AVISO,
    }
}

const NEGRO: Color = [0.0, 0.0, 0.0, 1.0];

pub(crate) fn con_relieve(
    s: &mut Scene,
    l: &parley::Layout<u8>,
    sombras: &[(Sombra, f64)],
    (x, y): (f64, f64),
    color: impl Fn(u8) -> Color,
    relieve: Option<&Relieve>,
    escala: f64,
) {
    for (sm, baja) in sombras {
        let brocha = ImageBrush::new(sm.imagen.clone());
        let en = (x - sm.margen, y - sm.margen + baja * escala);
        s.draw_image(&brocha, Affine::translate(en));
    }
    let Some(r) = relieve else {
        texto::dibujar_en(s, l, Affine::translate((x, y)), color, 1.0);
        return;
    };
    let (espesor, negro) = r.espesor;
    for i in (1..=espesor).rev() {
        let en = Affine::translate((x, y + i as f64 * escala));
        texto::dibujar_en(s, l, en, |b| mezclar(&color(b), &NEGRO, negro), 1.0);
    }
    let (sube, blanco) = r.filo;
    if blanco > 0.0 {
        let en = Affine::translate((x, y - sube * escala));
        texto::dibujar_en(s, l, en, |b| mezclar(&color(b), &BLANCO, blanco), 1.0);
    }
    let (claro, oscuro, y0, y1) = r.degrade;
    let alto = l.height() as f64;
    texto::dibujar_con(s, l, Affine::translate((x, y)), |b| {
        let c = color(b);
        let (arriba, abajo) = (mezclar(&c, &BLANCO, claro), mezclar(&c, &NEGRO, oscuro));
        Gradient::new_linear((0.0, alto * y0), (0.0, alto * y1))
            .with_stops([pincel(&arriba), pincel(&abajo)].as_slice())
            .into()
    });
}

fn campo(
    s: &mut Scene,
    e: &Estado,
    rot: &mut Rotulos,
    textos: &mut texto::Textos,
    origen: Affine,
    escala: f32,
    t: i64,
) {
    let p = e.de_campo();
    let par = e.anillo.valor(t);
    let estilo = e.estilo;
    let tr = if estilo.sacudida {
        origen
            * Affine::translate((
                morgan_motor::curva::sacudida(seg(t - e.t_fallo) / 0.42) as f64,
                0.0,
            ))
    } else {
        origen
    };

    let (alfa, extra) = match e.modo {
        Modo::Fallo(_) if estilo.rojo => {
            let k = (-seg(t - e.t_fallo) / 0.38).exp();
            (BRILLO + (1.0 - BRILLO) * k, k)
        }
        Modo::Saliendo if estilo.destello => {
            let k = (-(seg(t - e.t_acierto) - 0.2).max(0.0) / 0.3).exp();
            (BRILLO + (1.0 - BRILLO) * k, 0.6 * k)
        }
        _ => (BRILLO, 0.0),
    };
    // Cada avance de la elección destella como un acierto.
    let (alfa, extra) = match e.eleccion.as_ref().and_then(|el| el.destellos.last()) {
        Some(&t0) if estilo.destello && t - t0 < 1500 * MS => {
            let k = (-(seg(t - t0) - 0.2).max(0.0) / 0.3).exp();
            (alfa.max(BRILLO + (1.0 - BRILLO) * k), extra.max(0.6 * k))
        }
        _ => (alfa, extra),
    };
    caja(
        s,
        tr,
        &p,
        &par,
        if e.papel.is_some() { None } else { Some(e.borde) },
        alfa,
        extra,
        rot.hundido.as_ref(),
        escala as f64,
    );

    if let Some(el) = &e.eleccion {
        ruedas(s, el, rot, textos, &p, tr, escala, t);
    }
    // Lo de la clave entra y sale con su paso; en el bloqueo, siempre a la vista.
    let clave = e.eleccion.as_ref().map_or((0.0, 1.0), |el| {
        let (dy, _, a) = el.capa(el.pasos().len() - 1, t);
        (dy, a)
    });
    if clave.1 <= 0.01 {
        cometas(s, e, tr, &par, t);
        return;
    }
    let capa = clave.1 < 0.999;
    if capa {
        s.push_layer(
            Fill::NonZero,
            BlendMode::default(),
            clave.1,
            tr,
            &Rect::new(
                -ANCHO as f64,
                -ALTO as f64,
                2.0 * ANCHO as f64,
                2.0 * ALTO as f64,
            ),
        );
    }
    let tr_anillo = tr;
    let tr = tr * Affine::translate((0.0, clave.0 as f64));

    let latido = e.latido().then(|| seg(t - e.t_modo));
    match estilo.escritura {
        Escritura::Onda => onda(s, tr, e, t, &par),
        Escritura::Puntos => caracteres::puntos(s, tr, &e.fila, t, latido, &p),
        Escritura::Fijo => caracteres::fijos(s, tr, &e.fila, &p),
        Escritura::Simbolos => {
            let glifos = &mut rot.glifos;
            caracteres::simbolos(s, tr, &e.fila, t, latido, &p, |s, g, x, y, esc, c| {
                let l = glifos.entry(g).or_insert_with(|| {
                    textos.armar(&[(&g.to_string(), ROL_TEXTO)], texto::pt(13.0), escala)
                });
                let centro = tr * Point::new(x as f64, y as f64);
                let en = Affine::translate(centro.to_vec2())
                    * Affine::scale(esc as f64)
                    * Affine::translate((-l.width() as f64 / 2.0, -l.height() as f64 / 2.0));
                texto::dibujar_en(s, l, en, |_| c, 1.0);
            });
        }
    }

    // El campo no lleva letras (Roberto, 2026-11-07): vacío invita a escribir, el fallo lo
    // dicen la sacudida, el rojo y las muescas. Solo «Verificando…» con la verificación en
    // «solo el borde», que si no, no tendría otra señal que el borde invertido.
    let texto = match e.modo {
        Modo::Verificando if !estilo.verificar.late() => Some(("Verificando…".to_owned(), 1.0)),
        _ => None,
    };
    if let Some((texto, a)) = texto
        && a > 0.01
    {
        if rot.campo.as_ref().is_none_or(|(t, _)| *t != texto) {
            let l = textos.armar(&[(&texto, ROL_TEXTO)], texto::pt(12.5), escala);
            rot.campo = Some((texto, l));
        }
        if let Some((_, l)) = &rot.campo {
            // En píxeles del buffer: el centro del campo, ya movido por la sacudida.
            let c = tr * Point::new(ANCHO as f64 / 2.0, ALTO as f64 / 2.0);
            texto::dibujar(s, l, c.x, c.y, |r| rol(&p, r), a);
        }
    }
    muescas(s, e, tr_anillo, &p, t);
    if capa {
        s.pop_layer();
    }
    cometas(s, e, tr_anillo, &par, t);
}

/// Una muesca roja por intento fallido, colgada del borde de abajo y centradas; la última
/// aparece cuando termina el golpe del fallo. Sobre el borde mismo no se distinguían: el
/// `error` de muchos temas es casi el `tertiary` del anillo.
fn muescas(s: &mut Scene, e: &Estado, tr: Affine, p: &Paleta, t: i64) {
    let n = e.fallos.min(MUESCAS_MAX);
    if n == 0 {
        return;
    }
    let aparece = acotar((seg(t - e.t_fallo) - 0.45) / 0.25, 0.0, 1.0);
    let y = ALTO as f64 + ALTO_MUESCA / 2.0;
    for i in 0..n {
        let a = if i + 1 == n { aparece } else { 1.0 };
        if a <= 0.01 {
            continue;
        }
        let x = ANCHO as f64 / 2.0 + (i as f64 - (n - 1) as f64 / 2.0) * PASO_MUESCA;
        let r = Rect::new(
            x - ANCHO_MUESCA / 2.0,
            y - ALTO_MUESCA / 2.0,
            x + ANCHO_MUESCA / 2.0,
            y + ALTO_MUESCA / 2.0,
        );
        s.draw_blurred_rounded_rect(tr, r, pincel(&con_alfa(&p.error, 0.7 * a)), 1.5, 4.0);
        s.fill(
            Fill::NonZero,
            tr,
            pincel(&con_alfa(&p.error, a)),
            None,
            &RoundedRect::from_rect(r, ALTO_MUESCA / 2.0),
        );
    }
}

const MUESCAS_MAX: u32 = 6;
const PASO_MUESCA: f64 = 20.0;
const ANCHO_MUESCA: f64 = 12.0;
const ALTO_MUESCA: f64 = 3.0;

/// Lo que recorre el borde: el giro de la verificación, las chispas, el destello del acierto
/// y los de cada avance de la elección.
fn cometas(s: &mut Scene, e: &Estado, tr: Affine, par: &[Color; 2], t: i64) {
    let estilo = e.estilo;
    if e.modo == Modo::Verificando && estilo.verificar.gira() {
        let edad = seg(t - e.t_modo);
        let cabeza = PERIMETRO * 0.25 + edad * 520.0;
        let entrada = acotar(edad / 0.15, 0.0, 1.0);
        cometa(s, tr, cabeza, 1.0, 120.0, 0.95 * entrada, par, 2.2);
        cometa(
            s,
            tr,
            cabeza + PERIMETRO / 2.0,
            1.0,
            120.0,
            0.95 * entrada,
            par,
            2.2,
        );
    }
    for c in &e.chispas {
        let f = seg(t - c.t0) / 0.55;
        if f > 1.0 {
            continue;
        }
        let d = 495.0 * ease_out(f);
        cometa(
            s,
            tr,
            c.s0 + c.dir * d,
            c.dir,
            44.0 * c.fuerza,
            (1.0 - f) * c.fuerza,
            par,
            2.0,
        );
    }
    let mut destellos: Vec<i64> = e
        .eleccion
        .as_ref()
        .map(|el| el.destellos.clone())
        .unwrap_or_default();
    if e.modo == Modo::Saliendo {
        destellos.push(e.t_acierto);
    }
    if !estilo.destello {
        return;
    }
    for t0 in destellos {
        let edad = seg(t - t0);
        let d = ease_out(edad / 0.26) * PERIMETRO / 2.0;
        let a = 1.0 - acotar((edad - 0.26) / 0.26, 0.0, 1.0);
        cometa(s, tr, BW / 2.0 + d, 1.0, d.max(8.0), a, par, 2.4);
        cometa(s, tr, BW / 2.0 - d, -1.0, d.max(8.0), a, par, 2.4);
    }
}

/// Dónde va cada pieza de la elección, en píxeles lógicos desde el borde de arriba del campo:
/// el nombre del paso justo arriba, el renglón de lo elegido más arriba.
const Y_ETIQUETA: f64 = 17.0;
pub const Y_RENGLON: f64 = 50.0;
/// Del «›» al texto de cada lado.
const X_RENGLON: f64 = 14.0;
/// Las flechas, desde cada borde del campo.
pub const X_FLECHA: f64 = 22.0;
/// Lo que se toca de cada flecha, desde el borde.
pub const ANCHO_FLECHA: f64 = 44.0;
/// Lo que corre una opción de la rueda al girar: más que el campo, para que salga entera.
const PASO_RUEDA: f64 = 300.0;

fn suelto<'a>(
    rot: &'a mut Rotulos,
    textos: &mut texto::Textos,
    txt: &str,
    r: u8,
    px: f32,
    escala: f32,
) -> &'a parley::Layout<u8> {
    rot.sueltos
        .entry((txt.to_owned(), r, (px * 100.0) as u32))
        .or_insert_with(|| textos.armar(&[(txt, r)], px, escala))
}

/// Un layout con su centro, o un borde, en `en` (píxeles del buffer), escalado alrededor de
/// ese punto.
fn poner(s: &mut Scene, l: &parley::Layout<u8>, en: Point, ancla: f64, k: f64, c: Color, a: f32) {
    let (w, h) = texto::caja(l);
    let tr = Affine::translate(en.to_vec2())
        * Affine::scale(k)
        * Affine::translate((-w * ancla, -h / 2.0));
    texto::dibujar_en(s, l, tr, |_| c, a);
}

/// El nombre de cada paso arriba del campo y, más arriba, lo elegido a los lados del «›»,
/// que queda en el centro de la salida, bajo los «:» del reloj.
#[allow(clippy::too_many_arguments)]
fn renglon(
    s: &mut Scene,
    e: &Estado,
    el: &Eleccion,
    rot: &mut Rotulos,
    textos: &mut texto::Textos,
    (cx, cy): (f64, f64),
    escala: f64,
    t: i64,
) {
    let p = &e.paleta;
    let esc = escala as f32;
    let arriba = cy - (Y_CAMPO + ALTO as f64 / 2.0) * escala;
    for (k, paso) in el.pasos().iter().enumerate() {
        let (dy, _, a) = el.capa(k, t);
        if a <= 0.01 {
            continue;
        }
        let nombre = match paso {
            Paso::Elegir(Que::Usuario) => tr!("usuario"),
            Paso::Elegir(Que::Sesion) => tr!("sesión"),
            Paso::Clave => tr!("contraseña"),
        };
        let l = suelto(rot, textos, nombre, ROL_PRIMARY, texto::pt(9.0), esc);
        // El rótulo de la clave es la voz del fallo: se tiñe de `error` y sacude con el campo.
        let (dx, c) = match paso {
            Paso::Clave => (
                if e.estilo.sacudida {
                    morgan_motor::curva::sacudida(seg(t - e.t_fallo) / 0.42) as f64 * escala
                } else {
                    0.0
                },
                mezclar(&p.primary, &p.error, e.rojo.valor(t)),
            ),
            _ => (0.0, p.primary),
        };
        let en = Point::new(
            cx + dx,
            arriba - Y_ETIQUETA * escala + (dy / 3.0) as f64 * escala,
        );
        poner(s, l, en, 0.5, 1.0, c, a);
    }

    let migas = el.migas(t);
    if migas.iter().all(Option::is_none) {
        return;
    }
    let y = arriba - Y_RENGLON * escala;
    let l = suelto(rot, textos, "›", ROL_PRIMARY, texto::pt(13.0), esc);
    poner(
        s,
        l,
        Point::new(cx, y),
        0.5,
        1.0,
        con_alfa(&p.primary, 0.45),
        1.0,
    );
    for (i, m) in migas.iter().enumerate() {
        let Some((txt, f)) = *m else { continue };
        let que = if i == 0 { Que::Usuario } else { Que::Sesion };
        let encima = el.encima == Some(Zona::Miga(que)) && el.miga_vuelve(que).is_some();
        let c = if encima { p.primary } else { p.on_surface };
        let l = suelto(rot, textos, txt, ROL_TEXTO, texto::pt(11.5), esc);
        let (x, ancla) = if i == 0 {
            (cx - X_RENGLON * escala, 1.0)
        } else {
            (cx + X_RENGLON * escala, 0.0)
        };
        let en = Point::new(x, y + (1.0 - f as f64) * 22.0 * escala);
        poner(
            s,
            l,
            en,
            ancla,
            0.7 + 0.3 * f as f64,
            c,
            acotar(f, 0.0, 1.0),
        );
    }
}

/// Las ruedas de los pasos de elegir, dentro del anillo: la opción elegida al centro, las
/// otras afuera (se ven solo al pasar), y las flechas a los costados.
#[allow(clippy::too_many_arguments)]
fn ruedas(
    s: &mut Scene,
    el: &Eleccion,
    rot: &mut Rotulos,
    textos: &mut texto::Textos,
    p: &Paleta,
    tr: Affine,
    escala: f32,
    t: i64,
) {
    let dentro = RoundedRect::new(
        BORDE,
        BORDE,
        ANCHO as f64 - BORDE,
        ALTO as f64 - BORDE,
        RADIO - BORDE / 2.0,
    );
    for (k, paso) in el.pasos().iter().enumerate() {
        let Paso::Elegir(que) = *paso else { continue };
        let (dy, esc, a) = el.capa(k, t);
        if a <= 0.01 {
            continue;
        }
        s.push_layer(Fill::NonZero, BlendMode::default(), a, tr, &dentro);
        let (cx, cy) = (ANCHO as f64 / 2.0, ALTO as f64 / 2.0 + dy as f64);
        let (lista, i) = el.lista(que);
        let pos = el.posicion(que, t);
        for (j, nombre) in lista.iter().enumerate() {
            let d = j as f32 - pos;
            let alfa = acotar(1.0 - d.abs(), 0.0, 1.0);
            if alfa <= 0.01 {
                continue;
            }
            let l = suelto(rot, textos, nombre, ROL_TEXTO, texto::pt(12.5), escala);
            let en = tr * Point::new(cx + d as f64 * PASO_RUEDA, cy);
            poner(s, l, en, 0.5, esc as f64, p.on_surface, alfa);
        }
        let activa = el.actual() == *paso;
        for (zona, x, glifo, puede) in [
            (Zona::Antes, X_FLECHA, "‹", i > 0),
            (
                Zona::Despues,
                ANCHO as f64 - X_FLECHA,
                "›",
                i + 1 < lista.len(),
            ),
        ] {
            let c = if activa && puede && el.encima == Some(zona) {
                p.primary
            } else {
                p.on_surface
            };
            let l = suelto(rot, textos, glifo, ROL_TEXTO, texto::pt(15.0), escala);
            let en = tr * Point::new(x, cy);
            poner(s, l, en, 0.5, esc as f64, c, if puede { 1.0 } else { 0.25 });
        }
        s.pop_layer();
    }
}

/// El brillo del anillo en reposo: el de todo el shell (con GTK era 0,45; Roberto,
/// 2026-10-23).
const BRILLO: f32 = 0.3;
/// Cuánto más grande que el de los paneles es el borde de la caja (sombra y glow).
const ESCALA_BORDE: f64 = 8.0 / 6.0;

/// `box-shadow` de GTK sobre el campo.
fn sombra(s: &mut Scene, tr: Affine, c: Color, dx: f64, dy: f64, spread: f64, blur: f64) {
    let r = Rect::new(0.0, 0.0, ANCHO as f64, ALTO as f64);
    morgan_motor::forma::sombra(s, tr, r, RADIO, c, (dx, dy), spread, blur);
}

/// El interior del campo, hundido: sobre un relleno casi negro una sombra suave no se ve,
/// así que la de arriba va cargada y la luz de abajo hace la otra mitad («H3», elegida por
/// Roberto entre muestras, 2026-10-23).
pub const HUNDIDO: Option<Hundido> = Some(Hundido {
    sombra: (5.0, 0.9, 3.0),
    luz: (1.2, 0.3, 1.2),
});

#[allow(clippy::too_many_arguments)]
fn caja(
    s: &mut Scene,
    tr: Affine,
    p: &Paleta,
    par: &[Color; 2],
    borde: Option<Borde>,
    alfa: f32,
    extra: f32,
    hundido: Option<&(ImageData, ImageData)>,
    escala: f64,
) {
    let (w, h) = (ANCHO as f64, ALTO as f64);
    // Los dos bordes son los de los paneles agrandados en la misma proporción: la caja es más
    // grande, y su sombra negra va con blur 8 donde la de los paneles va con 6.
    let blur = 5.0 * ESCALA_BORDE + 8.0 * extra as f64;
    let fuera = RoundedRect::new(0.0, 0.0, w, h, RADIO);
    let Some(borde) = borde else {
        papel(s, tr, p, par, alfa, blur, &fuera);
        return;
    };
    match borde {
        // El glow tenue de todo el shell, sin línea.
        Borde::Brillo => {
            sombra(s, tr, con_alfa(&par[1], alfa), 1.0, 1.0, 1.0, blur);
            sombra(s, tr, con_alfa(&par[0], alfa), -1.0, -1.0, 1.0, blur);
        }
        // La de los paneles, un poco más ancha (la caja es más grande); el color asoma solo
        // en el destello del error y del acierto.
        Borde::Sombra => {
            sombra(
                s,
                tr,
                [0.0, 0.0, 0.0, 0.5],
                0.0,
                0.0,
                1.0,
                6.0 * ESCALA_BORDE,
            );
            let destello = alfa - BRILLO;
            if destello > 0.0 {
                sombra(s, tr, con_alfa(&par[1], destello), 1.0, 1.0, 1.0, blur);
                sombra(s, tr, con_alfa(&par[0], destello), -1.0, -1.0, 1.0, blur);
            }
            sombra(s, tr, [0.0, 0.0, 0.0, 1.0], 0.0, 0.0, 1.0, 0.0);
        }
    }

    s.fill(
        Fill::NonZero,
        tr,
        pincel(&[0.0, 0.0, 0.0, 0.9]),
        None,
        &fuera,
    );
    s.fill(
        Fill::NonZero,
        tr,
        pincel(&con_alfa(&p.surface_container, 0.85)),
        None,
        &fuera,
    );

    if let Some((sombra, luz)) = hundido {
        // Las imágenes están en píxeles del buffer; `tr` ya escala.
        let en = tr * Affine::translate((BORDE, BORDE)) * Affine::scale(1.0 / escala);
        s.draw_image(&ImageBrush::new(sombra.clone()), en);
        s.draw_image(&ImageBrush::new(luz.clone()), en);
    }

    anillo_bicolor(s, tr, par, &fuera);
}

/// El campo de un tema claro: papel opaco, levantado del fondo por una sombra negra suave (un
/// halo de color alrededor de una caja clara la hacía brillar como un tubo fluorescente) y el
/// anillo con los acentos del tema, que se leen sobre el papel. El color asoma afuera solo en
/// el destello del error y del acierto, como en `Borde::Sombra`.
fn papel(s: &mut Scene, tr: Affine, p: &Paleta, par: &[Color; 2], alfa: f32, blur: f64, fuera: &RoundedRect) {
    sombra(s, tr, [0.0, 0.0, 0.0, 0.35], 0.0, 2.0, 0.0, 10.0);
    let destello = alfa - BRILLO;
    if destello > 0.0 {
        sombra(s, tr, con_alfa(&par[1], destello), 1.0, 1.0, 1.0, blur);
        sombra(s, tr, con_alfa(&par[0], destello), -1.0, -1.0, 1.0, blur);
    }
    s.fill(Fill::NonZero, tr, pincel(&p.surface), None, fuera);
    anillo_bicolor(s, tr, par, fuera);
}

/// El borde: arriba e izquierda con el primer color, abajo y derecha con el segundo; se juntan
/// en diagonal en las esquinas, como los bordes de GTK.
fn anillo_bicolor(s: &mut Scene, tr: Affine, par: &[Color; 2], fuera: &RoundedRect) {
    let (w, h) = (ANCHO as f64, ALTO as f64);
    let fuera = *fuera;
    let dentro = RoundedRect::new(BORDE, BORDE, w - BORDE, h - BORDE, RADIO - BORDE / 2.0);
    let mut anillo = BezPath::new();
    anillo.extend(vello::kurbo::Shape::path_elements(&fuera, 0.1));
    anillo.extend(vello::kurbo::Shape::path_elements(&dentro, 0.1));
    s.push_layer(Fill::EvenOdd, BlendMode::default(), 1.0, tr, &anillo);
    s.fill(Fill::NonZero, tr, pincel(&par[1]), None, &fuera.rect());
    let mut arriba = BezPath::new();
    arriba.move_to((0.0, 0.0));
    arriba.line_to((w, 0.0));
    arriba.line_to((w - BORDE, BORDE));
    arriba.line_to((BORDE, h - BORDE));
    arriba.line_to((0.0, h));
    arriba.close_path();
    s.fill(Fill::NonZero, tr, pincel(&par[0]), None, &arriba);
    s.pop_layer();
}

fn punto(s: f32) -> (f32, f32) {
    let mut s = s.rem_euclid(PERIMETRO);
    if s < BW {
        return (BX + s, BY);
    }
    s -= BW;
    if s < BH {
        return (BX + BW, BY + s);
    }
    s -= BH;
    if s < BW {
        return (BX + BW - s, BY + BH);
    }
    s -= BW;
    (BX, BY + BH - s)
}

/// La diagonal va suavizada para que la chispa no salte de color.
fn color_en(x: f32, y: f32, par: &[Color; 2]) -> Color {
    let t = acotar((x / ANCHO + y / ALTO) / 2.0, 0.0, 1.0);
    mezclar(&par[0], &par[1], ease_out(t))
}

fn circulo(s: &mut Scene, tr: Affine, x: f32, y: f32, r: f32, c: &Color) {
    let c0 = Circle::new((x as f64, y as f64), r as f64);
    s.fill(Fill::NonZero, tr, pincel(c), None, &c0);
}

#[allow(clippy::too_many_arguments)]
fn cometa(
    s: &mut Scene,
    tr: Affine,
    cabeza: f32,
    dir: f32,
    largo: f32,
    alfa: f32,
    par: &[Color; 2],
    grosor: f32,
) {
    if alfa <= 0.01 {
        return;
    }
    let pasos = (largo / 2.0).round().max(6.0) as usize;
    for i in (0..=pasos).rev() {
        let f = i as f32 / pasos as f32;
        let (x, y) = punto(cabeza - dir * f * largo);
        let c = mezclar(&color_en(x, y, par), &BLANCO, 0.45 * (1.0 - f));
        let a = alfa * (1.0 - f).powf(1.6);
        let r = grosor * (1.0 - 0.5 * f);
        circulo(s, tr, x, y, r * 2.6, &con_alfa(&c, a * 0.18));
        circulo(s, tr, x, y, r, &con_alfa(&c, a));
    }
}

fn onda(s: &mut Scene, tr: Affine, e: &Estado, t: i64, par: &[Color; 2]) {
    let vis = e.visible.valor(t);
    if vis < 0.01 {
        return;
    }
    let p = &e.de_campo();
    let (cx, cy) = (ANCHO / 2.0, ALTO / 2.0);
    let mitad = (ONDA_X1 - ONDA_X0) / 2.0;
    let reloj = seg(t) / LENTO_TECLA;
    let respira = 0.5 + 0.5 * (seg(t - e.t_modo) / (1.1 * LENTO_EVENTO) * 2.0 * PI).sin();
    let ondula = e.n > 0 && matches!(e.modo, Modo::Normal | Modo::Fallo(_));

    let mut camino = BezPath::new();
    let mut x = ONDA_X0;
    while x <= ONDA_X1 + 0.01 {
        let d = (x - cx).abs();
        let borde = (PI * (x - ONDA_X0) / (ONDA_X1 - ONDA_X0))
            .sin()
            .max(0.0)
            .powf(0.6);
        let mut y = if ondula {
            0.7 * (x * 0.09 + reloj * 3.1).sin()
        } else {
            0.0
        };
        for i in &e.impulsos {
            let edad = seg(t - i.t0) / i.tipo.lento();
            let (frente, ancho, dec, k) = match i.tipo {
                Tipo::Sale => (430.0 * edad, 13.0, 0.42, 0.55),
                Tipo::Entra => (mitad - 430.0 * edad, 13.0, 0.42, 0.55),
                Tipo::Fallo => (260.0 * edad, 22.0, 0.5, 0.9),
                Tipo::Acierto => (380.0 * edad, 13.0, 0.42, 0.55),
            };
            let u = d - frente;
            y += i.amp * (-edad / dec).exp() * (-(u * u) / (ancho * ancho)).exp() * (u * k).sin();
        }
        if e.latido() {
            y += 4.5 * respira * (x * 0.055 - seg(t) * 4.2 / LENTO_EVENTO).sin();
        }
        let y = acotar(y * borde, -18.0, 18.0);
        let pt = (x as f64, (cy + y) as f64);
        if x == ONDA_X0 {
            camino.move_to(pt);
        } else {
            camino.line_to(pt);
        }
        x += 1.5;
    }

    // Con el golpe del fallo la onda es roja entera; se va con la visibilidad.
    let rojo = e
        .impulsos
        .iter()
        .find(|i| i.tipo == Tipo::Fallo)
        .map(|i| 1.0 - acotar((seg(t - i.t0) - FALLO_ONDA - 0.3) / 0.3, 0.0, 1.0))
        .unwrap_or(0.0);
    let mut c0 = mezclar(&par[0], &p.error, rojo);
    let mut c1 = mezclar(&par[1], &p.error, rojo);
    if e.modo == Modo::Saliendo {
        let blanco = 0.5 * (1.0 - acotar(seg(t - e.t_modo) / 0.3, 0.0, 1.0));
        c0 = mezclar(&c0, &BLANCO, blanco);
        c1 = mezclar(&c1, &BLANCO, blanco);
    }
    let degrade = |a: f32| {
        Gradient::new_linear((ONDA_X0 as f64, 0.0), (ONDA_X1 as f64, 0.0))
            .with_stops([pincel(&con_alfa(&c0, a)), pincel(&con_alfa(&c1, a))].as_slice())
    };
    let trazo = |ancho: f64| {
        Stroke::new(ancho)
            .with_caps(Cap::Round)
            .with_join(Join::Round)
    };
    // El brillo: en GTK, un blur de 4 sobre un trazo de 3 al 70 %.
    s.stroke(&trazo(7.0), tr, &degrade(0.12 * vis), None, &camino);
    s.stroke(&trazo(4.5), tr, &degrade(0.25 * vis), None, &camino);
    s.stroke(&trazo(2.0), tr, &degrade(vis), None, &camino);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_recorrido_da_la_vuelta_al_borde() {
        assert_eq!(punto(0.0), (BX, BY));
        assert_eq!(punto(BW), (BX + BW, BY));
        assert_eq!(punto(PERIMETRO), (BX, BY));
        let (x, y) = punto(BW + BH + BW / 2.0);
        assert!((x - (BX + BW / 2.0)).abs() < 1e-3 && (y - (BY + BH)).abs() < 1e-3);
    }

    #[test]
    fn la_sacudida_vuelve_a_cero() {
        use morgan_motor::curva::sacudida;
        assert_eq!(sacudida(0.0), 0.0);
        assert_eq!(sacudida(1.0), 0.0);
        assert!(sacudida(0.14) < -10.0);
    }
}
