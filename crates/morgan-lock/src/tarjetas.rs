//! Las tarjetas del bloqueo y del greeter (boceto N, Roberto, 2026-12-21): dibuja lo que
//! `bento.rs` coloca. Reloj, calendario, la cuenta con la clave, sesión y energía; estado,
//! clima, reproducción y avisos esperan a los datos (etapa 3 de `TAREAS.md`).
//!
//! Todo se mide en píxeles lógicos de la escala de `bento` y se multiplica por una sola
//! constante (`k`: la escala de la salida por `bento::factor`). Los textos se arman ya a ese
//! tamaño, para que el hinting caiga en píxeles de verdad.

use std::collections::HashMap;

use morgan_motor::Scene;
use morgan_motor::kurbo::{Affine, Circle, Rect, RoundedRect};
use morgan_motor::peniko::{
    BlendMode, Blob, Fill, Gradient, ImageAlphaType, ImageBrush, ImageData, ImageFormat,
};

use crate::bento::{self, Caja, Pieza};
use crate::clave::Clase;
use crate::dibujo;
use crate::escena::{
    BLANCO, Campo, Color, DESTELLO_MS, Estado, MS, Modo, PUNTO_MS, Paleta, RELOJ_MS, acotar, con_alfa, mezclar, seg,
};
use morgan_motor::curva::ease_out;
use crate::perfil;
use crate::texto::{self, Textos};
use morgan_ipc::foto::{Evento, Foto};
use morgan_motor::color::pincel;

const NEGRITA: f32 = 700.0;
/// Glifos de JetBrainsMono Nerd Font.
const G_CANDADO: &str = "\u{f033e}";
const G_OJO: &str = "\u{f0208}";
const G_OJO_TACHADO: &str = "\u{f0209}";
const G_MAYUS: &str = "\u{f0632}";
const G_PANTALLA: &str = "\u{f0379}";
const G_FLECHA: &str = "\u{f0140}";
const G_SUSPENDER: &str = "\u{f0904}";
const G_REINICIAR: &str = "\u{f0709}";
const G_APAGAR: &str = "\u{f0425}";
const G_WIFI: &str = "\u{f05a9}";
const G_CABLE: &str = "\u{f0200}";
const G_BATERIA: &str = "\u{f0079}";
const G_CARGANDO: &str = "\u{f0084}";
const G_TECLADO: &str = "\u{f030c}";
const G_PLAY: &str = "\u{f040a}";
const G_ANTERIOR: &str = "\u{f045f}";
const G_SIGUIENTE: &str = "\u{f0211}";
const G_NOTA: &str = "\u{f0387}";
const G_EVENTO: &str = "\u{f00ed}";
const G_DESPIERTA: &str = "\u{f0176}";
const G_PAUSA: &str = "\u{f03e4}";
const G_CAMPANA: &str = "\u{f009a}";

/// Los puntos de la clave: 10 de diámetro con 4 de margen a cada lado.
const PUNTO: f32 = 5.0;
const PASO_PUNTO: f32 = 18.0;
/// El cursor de la clave.
const CURSOR_ANCHO: f32 = 3.0;
const CURSOR_ALTO: f32 = 24.0;
/// Lo que avanza cada carácter a la vista.
const PASO_LETRA: f32 = 11.0;
/// Dónde empieza la clave desde el borde izquierdo de su caja: margen, candado y separación.
const CLAVE_X: f32 = 8.0 + bento::ICONO_CAJA + 16.0;
/// Lo que sube la cuenta al acertar y lo que dura un ciclo de respiración al verificar (s).
const ACIERTO_SUBE: f32 = 8.0;
const VERIFICA_CICLO: f32 = 1.2;

/// Lo que se toca en el greeter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toque {
    /// La fila `i` de las otras cuentas: intercambia.
    Cuenta(usize),
    /// La fila de la sesión: pasa a la siguiente.
    Sesion,
    /// Una fila de energía.
    Energia(Accion),
    /// El ojo de la caja de la clave: muestra u oculta lo escrito.
    Ojo,
    /// La caja de la clave: lleva el cursor ahí (`posicion`).
    Clave,
    /// Un botón del reproductor (solo en el bloqueo).
    Repro(Boton),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boton {
    Anterior,
    Play,
    Siguiente,
}

impl Boton {
    pub const TODOS: [Boton; 3] = [Boton::Anterior, Boton::Play, Boton::Siguiente];

    /// El método de `org.mpris.MediaPlayer2.Player`.
    pub fn metodo(self) -> &'static str {
        match self {
            Boton::Anterior => "Previous", // no-tr
            Boton::Play => "PlayPause", // no-tr
            Boton::Siguiente => "Next", // no-tr
        }
    }
}

/// Los tres botones del reproductor, centrados debajo de la carátula.
fn botones(c: Caja) -> [Caja; 3] {
    let ancho = 3.0 * bento::ICONO_CAJA + 2.0 * bento::ESPACIO_FILA;
    std::array::from_fn(|i| Caja {
        x: c.x + (c.w - ancho) / 2.0 + i as f32 * (bento::ICONO_CAJA + bento::ESPACIO_FILA),
        y: bajo_etiqueta(c) + bento::CARATULA + bento::ESPACIO_FILA,
        w: bento::ICONO_CAJA,
        h: bento::ICONO_CAJA,
    })
}

/// Lo que hacen las filas de energía.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accion {
    Suspender,
    Reiniciar,
    Apagar,
}

impl Accion {
    pub const TODAS: [Accion; 3] = [Accion::Suspender, Accion::Reiniciar, Accion::Apagar];

    /// El verbo de `systemctl`.
    pub fn orden(self) -> &'static str {
        match self {
            Accion::Suspender => "suspend",
            Accion::Reiniciar => "reboot",
            Accion::Apagar => "poweroff",
        }
    }

    /// Reiniciar y apagar piden un segundo toque: un click de más no tira la sesión.
    pub fn confirma(self) -> bool {
        self != Accion::Suspender
    }
}

fn paso(ver: bool) -> f32 {
    if ver { PASO_LETRA } else { PASO_PUNTO }
}

/// Cuántos caracteres entran entre `CLAVE_X` y `der` (desde el borde izquierdo de la caja).
fn caben(der: f32, ver: bool) -> usize {
    ((der - CLAVE_X - 4.0 - CURSOR_ANCHO) / paso(ver)).floor().max(0.0) as usize
}

/// Hasta dónde llega la clave: el ojo y, con Bloq Mayús, su aviso.
fn borde_clave(mayus: bool) -> f32 {
    let caja = bento::ANCHO_COL - 2.0 * bento::RELLENO;
    let avisos = if mayus { bento::ICONO_CAJA } else { 0.0 };
    caja - 8.0 - bento::ICONO_CAJA - 4.0 - avisos
}

/// El primer carácter que se ve: la clave se corre lo justo para que el cursor no salga de la
/// caja, y no deja lugar vacío a la derecha si hay algo escondido a la izquierda.
fn ventana(primero: usize, pos: usize, n: usize, caben: usize) -> usize {
    primero
        .min(n.saturating_sub(caben))
        .clamp(pos.saturating_sub(caben), pos)
}

/// El campo con `n` caracteres y el cursor en `pos`, corrido desde donde estaba (`primero`).
/// `ver` es el ojo abierto.
pub fn campo(primero: usize, pos: usize, n: usize, mayus: bool, ver: bool) -> Campo {
    let primero = ventana(primero, pos, n, caben(borde_clave(mayus), ver));
    Campo { n, pos, primero }
}

/// El lugar del cursor más cercano a `x` (píxeles lógicos de la salida).
pub fn posicion(
    tam: (f32, f32),
    otras: Option<usize>,
    foto: &Foto,
    x: f32,
    c: Campo,
    (mayus, ver): (bool, bool),
) -> Option<usize> {
    let (factor, cajas) = cajas(tam, otras, foto);
    let (_, cuenta) = cajas
        .into_iter()
        .find(|(p, _)| matches!(p, Pieza::Cuenta { .. }))?;
    let dx = x / factor - bento::clave(cuenta).x - CLAVE_X;
    let i = (dx / paso(ver)).round().max(0.0) as usize;
    Some((c.primero + i.min(caben(borde_clave(mayus), ver))).min(c.n))
}

/// Las tarjetas que se ven y dónde cae cada una, en la escala de `bento`, y su factor. `otras`
/// es `Some` en el greeter (cuántas cuentas hay debajo de la de arriba) y `None` en el bloqueo.
fn cajas(
    (ancho, alto): (f32, f32),
    otras: Option<usize>,
    foto: &Foto,
) -> (f32, Vec<(Pieza, Caja)>) {
    let semanas = Mes::ahora().semanas();
    let todas = match otras {
        Some(o) => bento::greeter(semanas, o.min(255) as u8, filas_estado(foto)),
        None => bento::bloqueo(
            semanas,
            proximos(foto, ahora_s()).len() as u8,
            filas_estado(foto),
            filas_avisos(foto),
        ),
    };
    let cols = columnas(todas, foto);
    let factor = bento::factor(ancho, alto);
    let v = bento::colocar(&cols, ancho / factor, alto / factor, 1.0);
    (factor, v.into_iter().collect())
}

/// Qué hay en `(x, y)` (píxeles lógicos de la salida, de tamaño `tam`), con la misma
/// disposición que `pintar`. `otras`, como en `cajas`.
pub fn toque(
    tam: (f32, f32),
    otras: Option<usize>,
    foto: &Foto,
    (x, y): (f32, f32),
) -> Option<Toque> {
    let (factor, cajas) = cajas(tam, otras, foto);
    let otras = otras.unwrap_or(0);
    let (x, y) = (x / factor, y / factor);
    let dentro = |c: Caja| (c.x..c.der()).contains(&x) && (c.y..c.abajo()).contains(&y);
    for (pieza, caja) in cajas {
        match pieza {
            Pieza::Cuenta { .. } => {
                if dentro(zona_ojo(bento::clave(caja))) {
                    return Some(Toque::Ojo);
                }
                if dentro(bento::clave(caja)) {
                    return Some(Toque::Clave);
                }
                if let Some(i) = (0..otras).find(|&i| dentro(bento::otra(caja, i))) {
                    return Some(Toque::Cuenta(i));
                }
            }
            Pieza::Sesion if dentro(fila_en(caja, bajo_etiqueta(caja), 0)) => {
                return Some(Toque::Sesion);
            }
            Pieza::Reproduccion => {
                let Some(r) = &foto.reproduccion else { continue };
                let puede = [r.puede_anterior, true, r.puede_siguiente];
                if let Some(i) = (0..3).find(|&i| puede[i] && dentro(botones(caja)[i])) {
                    return Some(Toque::Repro(Boton::TODOS[i]));
                }
            }
            Pieza::Energia => {
                if let Some(a) = (0..3u8)
                    .find(|&i| dentro(fila_en(caja, bajo_etiqueta(caja), i)))
                    .map(|i| Accion::TODAS[i as usize])
                {
                    return Some(Toque::Energia(a));
                }
            }
            _ => {}
        }
    }
    None
}

/// Los matices de los números (azul) y los símbolos (rojo), como en Bitwarden. Se aplican al
/// acento del tema, con su claridad y su croma (con un piso para que se distingan aunque el
/// tema sea apagado), así que siguen el tema sin ser un color suelto.
const MATIZ_NUMERO: f64 = 250.0;
const MATIZ_SIMBOLO: f64 = 25.0;

fn con_matiz(c: &Color, matiz: f64) -> Color {
    let (l, croma, _) = morgan_color::a_oklch([c[0], c[1], c[2]].map(f64::from));
    let [r, g, b] = morgan_color::de_oklch(l, croma.max(0.1), matiz);
    [r as f32, g as f32, b as f32, c[3]]
}

/// El ojo dentro de la caja de la clave `f`: el ícono, a 8 del borde derecho.
fn caja_ojo(f: Caja) -> Caja {
    Caja {
        x: f.der() - 8.0 - bento::ICONO_CAJA,
        y: f.y + (f.h - bento::ICONO_CAJA) / 2.0,
        w: bento::ICONO_CAJA,
        h: bento::ICONO_CAJA,
    }
}

/// Lo que se puede tocar del ojo: el ícono con margen, a toda la altura de la caja.
fn zona_ojo(f: Caja) -> Caja {
    let o = caja_ojo(f);
    Caja {
        x: o.x - 8.0,
        y: f.y,
        w: o.w + 16.0,
        h: f.h,
    }
}

/// Las que se dibujan: las de datos solo si la foto los trae.
fn dibujada(p: Pieza, f: &Foto) -> bool {
    match p {
        Pieza::Clima => f.clima.is_some(),
        Pieza::Reproduccion => f.reproduccion.is_some(),
        Pieza::Estado { filas } | Pieza::Avisos { filas } => filas > 0,
        _ => true,
    }
}

/// Las columnas de lo que se dibuja, sin las vacías.
fn columnas(todas: bento::Columnas, f: &Foto) -> bento::Columnas {
    todas
        .into_iter()
        .map(|c| {
            c.into_iter()
                .filter(|&p| dibujada(p, f))
                .collect::<Vec<_>>()
        })
        .filter(|c| !c.is_empty())
        .collect()
}

/// La hora que cambia, en tres textos del mismo largo (los lugares que no van, con espacios):
/// lo que no cambia, lo que sale y lo que entra.
fn partes_reloj(vieja: &str, nueva: &str) -> (String, String, String) {
    let (mut igual, mut antes, mut ahora) = (String::new(), String::new(), String::new());
    let mut v = vieja.chars();
    for n in nueva.chars() {
        let o = v.next().unwrap_or(' ');
        if o == n {
            igual.push(n);
            antes.push(' ');
            ahora.push(' ');
        } else {
            igual.push(' ');
            antes.push(o);
            ahora.push(n);
        }
    }
    (igual, antes, ahora)
}

/// Las filas de la tarjeta de estado: red, batería, teclado y lo que frena la suspensión.
pub fn filas_estado(f: &Foto) -> u8 {
    f.red.is_some() as u8
        + f.bateria.is_some() as u8
        + f.teclado.is_some() as u8
        + !f.sin_suspender.is_empty() as u8
}

/// Los eventos que se listan bajo el mes.
const EVENTOS_MAX: usize = 2;

fn ahora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn dia(tm: &libc::tm) -> (i32, i32) {
    (tm.tm_year, tm.tm_yday)
}

/// Los que todavía no pasaron a esta hora (el bloqueo puede durar horas).
fn proximos(f: &Foto, ahora: i64) -> Vec<&Evento> {
    let hoy = dia(&perfil::tm_de(ahora));
    f.agenda
        .iter()
        .filter(|e| {
            if e.dia_entero {
                dia(&perfil::tm_de(e.inicio)) >= hoy
            } else {
                e.inicio + morgan_ipc::foto::EN_CURSO >= ahora
            }
        })
        .take(EVENTOS_MAX)
        .collect()
}

/// «Hoy · 15:00», «Mañana», «vie 27 · 10:00».
fn cuando(e: &Evento, ahora: i64) -> String {
    let tm = perfil::tm_de(e.inicio);
    // Desde el mediodía, para que un cambio de hora no saltee ni repita un día.
    let mediodia = ahora - i64::from(perfil::tm_de(ahora).tm_hour - 12) * 3600;
    let fecha = if dia(&tm) == dia(&perfil::tm_de(ahora)) {
        tr!("Hoy").to_owned()
    } else if dia(&tm) == dia(&perfil::tm_de(mediodia + 86_400)) {
        tr!("Mañana").to_owned()
    } else {
        perfil::formato(&tm, c"%a %-d") // no-tr
    };
    if e.dia_entero {
        fecha
    } else {
        format!("{fecha} · {}", perfil::formato(&tm, c"%H:%M")) // no-tr
    }
}

/// Las apps que se listan en los avisos; el resto no entra en la tarjeta.
const AVISOS_MAX: usize = 3;

fn filas_avisos(f: &Foto) -> u8 {
    f.avisos.len().min(AVISOS_MAX) as u8
}

/// Un texto que no entra se corta con «…»: una fila de 320 de ancho no crece.
fn recortar(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut r: String = s.chars().take(max.saturating_sub(1)).collect();
    r.push('…');
    r
}

/// El mes en curso: lo que el calendario necesita, calculado una vez por juego de textos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mes {
    /// «DICIEMBRE 2026».
    pub titulo: String,
    /// Las iniciales de lunes a domingo.
    pub iniciales: [String; 7],
    /// Cuántos huecos hay antes del 1 (0 si cae lunes).
    pub hueco: u8,
    pub dias: u8,
    pub hoy: u8,
}

impl Mes {
    pub fn ahora() -> Self {
        let (mut tm, _) = perfil::tm_local();
        let (anio, mes, hoy) = (tm.tm_year + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u8);
        let titulo = perfil::formato(&tm, c"%B %Y").to_uppercase(); // no-tr
        let iniciales = std::array::from_fn(|i| {
            tm.tm_wday = (i as i32 + 1) % 7;
            perfil::formato(&tm, c"%a")
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default()
        });
        Mes {
            titulo,
            iniciales,
            hueco: dia_de_semana(anio, mes, 1),
            dias: dias_del_mes(anio, mes),
            hoy,
        }
    }

    /// Las filas de días que ocupa el mes.
    pub fn semanas(&self) -> u8 {
        (self.hueco + self.dias).div_ceil(7)
    }
}

fn dias_del_mes(anio: i32, mes: u32) -> u8 {
    match mes {
        2 if (anio % 4 == 0 && anio % 100 != 0) || anio % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 es lunes y 6 domingo (Sakamoto).
fn dia_de_semana(anio: i32, mes: u32, dia: u32) -> u8 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if mes < 3 { anio - 1 } else { anio };
    let domingo0 = (y + y / 4 - y / 100 + y / 400 + T[mes as usize - 1] + dia as i32).rem_euclid(7);
    ((domingo0 + 6) % 7) as u8
}

/// Los textos ya armados (por texto, tamaño, grosor y escala) y el mes.
#[derive(Default)]
pub struct Cache {
    textos: HashMap<(String, u32, u32, u32), parley::Layout<u8>>,
    mes: Option<Mes>,
    /// La última carátula pedida y sus píxeles (nada si no se pudo leer).
    caratula: Option<(std::path::PathBuf, Option<ImageData>)>,
}

/// La carátula, recortada al cuadrado y al doble de su tamaño en la tarjeta (alcanza para
/// cualquier escala).
fn leer_caratula(ruta: &std::path::Path) -> Option<ImageData> {
    let lado = 2 * bento::CARATULA as u32;
    let img = image::open(ruta)
        .ok()?
        .resize_to_fill(lado, lado, image::imageops::FilterType::Triangle)
        .into_rgba8();
    Some(ImageData {
        data: Blob::new(std::sync::Arc::new(img.into_raw())),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
        width: lado,
        height: lado,
    })
}

struct Trazo<'a> {
    s: &'a mut Scene,
    cache: &'a mut Cache,
    textos: &'a mut Textos,
    p: &'a Paleta,
    /// Píxeles del buffer por píxel de la escala de `bento`.
    k: f64,
}

impl Trazo<'_> {
    fn tr(&self) -> Affine {
        Affine::scale(self.k)
    }

    fn rect(&mut self, c: Caja, dx: f32, radio: f32, color: Color) {
        let r = RoundedRect::new(
            (c.x + dx) as f64,
            c.y as f64,
            (c.der() + dx) as f64,
            c.abajo() as f64,
            radio as f64,
        );
        self.s
            .fill(Fill::NonZero, self.tr(), pincel(&color), None, &r);
    }

    /// El degradé de acento en diagonal (135°) de una caja.
    fn degrade(&mut self, c: Caja, dx: f32, radio: f32) {
        let r = RoundedRect::new(
            (c.x + dx) as f64,
            c.y as f64,
            (c.der() + dx) as f64,
            c.abajo() as f64,
            radio as f64,
        );
        let g = Gradient::new_linear(
            ((c.x + dx) as f64, c.y as f64),
            ((c.der() + dx) as f64, c.abajo() as f64),
        )
        .with_stops([pincel(&self.p.primary), pincel(&self.p.tertiary)].as_slice());
        self.s.fill(Fill::NonZero, self.tr(), &g, None, &r);
    }

    /// Lo que dibuja `f`, a la opacidad `alfa`. `caja` es el lugar de lo que se dibuja y `dy`
    /// cuánto se corre hacia abajo (para que la capa lo recorte entero).
    fn con_capa(&mut self, caja: Caja, dy: f32, alfa: f32, f: impl FnOnce(&mut Self)) {
        if alfa <= 0.001 {
            return;
        }
        if alfa >= 0.999 {
            return f(self);
        }
        let r = Rect::new(
            caja.x as f64 - 4.0,
            caja.y as f64 - 4.0,
            caja.der() as f64 + 4.0,
            (caja.abajo() + dy.max(0.0)) as f64 + 4.0,
        );
        let tr = self.tr();
        self.s
            .push_layer(Fill::NonZero, BlendMode::default(), alfa, tr, &r);
        f(self);
        self.s.pop_layer();
    }

    /// Un texto con su borde izquierdo (`ancla` 0), su centro (0,5) o su borde derecho (1) en
    /// `x` y centrado en vertical en `y`, ambos de la escala de `bento`.
    #[allow(clippy::too_many_arguments)]
    fn texto(&mut self, txt: &str, px: f32, peso: f32, color: Color, x: f32, y: f32, ancla: f64) {
        if txt.is_empty() {
            return;
        }
        let l = armado(self.cache, self.textos, self.k, txt, px, peso);
        let (w, h) = texto::caja(l);
        let esq = (
            (x as f64 * self.k - w * ancla).round(),
            (y as f64 * self.k - h / 2.0).round(),
        );
        texto::dibujar_en(self.s, l, Affine::translate(esq), |_| color, 1.0);
    }

    /// Lo que mide de ancho un texto, en la escala de `bento`.
    fn ancho_de(&mut self, txt: &str, px: f32, peso: f32) -> f32 {
        let l = armado(self.cache, self.textos, self.k, txt, px, peso);
        (texto::caja(l).0 / self.k) as f32
    }

    /// El texto, cortado con «…» si no entra en `ancho`.
    fn recortar_a(&mut self, txt: &str, px: f32, ancho: f32) -> String {
        let mut max = txt.chars().count();
        let mut r = txt.to_owned();
        while max > 1 && self.ancho_de(&r, px, 400.0) > ancho {
            max -= 1;
            r = recortar(txt, max);
        }
        r
    }

    /// Una imagen cuadrada que llena `c`, con las esquinas redondeadas.
    fn imagen(&mut self, img: &ImageData, c: Caja, radio: f32) {
        let r = RoundedRect::new(
            c.x as f64,
            c.y as f64,
            c.der() as f64,
            c.abajo() as f64,
            radio as f64,
        );
        let tr = self.tr();
        self.s.push_clip_layer(Fill::NonZero, tr, &r);
        let lugar = tr
            * Affine::translate((c.x as f64, c.y as f64))
            * Affine::scale(c.w as f64 / img.width as f64);
        self.s.draw_image(&ImageBrush::new(img.clone()), lugar);
        self.s.pop_layer();
    }

    /// Un glifo centrado en su caja por lo que se ve: en la Nerd Font el dibujo va corrido
    /// adentro del ancho que reserva.
    fn icono(&mut self, g: &str, color: Color, caja: Caja) {
        let l = armado(self.cache, self.textos, self.k, g, bento::ICONO, 400.0);
        let esq = texto::esquina_por_tinta(
            l,
            (caja.x + caja.w / 2.0) as f64 * self.k,
            (caja.y + caja.h / 2.0) as f64 * self.k,
        );
        texto::dibujar_en(self.s, l, Affine::translate(esq), |_| color, 1.0);
    }

    /// La etiqueta de una tarjeta, arriba a la izquierda.
    fn etiqueta(&mut self, c: Caja, txt: &str) {
        let y = c.y + bento::RELLENO + bento::linea(bento::T_ETIQUETA) / 2.0;
        let color = self.p.on_surface_variant;
        self.texto(
            &txt.to_uppercase(),
            bento::T_ETIQUETA,
            400.0,
            color,
            c.x + bento::RELLENO,
            y,
            0.0,
        );
    }

    /// Una fila de 56 con un cuadrado de ícono a la izquierda.
    fn fila(&mut self, c: Caja, dx: f32) -> Caja {
        self.fila_h(c, dx, 0.0)
    }

    /// Lo mismo, con el aclarado de cuando el puntero está encima (`hover` de 0 a 1).
    fn fila_h(&mut self, c: Caja, dx: f32, hover: f32) -> Caja {
        let tinta = con_alfa(&self.p.on_surface, 0.06 + 0.05 * hover);
        self.rect(c, dx, bento::RADIO_FILA, tinta);
        Caja {
            x: c.x + dx + 8.0,
            y: c.y + (c.h - bento::ICONO_CAJA) / 2.0,
            w: bento::ICONO_CAJA,
            h: bento::ICONO_CAJA,
        }
    }
}

/// Un texto armado a la escala `k`, guardado para los cuadros que siguen.
fn armado<'a>(
    cache: &'a mut Cache,
    textos: &mut Textos,
    k: f64,
    txt: &str,
    px: f32,
    peso: f32,
) -> &'a parley::Layout<u8> {
    let clave = (
        txt.to_owned(),
        (px * 100.0) as u32,
        peso as u32,
        (k * 100.0) as u32,
    );
    cache
        .textos
        .entry(clave)
        .or_insert_with(|| textos.armar_con_peso(&[(txt, 0)], px, peso, k as f32))
}

/// Dónde empieza lo que va debajo de la etiqueta de una tarjeta.
fn bajo_etiqueta(c: Caja) -> f32 {
    c.y + bento::RELLENO + bento::linea(bento::T_ETIQUETA) + 12.0
}

/// La fila `i` (de 56, a 8 de la anterior) a partir de `y0`, con el ancho de lo de adentro.
fn fila_en(c: Caja, y0: f32, i: u8) -> Caja {
    Caja {
        x: c.x + bento::RELLENO,
        y: y0 + i as f32 * (bento::FILA + bento::ESPACIO_FILA),
        w: c.w - 2.0 * bento::RELLENO,
        h: bento::FILA,
    }
}

/// Lo que se ve en la tarjeta de la cuenta en un instante.
struct Cuenta {
    nombre: String,
    /// Lo que baja la cabecera y cuánto se ve (el intercambio de cuentas).
    dy: f32,
    alfa: f32,
    /// Las de abajo, en su orden, con cuánto se ve cada una.
    otras: Vec<(String, f32)>,
}

fn cuenta(e: &Estado, t: i64) -> Cuenta {
    match &e.eleccion {
        Some(el) => {
            let nombre = |i: usize| el.usuarios.get(i).cloned().unwrap_or_default();
            let (arriba, dy, alfa) = el.cabecera(t);
            Cuenta {
                nombre: nombre(arriba),
                dy,
                alfa,
                otras: (0..el.otras.len())
                    .map(|i| {
                        let (u, a) = el.fila(i, t);
                        (nombre(u), a)
                    })
                    .collect(),
            }
        }
        None => Cuenta {
            nombre: std::env::var("USER").unwrap_or_default(),
            dy: 0.0,
            alfa: 1.0,
            otras: Vec::new(),
        },
    }
}

fn inicial(nombre: &str) -> String {
    nombre
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default()
}

/// El tinte de cada punto según su lugar en la clave (el índice absoluto, no el de pantalla):
/// con una clave más larga que la caja se ven los últimos y cada tecla corre el dibujo un
/// lugar, así que se nota que entra algo. `None` es el color liso.
const TINTES: [Option<usize>; 4] = [None, Some(0), None, Some(1)];

/// Todas las tarjetas de una salida de `(ancho, alto)` lógicos.
pub fn pintar(
    s: &mut Scene,
    e: &Estado,
    rot: &mut dibujo::Rotulos,
    textos: &mut Textos,
    (ancho, alto): (u32, u32),
    escala: f64,
    t: i64,
) {
    let mes = rot.tarjetas.mes.get_or_insert_with(Mes::ahora).clone();
    let c = cuenta(e, t);
    let semanas = mes.semanas();
    let todas = if e.eleccion.is_some() {
        bento::greeter(semanas, c.otras.len().min(255) as u8, filas_estado(&e.foto))
    } else {
        bento::bloqueo(
            semanas,
            proximos(&e.foto, ahora_s()).len() as u8,
            filas_estado(&e.foto),
            filas_avisos(&e.foto),
        )
    };
    let cols = columnas(todas, &e.foto);
    // El bloque se arma y se centra en la escala de `bento` (la pantalla dividida por el
    // factor) y `k` lo agranda todo junto.
    let factor = bento::factor(ancho as f32, alto as f32);
    let cajas = bento::colocar(&cols, ancho as f32 / factor, alto as f32 / factor, 1.0);
    let mut tz = Trazo {
        s,
        cache: &mut rot.tarjetas,
        textos,
        p: &e.paleta,
        k: escala * factor as f64,
    };
    for (pieza, caja) in cajas {
        tarjeta(&mut tz, e, &c, &mes, pieza, caja, t);
    }
}

fn tarjeta(tz: &mut Trazo, e: &Estado, c: &Cuenta, mes: &Mes, pieza: Pieza, caja: Caja, t: i64) {
    let p = *tz.p;
    let es_cuenta = matches!(pieza, Pieza::Cuenta { .. });
    // Al acertar, la cuenta sube un poco y el anillo y su brillo destellan (`acierto`: 0 a 1).
    let acierto = if es_cuenta && e.modo == Modo::Saliendo {
        acotar(seg(t - e.t_acierto) / seg(DESTELLO_MS * MS), 0.0, 1.0)
    } else {
        0.0
    };
    let caja = Caja {
        y: caja.y - ACIERTO_SUBE * ease_out(acierto),
        ..caja
    };
    // Mientras verifica, el anillo respira: los dos colores se cruzan y el brillo late.
    let verificando = es_cuenta && e.modo == Modo::Verificando;
    let respira = if verificando {
        0.5 + 0.5 * (seg(t - e.t_modo) * std::f32::consts::TAU / VERIFICA_CICLO).sin()
    } else {
        0.0
    };
    // La cuenta sacude con el fallo.
    let dx = match pieza {
        Pieza::Cuenta { .. } => {
            morgan_motor::curva::sacudida(seg(t - e.t_fallo) / 0.42)
        }
        _ => 0.0,
    };
    let fondo = con_alfa(&p.surface_container, 0.86);
    if es_cuenta {
        let r = Rect::new(
            (caja.x + dx) as f64,
            caja.y as f64,
            (caja.der() + dx) as f64,
            caja.abajo() as f64,
        );
        morgan_motor::forma::sombra(
            tz.s,
            tz.tr(),
            r,
            bento::RADIO_TARJETA as f64,
            [0.0, 0.0, 0.0, 0.5],
            (0.0, 24.0),
            0.0,
            32.0,
        );
        // El brillo de color: entra en 150 ms al verificar y sube y baja una vez al acertar.
        let brillo = if verificando {
            acotar(seg(t - e.t_modo) / 0.15, 0.0, 1.0) * (0.16 + 0.14 * respira)
        } else {
            0.5 * (acierto * std::f32::consts::PI).sin()
        };
        if brillo > 0.005 {
            morgan_motor::forma::sombra(
                tz.s,
                tz.tr(),
                r,
                bento::RADIO_TARJETA as f64,
                con_alfa(&p.primary, brillo),
                (0.0, 0.0),
                2.0,
                36.0,
            );
        }
    }
    tz.rect(caja, dx, bento::RADIO_TARJETA, fondo);
    if es_cuenta {
        let fuera = RoundedRect::new(
            0.0,
            0.0,
            caja.w as f64,
            caja.h as f64,
            bento::RADIO_TARJETA as f64,
        );
        let tr = tz.tr() * Affine::translate(((caja.x + dx) as f64, caja.y as f64));
        let flash = 0.5 * (acierto * std::f32::consts::PI).sin();
        let base = [
            mezclar(&mezclar(&p.primary, &p.tertiary, respira), &BLANCO, flash),
            mezclar(&mezclar(&p.tertiary, &p.primary, respira), &BLANCO, flash),
        ];
        let par = if e.modo == Modo::Normal || e.rojo.valor(t) <= 0.01 {
            base
        } else {
            let r = e.rojo.valor(t);
            [mezclar(&base[0], &p.error, r), mezclar(&base[1], &p.error, r)]
        };
        dibujo::anillo_bicolor(tz.s, tr, &par, &fuera);
    }

    let izq = caja.x + bento::RELLENO;
    match pieza {
        Pieza::Reloj => {
            let y = caja.y + bento::RELLENO + bento::linea(bento::T_RELOJ) / 2.0;
            let nueva = format!("{}:{}", e.hora, e.minutos);
            let f = acotar(seg(t - e.t_reloj) / seg(RELOJ_MS * MS), 0.0, 1.0);
            if f >= 1.0 {
                tz.texto(&nueva, bento::T_RELOJ, NEGRITA, p.on_surface, izq, y, 0.0);
            } else {
                // Solo cambian los dígitos que cambian: los demás quedan firmes (la fuente es
                // monoespaciada, así que los espacios mantienen cada lugar).
                let vieja = format!("{}:{}", e.hora_previa.0, e.hora_previa.1);
                let (igual, antes, ahora) = partes_reloj(&vieja, &nueva);
                let k = ease_out(f);
                tz.texto(&igual, bento::T_RELOJ, NEGRITA, p.on_surface, izq, y, 0.0);
                tz.texto(&antes, bento::T_RELOJ, NEGRITA, con_alfa(&p.on_surface, 1.0 - k), izq, y, 0.0);
                tz.texto(&ahora, bento::T_RELOJ, NEGRITA, con_alfa(&p.on_surface, k), izq, y, 0.0);
            }
            let y = caja.y
                + bento::RELLENO
                + bento::linea(bento::T_RELOJ)
                + 8.0
                + bento::linea(bento::T_CUERPO) / 2.0;
            tz.texto(&e.fecha, bento::T_CUERPO, 400.0, p.on_surface, izq, y, 0.0);
        }
        Pieza::Calendario { semanas, .. } => {
            calendario(tz, mes, caja);
            agenda(tz, e, caja, semanas);
        }
        Pieza::Cuenta { .. } => cabecera_y_clave(tz, e, c, caja, dx, t),
        Pieza::Sesion => {
            tz.etiqueta(caja, tr!("Sesión"));
            let f = fila_en(caja, bajo_etiqueta(caja), 0);
            let ico = tz.fila_h(f, 0.0, e.hover_valor(Toque::Sesion, t));
            tz.degrade(ico, 0.0, bento::RADIO_FILA);
            tz.icono(G_PANTALLA, p.surface, ico);
            // Al cambiar de sesión el nombre sale hacia un lado y el nuevo entra del otro.
            let (nombre, sdx, alfa) = match &e.eleccion {
                Some(el) => {
                    let (i, dx, a) = el.sesion_vista(t);
                    (el.sesiones.get(i).cloned().unwrap_or_default(), dx, a)
                }
                None => (String::new(), 0.0, 1.0),
            };
            let flecha = Caja {
                x: f.der() - 8.0 - bento::ICONO_CAJA,
                ..ico
            };
            // Un nombre largo se corta antes de la flecha.
            let x = ico.der() + 12.0;
            let nombre = tz.recortar_a(&nombre, bento::T_CUERPO, flecha.x - x);
            tz.texto(
                &nombre,
                bento::T_CUERPO,
                400.0,
                con_alfa(&p.on_surface, alfa),
                x + sdx,
                f.y + f.h / 2.0,
                0.0,
            );
            tz.icono(G_FLECHA, p.on_surface_variant, flecha);
        }
        Pieza::Energia => {
            tz.etiqueta(caja, tr!("Energía"));
            let filas = [
                (G_SUSPENDER, tr!("Suspender")),
                (G_REINICIAR, tr!("Reiniciar")),
                (G_APAGAR, tr!("Apagar")),
            ];
            for (i, (g, nombre)) in filas.into_iter().enumerate() {
                let accion = Accion::TODAS[i];
                let armada = e.armada == Some(accion);
                let f = fila_en(caja, bajo_etiqueta(caja), i as u8);
                let ico = tz.fila_h(f, 0.0, e.hover_valor(Toque::Energia(accion), t));
                if armada {
                    tz.rect(f, 0.0, bento::RADIO_FILA, con_alfa(&p.error, 0.18));
                }
                tz.icono(g, if armada { p.error } else { p.on_surface_variant }, ico);
                let (texto, color) = if armada {
                    (tr!("Tocá otra vez"), p.error)
                } else {
                    (nombre, p.on_surface)
                };
                tz.texto(
                    texto,
                    bento::T_CUERPO,
                    400.0,
                    color,
                    f.x + 8.0 + bento::ICONO_CAJA + 12.0,
                    f.y + f.h / 2.0,
                    0.0,
                );
            }
        }
        Pieza::Clima => clima(tz, e, caja),
        Pieza::Estado { .. } => estado(tz, e, caja),
        Pieza::Reproduccion => reproduccion(tz, e, caja, t),
        Pieza::Avisos { .. } => avisos(tz, e, caja),
    }
}

/// Una fila de lista con ícono, texto a la izquierda y, si hay, un dato a la derecha.
fn fila_de_lista(tz: &mut Trazo, f: Caja, glifo: &str, texto: &str, dato: &str) {
    let p = *tz.p;
    let ico = tz.fila(f, 0.0);
    tz.icono(glifo, p.on_surface_variant, ico);
    let y = f.y + f.h / 2.0;
    tz.texto(
        texto,
        bento::T_CUERPO,
        400.0,
        p.on_surface,
        ico.der() + 12.0,
        y,
        0.0,
    );
    tz.texto(
        dato,
        bento::T_ETIQUETA,
        400.0,
        p.on_surface_variant,
        f.der() - 16.0,
        y,
        1.0,
    );
}

fn clima(tz: &mut Trazo, e: &Estado, caja: Caja) {
    let Some(c) = &e.foto.clima else { return };
    tz.etiqueta(caja, tr!("Clima"));
    fila_de_lista(
        tz,
        fila_en(caja, bajo_etiqueta(caja), 0),
        &c.glifo,
        &recortar(&c.descripcion, 16),
        &c.temperatura,
    );
}

fn estado(tz: &mut Trazo, e: &Estado, caja: Caja) {
    tz.etiqueta(caja, tr!("Estado"));
    let foto = &e.foto;
    let mut filas: Vec<(&str, String, String)> = Vec::new();
    if let Some(r) = &foto.red {
        let (g, n) = if r.wifi {
            (G_WIFI, tr!("Wi-Fi"))
        } else {
            (G_CABLE, tr!("Cable"))
        };
        filas.push((g, n.to_owned(), recortar(&r.nombre, 18)));
    }
    if let Some(b) = &foto.bateria {
        let g = if b.cargando { G_CARGANDO } else { G_BATERIA };
        filas.push((g, tr!("Batería").to_owned(), format!("{} %", b.porcentaje)));
    }
    if let Some(t) = &foto.teclado {
        filas.push((G_TECLADO, tr!("Teclado").to_owned(), recortar(t, 18)));
    }
    if let Some(quien) = foto.sin_suspender.first() {
        let mas = match foto.sin_suspender.len() - 1 {
            0 => String::new(),
            n => format!(" +{n}"),
        };
        filas.push((
            G_DESPIERTA,
            tr!("Sin reposo").to_owned(),
            format!("{}{mas}", recortar(quien, 14 - mas.len())),
        ));
    }
    for (i, (g, n, d)) in filas.iter().enumerate() {
        fila_de_lista(tz, fila_en(caja, bajo_etiqueta(caja), i as u8), g, n, d);
    }
}

/// Como la del centro de control: la carátula con los textos al lado y los botones abajo,
/// centrados, que toman el acento al pasar por encima.
fn reproduccion(tz: &mut Trazo, e: &Estado, caja: Caja, t: i64) {
    let Some(r) = &e.foto.reproduccion else {
        return;
    };
    let p = *tz.p;
    tz.etiqueta(caja, tr!("Reproducción"));
    let arte = Caja {
        x: caja.x + bento::RELLENO,
        y: bajo_etiqueta(caja),
        w: bento::CARATULA,
        h: bento::CARATULA,
    };
    if let Some(ruta) = &r.caratula
        && tz.cache.caratula.as_ref().is_none_or(|c| &c.0 != ruta)
    {
        tz.cache.caratula = Some((ruta.clone(), leer_caratula(ruta)));
    }
    let imagen = r.caratula.as_ref().and_then(|ruta| {
        let c = tz.cache.caratula.as_ref()?;
        (&c.0 == ruta).then(|| c.1.clone())?
    });
    match imagen {
        Some(img) => tz.imagen(&img, arte, bento::RADIO_FILA),
        None => {
            tz.rect(arte, 0.0, bento::RADIO_FILA, con_alfa(&p.on_surface, 0.06));
            tz.icono(G_NOTA, p.on_surface_variant, arte);
        }
    }
    let x = arte.der() + 12.0;
    let ancho = caja.der() - bento::RELLENO - x;
    let y = arte.y + arte.h / 2.0;
    let dy = if r.artista.is_empty() { 0.0 } else { 11.0 };
    let titulo = tz.recortar_a(&r.titulo, bento::T_CUERPO, ancho);
    tz.texto(&titulo, bento::T_CUERPO, 400.0, p.on_surface, x, y - dy, 0.0);
    let artista = tz.recortar_a(&r.artista, bento::T_ETIQUETA, ancho);
    let tenue = con_alfa(&p.on_surface, 0.5);
    tz.texto(&artista, bento::T_ETIQUETA, 400.0, tenue, x, y + dy + 2.0, 0.0);

    let iconos = [
        (G_ANTERIOR, r.puede_anterior),
        (if r.reproduciendo { G_PAUSA } else { G_PLAY }, true),
        (G_SIGUIENTE, r.puede_siguiente),
    ];
    for ((boton, c), (g, puede)) in Boton::TODOS.into_iter().zip(botones(caja)).zip(iconos) {
        let color = if puede {
            mezclar(&p.on_surface, &p.primary, e.hover_valor(Toque::Repro(boton), t))
        } else {
            con_alfa(&p.on_surface, 0.5)
        };
        tz.icono(g, color, c);
    }
}

/// Los próximos eventos, como filas debajo del mes. Sin título (el usuario no quiere que se
/// lea), la fila dice solo cuándo es.
fn agenda(tz: &mut Trazo, e: &Estado, caja: Caja, semanas: u8) {
    let p = *tz.p;
    let ahora = ahora_s();
    let y0 = bajo_etiqueta(caja) + (1 + semanas) as f32 * bento::DIA + bento::ESPACIO_FILA;
    for (i, ev) in proximos(&e.foto, ahora).into_iter().enumerate() {
        let f = fila_en(caja, y0, i as u8);
        let ico = tz.fila(f, 0.0);
        tz.icono(G_EVENTO, p.on_surface_variant, ico);
        let x = ico.der() + 12.0;
        let y = f.y + f.h / 2.0;
        let cuando = cuando(ev, ahora);
        if ev.titulo.is_empty() {
            tz.texto(&cuando, bento::T_CUERPO, 400.0, p.on_surface, x, y, 0.0);
        } else {
            let titulo = tz.recortar_a(&ev.titulo, bento::T_CUERPO, f.der() - 16.0 - x);
            tz.texto(&titulo, bento::T_CUERPO, 400.0, p.on_surface, x, y - 10.0, 0.0);
            tz.texto(&cuando, bento::T_ETIQUETA, 400.0, p.on_surface_variant, x, y + 12.0, 0.0);
        }
    }
}

/// Sin el contenido: en el bloqueo se ve cuántas hay y de quién, no qué dicen.
fn avisos(tz: &mut Trazo, e: &Estado, caja: Caja) {
    tz.etiqueta(caja, tr!("Avisos"));
    for (i, a) in e.foto.avisos.iter().take(AVISOS_MAX).enumerate() {
        let f = fila_en(caja, bajo_etiqueta(caja), i as u8);
        fila_de_lista(
            tz,
            f,
            G_CAMPANA,
            &recortar(&a.app, 18),
            &a.cuantas.to_string(),
        );
    }
}

fn calendario(tz: &mut Trazo, mes: &Mes, caja: Caja) {
    let p = *tz.p;
    tz.etiqueta(caja, &mes.titulo);
    let y0 = bajo_etiqueta(caja);
    let ancho = (caja.w - 2.0 * bento::RELLENO) / 7.0;
    let celda = |col: u8, fila: u8| Caja {
        x: caja.x + bento::RELLENO + col as f32 * ancho,
        y: y0 + fila as f32 * bento::DIA,
        w: ancho,
        h: bento::DIA,
    };
    for (i, ini) in mes.iniciales.iter().enumerate() {
        let c = celda(i as u8, 0);
        tz.texto(
            ini,
            bento::T_ETIQUETA,
            400.0,
            p.on_surface_variant,
            c.x + c.w / 2.0,
            c.y + c.h / 2.0,
            0.5,
        );
    }
    for d in 1..=mes.dias {
        let n = mes.hueco + d - 1;
        let c = celda(n % 7, 1 + n / 7);
        let (color, peso) = if d == mes.hoy {
            tz.degrade(c, 0.0, bento::RADIO_FILA);
            (p.surface, NEGRITA)
        } else {
            (p.on_surface, 400.0)
        };
        tz.texto(
            &d.to_string(),
            bento::T_CUERPO,
            peso,
            color,
            c.x + c.w / 2.0,
            c.y + c.h / 2.0,
            0.5,
        );
    }
}

/// La cabecera de la cuenta, la caja de la clave y, abajo, las otras cuentas.
fn cabecera_y_clave(tz: &mut Trazo, e: &Estado, c: &Cuenta, caja: Caja, dx: f32, t: i64) {
    let p = *tz.p;
    let av = Caja {
        x: caja.x + dx + bento::RELLENO,
        y: caja.y + bento::RELLENO,
        w: bento::AVATAR,
        h: bento::AVATAR,
    };
    // El intercambio baja la cabecera y la desvanece; la nueva sube mientras aparece.
    let av_dy = Caja {
        y: av.y + c.dy,
        ..av
    };
    let cabecera = Caja {
        x: caja.x,
        w: caja.w,
        ..av
    };
    tz.con_capa(cabecera, c.dy, c.alfa, |tz| {
        tz.degrade(av_dy, 0.0, bento::RADIO_FILA);
        tz.texto(
            &inicial(&c.nombre),
            40.0,
            NEGRITA,
            p.surface,
            av_dy.x + av_dy.w / 2.0,
            av_dy.y + av_dy.h / 2.0,
            0.5,
        );
        tz.texto(
            &c.nombre,
            bento::T_TITULO,
            NEGRITA,
            p.on_surface,
            av_dy.der() + 16.0,
            av_dy.y + av_dy.h / 2.0,
            0.0,
        );
    });

    // La caja de la clave: tinte, candado a la izquierda, ojo a la derecha.
    let f = bento::clave(caja);
    let ico = tz.fila(f, dx);
    tz.icono(G_CANDADO, p.on_surface_variant, Caja { x: ico.x, ..ico });
    let ojo = caja_ojo(Caja { x: f.x + dx, ..f });
    let color_ojo = mezclar(&p.on_surface_variant, &p.on_surface, e.hover_valor(Toque::Ojo, t));
    tz.icono(if e.ojo { G_OJO_TACHADO } else { G_OJO }, color_ojo, ojo);

    let rojo = e.rojo.valor(t);
    let centro = f.y + f.h / 2.0;
    let origen = f.x + dx + CLAVE_X;
    // Los avisos van adentro de la caja, a la izquierda del ojo; los puntos usan lo que sobra.
    let mut der = ojo.x - 4.0;
    if e.mayus {
        let m = Caja {
            x: der - bento::ICONO_CAJA,
            ..ojo
        };
        tz.icono(G_MAYUS, p.on_surface_variant, m);
        der = m.x;
    }
    if rojo > 0.01 {
        let c = con_alfa(&p.error, rojo);
        let aviso = tr!("Clave incorrecta");
        tz.texto(aviso, bento::T_ETIQUETA, 400.0, c, der, centro, 1.0);
        der -= aviso.chars().count() as f32 * bento::T_ETIQUETA * 0.6 + 8.0;
    }
    // Con el ojo abierto se ven los caracteres (si el texto ya llegó al render); si no, puntos.
    let letras: Option<Vec<char>> = e
        .texto
        .as_ref()
        .filter(|_| e.ojo)
        .map(|s| String::from_utf8_lossy(s.bytes()).chars().collect::<Vec<_>>())
        .filter(|v| v.len() == e.campo.n);
    // Lo que no cabe se va por los costados (`ventana`); el aviso del fallo tapa el final.
    let Campo { n, pos, primero } = e.campo;
    let paso = paso(letras.is_some());
    let fin = n.min(primero + caben(der - f.x - dx, letras.is_some()));
    for i in primero..fin {
        let base = match &letras {
            Some(v) => match Clase::de(v[i]) {
                Clase::Letra => p.on_surface,
                Clase::Numero => con_matiz(&p.primary, MATIZ_NUMERO),
                Clase::Simbolo => con_matiz(&p.primary, MATIZ_SIMBOLO),
            },
            None => match TINTES[i % TINTES.len()] {
                None => p.on_surface,
                Some(0) => mezclar(&p.on_surface, &p.primary, 0.6),
                Some(_) => mezclar(&p.on_surface, &p.tertiary, 0.6),
            },
        };
        let mut color = mezclar(&base, &p.error, rojo);
        let mut radio = PUNTO;
        // El último en entrar aparece, y si es un punto crece de 0,6 a 1.
        if i + 1 == pos {
            let f = ease_out(acotar(seg(t - e.t_agregado) / seg(PUNTO_MS * MS), 0.0, 1.0));
            radio *= 0.6 + 0.4 * f;
            color = con_alfa(&color, f);
        }
        let x = origen + (i - primero) as f32 * paso;
        match &letras {
            Some(v) => {
                tz.texto(&v[i].to_string(), bento::T_CUERPO, 500.0, color, x, centro, 0.0);
            }
            None => {
                let c0 = Circle::new(((x + paso / 2.0) as f64, centro as f64), radio as f64);
                tz.s.fill(Fill::NonZero, tz.tr(), pincel(&color), None, &c0);
            }
        }
    }
    if n == 0 && rojo <= 0.01 {
        let verificando = e.modo == Modo::Verificando;
        tz.texto(
            if verificando { tr!("Verificando…") } else { tr!("clave") },
            bento::T_CUERPO,
            400.0,
            p.on_surface_variant,
            origen + CURSOR_ANCHO + 4.0,
            centro,
            0.0,
        );
    }
    // El cursor respira con un fundido mientras pasa algo (`Estado::cursor_alfa`) y se esconde
    // con el fallo y mientras se verifica.
    let alfa_cursor = e.cursor_alfa(t);
    if rojo <= 0.01 && e.modo == Modo::Normal && alfa_cursor > 0.01 {
        let cur = Caja {
            x: origen + (pos - primero) as f32 * paso - CURSOR_ANCHO / 2.0,
            y: centro - CURSOR_ALTO / 2.0,
            w: CURSOR_ANCHO,
            h: CURSOR_ALTO,
        };
        tz.rect(cur, 0.0, 0.0, con_alfa(&p.primary, alfa_cursor));
    }

    // Las demás cuentas, a 8 de la caja de la clave.
    for (i, (nombre, alfa)) in c.otras.iter().enumerate() {
        let fo = bento::otra(caja, i);
        let ic = tz.fila_h(fo, dx, e.hover_valor(Toque::Cuenta(i), t));
        let color = [p.primary, p.on_surface_variant, p.tertiary][i % 3];
        tz.con_capa(fo, 0.0, *alfa, |tz| {
            tz.rect(ic, 0.0, bento::RADIO_FILA, color);
            tz.texto(
                &inicial(nombre),
                bento::T_CUERPO,
                NEGRITA,
                p.surface,
                ic.x + ic.w / 2.0,
                ic.y + ic.h / 2.0,
                0.5,
            );
            tz.texto(
                nombre,
                bento::T_CUERPO,
                400.0,
                p.on_surface,
                ic.der() + 12.0,
                fo.y + fo.h / 2.0,
                0.0,
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La fecha más larga de cada idioma entra en la tarjeta del reloj.
    #[test]
    fn la_fecha_mas_larga_entra_en_la_tarjeta() {
        let mut textos = morgan_motor::texto::Textos::new();
        for fecha in ["miércoles 30 de septiembre", "Wednesday, September 30"] {
            let l = textos.armar_con_peso(&[(fecha, 0)], bento::T_CUERPO, 400.0, 1.0);
            let w = texto::caja(&l).0 as f32;
            let libre = bento::ANCHO_COL - 2.0 * bento::RELLENO;
            assert!(w <= libre, "{fecha}: {w} en {libre}");
        }
    }

    #[test]
    fn el_dia_de_la_semana_y_los_dias_del_mes() {
        // Diciembre de 2026 empieza un martes (el boceto dice que el 21 es lunes).
        assert_eq!(dia_de_semana(2026, 12, 1), 1);
        assert_eq!(dia_de_semana(2026, 12, 21), 0);
        assert_eq!(dia_de_semana(2024, 2, 29), 3);
        assert_eq!(dias_del_mes(2024, 2), 29);
        assert_eq!(dias_del_mes(2100, 2), 28);
        assert_eq!(dias_del_mes(2000, 2), 29);
        assert_eq!(dias_del_mes(2026, 12), 31);
    }

    #[test]
    fn las_semanas_del_mes_cubren_todos_los_dias() {
        let mes = |anio, m| {
            let hueco = dia_de_semana(anio, m, 1);
            let dias = dias_del_mes(anio, m);
            Mes {
                titulo: String::new(),
                iniciales: Default::default(),
                hueco,
                dias,
                hoy: 1,
            }
        };
        // Diciembre de 2026: un hueco y 31 días son 5 filas; febrero de 2027 (lunes a
        // domingo justos) son 4, y el máximo que prevé `bento` es 6.
        assert_eq!(mes(2026, 12).semanas(), 5);
        assert_eq!(mes(2027, 2).semanas(), 4);
        assert_eq!(mes(2026, 3).semanas(), 6);
        for a in 2020..2040 {
            for m in 1..=12 {
                assert!(mes(a, m).semanas() <= 6, "{a}-{m}");
            }
        }
    }

    fn completa() -> Foto {
        use morgan_ipc::foto::*;
        Foto {
            red: Some(Red {
                nombre: "casa".into(),
                wifi: true,
            }),
            bateria: Some(Bateria {
                porcentaje: 80,
                cargando: false,
            }),
            teclado: Some("latam".into()),
            clima: Some(Clima {
                glifo: "x".into(),
                descripcion: "Nublado".into(),
                temperatura: "20°".into(),
            }),
            reproduccion: Some(Reproduccion {
                titulo: "t".into(),
                artista: "a".into(),
                reproduciendo: true,
                puede_anterior: true,
                puede_siguiente: true,
                caratula: None,
            }),
            avisos: vec![
                Aviso {
                    app: "Discord".into(),
                    cuantas: 2
                };
                5
            ],
            agenda: Vec::new(),
            sin_suspender: Vec::new(),
        }
    }

    #[test]
    fn las_tarjetas_de_datos_aparecen_solo_si_la_foto_los_trae() {
        let f = completa();
        let (est, av) = (filas_estado(&f), filas_avisos(&f));
        assert_eq!((est, av), (3, 3));
        let todas = columnas(bento::bloqueo(5, 0, est, av), &f);
        assert_eq!(todas.len(), 3);
        assert_eq!(todas.iter().flatten().count(), 8);
        // Sin foto, el bloqueo queda en las dos columnas de siempre y el greeter en tres.
        let vacia = Foto::default();
        let b = columnas(bento::bloqueo(5, 0, 0, 0), &vacia);
        assert_eq!(b.len(), 2);
        let g = columnas(bento::greeter(5, 2, 0), &vacia);
        assert_eq!(g.len(), 3);
        assert_eq!(g[2], vec![Pieza::Energia]);
        // Una PC sin batería ni teclado: la tarjeta de estado tiene una sola fila.
        let mut f = completa();
        (f.bateria, f.teclado) = (None, None);
        assert_eq!(filas_estado(&f), 1);
    }

    fn foto_con_estado() -> Foto {
        use morgan_ipc::foto::*;
        Foto {
            red: Some(Red { nombre: "x".into(), wifi: false }),
            bateria: Some(Bateria { porcentaje: 50, cargando: false }),
            teclado: Some("us".into()),
            ..Foto::default()
        }
    }

    #[test]
    fn la_energia_se_toca_en_el_bloqueo_y_en_el_greeter() {
        let (ancho, alto) = (1600.0, 900.0);
        let foto = foto_con_estado();
        let en = |c: Caja| (c.x + c.w / 2.0, c.y + c.h / 2.0);
        for otras in [None, Some(2)] {
            let todas = match otras {
                Some(o) => bento::greeter(Mes::ahora().semanas(), o as u8, 3),
                None => bento::bloqueo(Mes::ahora().semanas(), 0, 3, 0),
            };
            let cols = columnas(todas, &foto);
            let energia = bento::colocar(&cols, ancho, alto, 1.0)
                .into_iter()
                .find(|(p, _)| *p == Pieza::Energia)
                .unwrap()
                .1;
            for (i, a) in Accion::TODAS.into_iter().enumerate() {
                let fila = fila_en(energia, bajo_etiqueta(energia), i as u8);
                assert_eq!(toque((ancho, alto), otras, &foto, en(fila)), Some(Toque::Energia(a)));
            }
        }
        assert!(!Accion::Suspender.confirma() && Accion::Apagar.confirma());
    }

    #[test]
    fn los_botones_del_reproductor_se_tocan_solo_si_pueden() {
        let (ancho, alto) = (1600.0, 900.0);
        let mut foto = foto_con_estado();
        foto.reproduccion = Some(morgan_ipc::foto::Reproduccion {
            titulo: "a".into(),
            artista: "b".into(),
            reproduciendo: true,
            puede_anterior: false,
            puede_siguiente: true,
            caratula: None,
        });
        let en = |c: Caja| (c.x + c.w / 2.0, c.y + c.h / 2.0);
        let cols = columnas(bento::bloqueo(Mes::ahora().semanas(), 0, 3, 0), &foto);
        let caja = bento::colocar(&cols, ancho, alto, 1.0)
            .into_iter()
            .find(|(p, _)| *p == Pieza::Reproduccion)
            .unwrap()
            .1;
        let [ant, play, sig] = botones(caja);
        assert!(play.abajo() <= caja.abajo() - bento::RELLENO + 0.01);
        let en_boton = |c| toque((ancho, alto), None, &foto, en(c));
        assert_eq!(en_boton(ant), None);
        assert_eq!(en_boton(play), Some(Toque::Repro(Boton::Play)));
        assert_eq!(en_boton(sig), Some(Toque::Repro(Boton::Siguiente)));
        foto.reproduccion = None;
        assert_eq!(toque((ancho, alto), None, &foto, en(play)), None);
    }

    #[test]
    fn de_la_agenda_se_ven_dos_que_no_hayan_pasado() {
        let ahora = 1_800_000_000;
        let ev = |inicio| Evento {
            inicio,
            dia_entero: false,
            titulo: String::new(),
        };
        let foto = Foto {
            agenda: vec![ev(ahora - 3_600), ev(ahora - 60), ev(ahora + 60), ev(ahora + 120)],
            ..Foto::default()
        };
        let v: Vec<i64> = proximos(&foto, ahora).iter().map(|e| e.inicio - ahora).collect();
        assert_eq!(v, [-60, 60]);
        // Tres días después ya no queda ninguno.
        assert!(proximos(&foto, ahora + 3 * 86_400).is_empty());
    }

    #[test]
    fn el_toque_cae_en_las_filas_que_se_dibujan() {
        let (ancho, alto) = (1600.0, 900.0);
        let foto = foto_con_estado();
        let cols = columnas(bento::greeter(Mes::ahora().semanas(), 2, 3), &foto);
        let cajas = bento::colocar(&cols, ancho, alto, 1.0);
        let en = |c: Caja| (c.x + c.w / 2.0, c.y + c.h / 2.0);
        let cuenta = cajas
            .iter()
            .find(|(p, _)| matches!(p, Pieza::Cuenta { .. }))
            .unwrap()
            .1;
        for i in 0..2 {
            let t = toque((ancho, alto), Some(2), &foto, en(bento::otra(cuenta, i)));
            assert_eq!(t, Some(Toque::Cuenta(i)));
        }
        // La caja de la clave lleva el cursor; la cabecera no es nada.
        let clave = bento::clave(cuenta);
        assert_eq!(toque((ancho, alto), Some(2), &foto, en(clave)), Some(Toque::Clave));
        for ver in [false, true] {
            let c = campo(0, 6, 6, false, ver);
            let click = |i: f32| {
                let x = clave.x + CLAVE_X + i * paso(ver);
                posicion((ancho, alto), Some(2), &foto, x, c, (false, ver))
            };
            // Entre dos, el más cercano; antes del primero y después del último, las puntas.
            assert_eq!([-3.0, 0.4, 2.6, 40.0].map(click), [0, 0, 3, 6].map(Some));
        }
        assert_eq!(toque((ancho, alto), Some(2), &foto, (cuenta.x + 30.0, cuenta.y + 30.0)), None);
        let sesion = cajas.iter().find(|(p, _)| *p == Pieza::Sesion).unwrap().1;
        let fila = fila_en(sesion, bajo_etiqueta(sesion), 0);
        assert_eq!(toque((ancho, alto), Some(2), &foto, en(fila)), Some(Toque::Sesion));
        // Con una pantalla chica el bloque se achica y el toque lo sigue.
        let k = bento::factor(1200.0, 675.0);
        assert_eq!(k, 0.75);
        let cols = columnas(bento::greeter(Mes::ahora().semanas(), 2, 3), &foto);
        let cuenta = bento::colocar(&cols, 1200.0 / k, 675.0 / k, 1.0)
            .into_iter()
            .find(|(p, _)| matches!(p, Pieza::Cuenta { .. }))
            .unwrap()
            .1;
        let (x, y) = en(bento::otra(cuenta, 1));
        assert_eq!(toque((1200.0, 675.0), Some(2), &foto, (x * k, y * k)), Some(Toque::Cuenta(1)));
    }

    #[test]
    fn la_clave_larga_se_corre_con_el_cursor() {
        // Al final se ven los últimos; volver no corre nada hasta llegar al borde.
        assert_eq!(ventana(0, 20, 20, 10), 10);
        assert_eq!(ventana(10, 12, 20, 10), 10);
        assert_eq!(ventana(10, 9, 20, 10), 9);
        assert_eq!(ventana(9, 0, 20, 10), 0);
        assert_eq!(ventana(0, 11, 20, 10), 1);
        // Al borrar no queda lugar vacío a la derecha, y si entra toda no se corre.
        assert_eq!(ventana(10, 15, 15, 10), 5);
        assert_eq!(ventana(5, 3, 8, 10), 0);
    }

    #[test]
    fn los_numeros_y_los_simbolos_se_distinguen_del_acento_del_tema() {
        let acento = [1.0, 0.69, 0.78, 1.0]; // un rosado como el del tema de hoy
        let (n, s) = (con_matiz(&acento, MATIZ_NUMERO), con_matiz(&acento, MATIZ_SIMBOLO));
        assert!(n[2] > n[0], "el número es azulado: {n:?}");
        assert!(s[0] > s[2] && s[0] > s[1], "el símbolo es rojizo: {s:?}");
        assert!(n[3] == 1.0 && s[3] == 1.0);
    }

    #[test]
    fn la_hora_cambia_solo_en_los_digitos_que_cambian() {
        let (igual, antes, ahora) = partes_reloj("12:59", "13:00");
        assert_eq!((igual.as_str(), antes.as_str(), ahora.as_str()), ("1 :  ", " 2 59", " 3 00"));
        let (igual, antes, ahora) = partes_reloj("", "09:05");
        assert_eq!((igual.as_str(), antes.as_str(), ahora.as_str()), ("     ", "     ", "09:05"));
    }

    #[test]
    fn lo_que_no_entra_se_corta_con_puntos_suspensivos() {
        assert_eq!(recortar("casa", 18), "casa");
        assert_eq!(
            recortar("Conexión cableada número uno", 18).chars().count(),
            18
        );
        assert!(recortar("Conexión cableada número uno", 18).ends_with('…'));
    }
}
