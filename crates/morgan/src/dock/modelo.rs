//! Lo que el dock muestra, sin Wayland ni GTK: qué apps van, en qué orden, sus marcas y dónde
//! cae cada una. Una app es una pieza: primero las más usadas, en un orden que no cambia
//! mientras morgan corre; después las otras abiertas, en el orden en que se abrieron; y al
//! final, después de la raya, la sección de la bandeja: lo que está en el dock solo por tener
//! ícono de bandeja. El ícono de bandeja de una app que ya tiene pieza se le junta a ella.

use std::collections::{BTreeSet, HashSet};

use morgan_motor::vello::kurbo::Rect;

use crate::barra::modelo::etiqueta;
use crate::compositor::{CambioVentanas, Cliente};

pub const CELDA_ANCHO: f64 = 51.0;
pub const CELDA_ALTO: f64 = 48.0;
pub const ICONO: f64 = 38.0;
const ENTRE_CELDAS: f64 = 5.0;
/// Antes y después de la raya que aparta la sección de la bandeja.
const ENTRE_RAYA: f64 = 5.0;
const RELLENO_X: f64 = 8.0;
const RELLENO_ARRIBA: f64 = 7.0;
const RELLENO_ABAJO: f64 = 5.0;
pub const ENTRE_CELDA_Y_MARCAS: f64 = 3.0;
pub const ALTO_MARCAS: f64 = 10.0;
/// El alto de las marcas: el diámetro del punto y el grueso de la raya.
pub const ALTO_PUNTO: f64 = 4.0;
/// El largo de la raya de foco; también el de la raya de una cuota.
pub const RAYA_FOCO: f64 = 14.0;
/// El lugar del brillo del anillo; también lo que queda libre hasta el borde de la pantalla.
const MARGEN: f64 = 10.0;

const ALTO_ISLA: f64 =
    RELLENO_ARRIBA + CELDA_ALTO + ENTRE_CELDA_Y_MARCAS + ALTO_MARCAS + RELLENO_ABAJO;
/// El alto de la capa, con el brillo arriba y abajo.
pub const ALTO_CAPA: u32 = (ALTO_ISLA + 2.0 * MARGEN) as u32;
/// Lo que se les quita a las ventanas: hasta el borde de arriba de la isla.
pub const ZONA: u32 = (ALTO_ISLA + MARGEN) as u32;

/// Con más ventanas no suman más puntos: ya no se cuentan de un vistazo.
const TOPE_MARCAS: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Abierta {
    pub direccion: String,
    pub clase: String,
    pub titulo: String,
    pub ws: i64,
    /// `focusHistoryID`: 0 es la última que tuvo el foco.
    pub historia: i32,
    pub juego: bool,
    pub pid: Option<u32>,
}

/// Las que el dock puede mostrar: sin clase no hay app con la que juntarlas.
pub fn de_clientes(clientes: &[Cliente]) -> Vec<Abierta> {
    clientes
        .iter()
        .filter(|c| !c.clase.is_empty())
        .map(|c| Abierta {
            juego: c.juego,
            direccion: c.id.clone(),
            clase: c.clase.clone(),
            titulo: c.titulo.clone(),
            ws: c.ws,
            historia: c.historia,
            pid: c.pid,
        })
        .collect()
}

/// Una app: `clave` es su `.desktop` o, si no tiene, la clase de sus ventanas.
#[derive(Debug, Clone, PartialEq)]
pub struct Conocida {
    pub clave: String,
    pub nombre: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marca {
    /// La ventana con el foco: una raya.
    Foco,
    /// En un workspace que se está viendo: un punto claro.
    Aca,
    /// En otro: un punto apagado.
    Otro,
    /// Corre de fondo, sin ventanas (tiene ícono de bandeja): un punto hueco.
    Fondo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seccion {
    /// Una de las más usadas.
    Usada,
    /// Abierta y no entre las más usadas.
    Abierta,
    /// Está en el dock por su ícono de bandeja.
    Bandeja,
}

/// Un ícono de la bandeja y la app a la que se le junta.
#[derive(Debug, Clone, PartialEq)]
pub struct DeBandeja {
    /// La clave del ítem (bus y ruta).
    pub item: String,
    pub app: Conocida,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fila {
    pub direccion: String,
    /// El id del workspace; `espacio` es su etiqueta.
    pub ws: i64,
    pub espacio: String,
    pub titulo: String,
    pub foco: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pieza {
    pub clave: String,
    pub nombre: String,
    pub filas: Vec<Fila>,
    pub marcas: Vec<Marca>,
    pub foco: bool,
    pub seccion: Seccion,
    /// El ítem de la bandeja que se le juntó.
    pub bandeja: Option<String>,
}

fn etiqueta_de(ws: i64) -> String {
    // Los workspaces especiales tienen id negativo y ningún número que mostrar.
    if ws > 0 {
        etiqueta(ws)
    } else {
        "·".to_owned()
    }
}

pub fn armar(
    frecuentes: &[Conocida],
    abiertas: &[(Conocida, Abierta)],
    activos: &BTreeSet<i64>,
    bandeja: &[DeBandeja],
) -> Vec<Pieza> {
    let item_de = |clave: &str| {
        bandeja
            .iter()
            .find(|b| b.app.clave == clave)
            .map(|b| b.item.clone())
    };
    let pieza = |app: &Conocida, seccion: Seccion| {
        let suyas: Vec<&Abierta> = abiertas
            .iter()
            .filter(|(c, _)| c.clave == app.clave)
            .map(|(_, a)| a)
            .collect();
        let es_foco = |a: &Abierta| a.historia == 0 && activos.contains(&a.ws);
        let marca = |a: &&Abierta| {
            if es_foco(a) {
                Marca::Foco
            } else if activos.contains(&a.ws) {
                Marca::Aca
            } else {
                Marca::Otro
            }
        };
        // Si son más que el tope, la raya de la enfocada no se puede perder.
        let mut marcas: Vec<Marca> = suyas.iter().map(marca).collect();
        marcas.sort_by_key(|m| *m != Marca::Foco);
        marcas.truncate(TOPE_MARCAS);
        let item = item_de(&app.clave);
        if marcas.is_empty() && item.is_some() {
            marcas.push(Marca::Fondo);
        }
        Pieza {
            clave: app.clave.clone(),
            nombre: app.nombre.clone(),
            filas: suyas
                .iter()
                .map(|a| Fila {
                    direccion: a.direccion.clone(),
                    ws: a.ws,
                    espacio: etiqueta_de(a.ws),
                    titulo: a.titulo.clone(),
                    foco: es_foco(a),
                })
                .collect(),
            marcas,
            foco: suyas.iter().any(|a| es_foco(a)),
            seccion,
            bandeja: item,
        }
    };
    let mut v: Vec<Pieza> = frecuentes
        .iter()
        .map(|a| pieza(a, Seccion::Usada))
        .collect();
    let mut vistas: HashSet<&str> = frecuentes.iter().map(|a| a.clave.as_str()).collect();
    // Lo que tiene ícono de bandeja va a su sección aunque abra ventanas: no se muda.
    let de_bandeja: HashSet<&str> = bandeja.iter().map(|b| b.app.clave.as_str()).collect();
    for (c, _) in abiertas {
        if !de_bandeja.contains(c.clave.as_str()) && vistas.insert(&c.clave) {
            v.push(pieza(c, Seccion::Abierta));
        }
    }
    for b in bandeja {
        if vistas.insert(&b.app.clave) {
            v.push(pieza(&b.app, Seccion::Bandeja));
        }
    }
    v
}

/// El orden que eligió el usuario arrastrando: cada tramo (las apps, la bandeja) por separado,
/// primero lo que está en `orden` y en ese orden, y después lo nuevo, en el de siempre.
pub fn ordenar(piezas: &mut [Pieza], orden: &[String]) {
    let lugar = |p: &Pieza| {
        orden
            .iter()
            .position(|c| *c == p.clave)
            .unwrap_or(usize::MAX)
    };
    piezas.sort_by_key(|p| (p.seccion == Seccion::Bandeja, lugar(p)));
}

/// El orden guardado después de soltar: `nuevo` es lo que se ve, ya movido. Las que se ven se
/// reparten los lugares que ocupaban en lo guardado, así las que no están (cerradas, las que
/// no entran) conservan el suyo; `piezas` (en el orden de antes) suma lo que no estaba.
pub fn reordenar(orden: &[String], piezas: &[String], nuevo: &[String]) -> Vec<String> {
    let mut v: Vec<String> = orden.to_vec();
    for c in piezas.iter().chain(nuevo) {
        if !v.contains(c) {
            v.push(c.clone());
        }
    }
    let mut siguiente = nuevo.iter();
    for c in &mut v {
        if nuevo.contains(c)
            && let Some(n) = siguiente.next()
        {
            c.clone_from(n);
        }
    }
    v
}

/// El tramo de la celda `i`: las de su misma sección, apps o bandeja, que van seguidas.
pub fn tramo(bandeja: &[bool], i: usize) -> std::ops::RangeInclusive<usize> {
    let Some(&b) = bandeja.get(i) else {
        return i..=i;
    };
    let desde = bandeja[..i]
        .iter()
        .rposition(|&x| x != b)
        .map_or(0, |j| j + 1);
    let hasta = bandeja[i..]
        .iter()
        .position(|&x| x != b)
        .map_or(bandeja.len(), |j| i + j)
        - 1;
    desde..=hasta
}

/// Dónde cae la celda `de` arrastrada `dx`: la celda del tramo más cerca de su centro.
pub fn destino(
    celdas: &[Rect],
    tramo: &std::ops::RangeInclusive<usize>,
    de: usize,
    dx: f64,
) -> usize {
    let Some(c) = celdas.get(de) else { return de };
    let x = c.center().x + dx;
    tramo
        .clone()
        .filter(|&j| j < celdas.len())
        .min_by(|&a, &b| {
            (celdas[a].center().x - x)
                .abs()
                .total_cmp(&(celdas[b].center().x - x).abs())
        })
        .unwrap_or(de)
}

/// La celda en que se ve la que estaba en `j` mientras `de` se arrastra hasta `a`.
pub fn corrida(j: usize, de: usize, a: usize) -> usize {
    if de < a && j > de && j <= a {
        j - 1
    } else if a < de && j >= a && j < de {
        j + 1
    } else {
        j
    }
}

/// Cuántas celdas de apps entran en una salida de `ancho`, con `cuotas` celdas de cuotas al final
/// (que van siempre, apartadas por su raya).
pub fn tope(ancho: f64, cuotas: usize) -> usize {
    let rayas = if cuotas > 0 { 2.0 } else { 1.0 };
    let libre = ancho
        - 2.0 * (MARGEN + RELLENO_X)
        - rayas * (2.0 * ENTRE_RAYA + 1.0)
        - cuotas as f64 * (CELDA_ANCHO + ENTRE_CELDAS);
    (((libre + ENTRE_CELDAS) / (CELDA_ANCHO + ENTRE_CELDAS))
        .floor()
        .max(0.0)) as usize
}

/// Las que se muestran si no entran todas (índices de `piezas`): primero se van las usadas que
/// no están abiertas ni de fondo, las últimas primero, y recién después las otras. La sección
/// de la bandeja va entera siempre, sean cuantos sean sus íconos.
pub fn entran(piezas: &[Pieza], tope: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..piezas.len()).collect();
    let de_app = |i: usize| piezas[i].seccion != Seccion::Bandeja;
    while v.len() > tope {
        let cerrada = v
            .iter()
            .rposition(|&i| de_app(i) && piezas[i].filas.is_empty() && piezas[i].bandeja.is_none());
        let Some(i) = cerrada.or_else(|| v.iter().rposition(|&i| de_app(i))) else {
            break;
        };
        v.remove(i);
    }
    v
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Disposicion {
    /// La caja del fondo; vacía si no hay nada que mostrar.
    pub isla: Option<Rect>,
    /// Las de las apps y la bandeja, y al final las de las cuotas.
    pub celdas: Vec<Rect>,
    /// La x de la raya de la bandeja.
    pub raya: Option<f64>,
    /// La x de la raya que aparta las cuotas.
    pub raya_cuotas: Option<f64>,
}

/// La isla centrada abajo en una capa de `ancho`, con una celda por cada una de `bandeja`
/// (si es de la sección de la bandeja, que va al final) y `cuotas` celdas más, después de otra
/// raya.
pub fn disponer(ancho: f64, bandeja: &[bool], cuotas: usize) -> Disposicion {
    if bandeja.is_empty() && cuotas == 0 {
        return Disposicion::default();
    }
    let con_raya = bandeja.iter().any(|b| !*b) && bandeja.iter().any(|b| *b);
    let raya_cuotas = cuotas > 0 && !bandeja.is_empty();
    let n = (bandeja.len() + cuotas) as f64;
    let por_raya = 2.0 * ENTRE_RAYA + 1.0 - ENTRE_CELDAS;
    let w = 2.0 * RELLENO_X
        + n * CELDA_ANCHO
        + (n - 1.0) * ENTRE_CELDAS
        + if con_raya { por_raya } else { 0.0 }
        + if raya_cuotas { por_raya } else { 0.0 };
    let x0 = ((ancho - w) / 2.0).floor();
    let y0 = MARGEN;
    let isla = Rect::new(x0, y0, x0 + w, y0 + ALTO_ISLA);
    let y = y0 + RELLENO_ARRIBA;
    let mut d = Disposicion {
        isla: Some(isla),
        celdas: Vec::with_capacity(bandeja.len() + cuotas),
        raya: None,
        raya_cuotas: None,
    };
    let mut x = x0 + RELLENO_X;
    let celda = |x: &mut f64, d: &mut Disposicion| {
        d.celdas
            .push(Rect::new(*x, y, *x + CELDA_ANCHO, y + CELDA_ALTO));
        *x += CELDA_ANCHO + ENTRE_CELDAS;
    };
    let raya = |x: &mut f64| {
        let r = *x - ENTRE_CELDAS + ENTRE_RAYA;
        *x = r + 1.0 + ENTRE_RAYA;
        r
    };
    for (i, b) in bandeja.iter().enumerate() {
        if con_raya && i > 0 && !bandeja[i - 1] && *b {
            d.raya = Some(raya(&mut x));
        }
        celda(&mut x, &mut d);
    }
    if raya_cuotas {
        d.raya_cuotas = Some(raya(&mut x));
    }
    for _ in 0..cuotas {
        celda(&mut x, &mut d);
    }
    d
}

impl Disposicion {
    /// La celda bajo el puntero: sin huecos entre celdas y hasta el borde de la pantalla, para
    /// acertarle al ícono con solo tirar el mouse para abajo.
    pub fn celda_en(&self, x: f64, y: f64) -> Option<usize> {
        let isla = self.isla?;
        if y < isla.y0 {
            return None;
        }
        self.celdas
            .iter()
            .position(|c| x >= c.x0 - ENTRE_CELDAS / 2.0 && x < c.x1 + ENTRE_CELDAS / 2.0)
    }

    /// Lo que recibe el puntero. Oculta, una tira en el borde de abajo.
    pub fn region(&self, alto: f64, visible: bool) -> Option<Rect> {
        let isla = self.isla?;
        let y0 = if visible { isla.y0 } else { alto - 2.0 };
        Some(Rect::new(isla.x0, y0, isla.x1, alto))
    }
}

/// La marca sobre la que dibujar, centrada en `cx`: (x, ancho) de cada una.
pub fn marcas_en(cx: f64, marcas: &[Marca]) -> Vec<(f64, f64)> {
    const PUNTO: f64 = ALTO_PUNTO;
    const ENTRE: f64 = 3.0;
    let ancho = |m: &Marca| if *m == Marca::Foco { RAYA_FOCO } else { PUNTO };
    let total: f64 =
        marcas.iter().map(ancho).sum::<f64>() + ENTRE * marcas.len().saturating_sub(1) as f64;
    let mut x = cx - total / 2.0;
    marcas
        .iter()
        .map(|m| {
            let r = (x, ancho(m));
            x += r.1 + ENTRE;
            r
        })
        .collect()
}

/// A qué ventana va un click en la app: la siguiente a la enfocada, y si ninguna de las suyas
/// tiene el foco, la primera.
pub fn siguiente(filas: &[Fila]) -> Option<&str> {
    let i = filas.iter().position(|f| f.foco).map_or(0, |i| i + 1);
    filas
        .get(i % filas.len().max(1))
        .map(|f| f.direccion.as_str())
}

/// Las ventanas que aparecieron desde la última lectura, para contar el uso de cada app sin
/// importar desde dónde se abrió. Las que ya estaban en la primera lectura no cuentan: morgan
/// pudo reiniciarse, y no son ventanas nuevas.
#[derive(Debug, Default)]
pub struct Contador {
    vistas: Option<HashSet<String>>,
}

impl Contador {
    pub fn nuevas<'a>(&mut self, ventanas: &'a [Abierta]) -> Vec<&'a Abierta> {
        let actuales: HashSet<String> = ventanas.iter().map(|v| v.direccion.clone()).collect();
        let nuevas = match &self.vistas {
            Some(vistas) => ventanas
                .iter()
                .filter(|v| !vistas.contains(&v.direccion) && !v.juego)
                .collect(),
            None => Vec::new(),
        };
        self.vistas = Some(actuales);
        nuevas
    }
}

/// Lo que obliga a releer las ventanas. Un título que cambia importa solo con el globo
/// abierto.
#[derive(Debug, Default)]
pub struct Filtro;

impl Filtro {
    pub fn importa(&mut self, cambio: &CambioVentanas, globo_abierto: bool) -> bool {
        match cambio {
            CambioVentanas::Lista | CambioVentanas::Foco(_) => true,
            CambioVentanas::Titulo => globo_abierto,
        }
    }
}

/// Las `n` más usadas que siguen instaladas. `app` dice el nombre de una, o que ya no está. A
/// igual uso, por id: el orden no depende de nada más.
pub fn mas_usadas(
    usos: &[(&str, u32)],
    app: impl Fn(&str) -> Option<String>,
    n: usize,
) -> Vec<Conocida> {
    let mut v = usos.to_vec();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v.into_iter()
        .filter_map(|(id, _)| {
            Some(Conocida {
                clave: id.to_owned(),
                nombre: app(id)?,
            })
        })
        .take(n)
        .collect()
}

/// Si sobra lugar entre las `n` usadas, lo ocupa `app`, que se acaba de abrir: va al final y lo
/// que ya estaba no se mueve. Sin esto, con poco historial, lo que se cierra desaparece del dock
/// hasta el próximo arranque.
pub fn ocupar_libre(usadas: &mut Vec<Conocida>, app: Conocida, n: usize) {
    if usadas.len() < n && !usadas.iter().any(|u| u.clave == app.clave) {
        usadas.push(app);
    }
}

/// La unidad de systemd de un proceso (la última línea de `/proc/PID/cgroup`) dice con qué app
/// se lanzó: `app-steam@autostart.service`, `app-vesktop-104722.scope` (el número es del que lo
/// lanzó), `app-gnome-foo-12.scope` (con el lanzador adelante). Devuelve los `.desktop` posibles
/// y si es un scope: lo que corre en un scope puede ser algo que se abrió desde otra app (una
/// terminal), así que hay que confirmarlo.
pub fn apps_de_unidad(cgroup: &str) -> Option<(Vec<String>, bool)> {
    let unidad = cgroup.lines().last()?.rsplit('/').next()?;
    let unidad = unidad.replace("\\x2d", "-");
    let resto = unidad.strip_prefix("app-")?;
    let (nombre, scope) = if let Some(r) = resto.strip_suffix(".scope") {
        // El número de proceso del final.
        let r = r
            .rsplit_once('-')
            .filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
            .map_or(r, |(a, _)| a);
        (r, true)
    } else {
        let r = resto.strip_suffix(".service")?;
        (r.split_once('@').map_or(r, |(a, _)| a), false)
    };
    if nombre.is_empty() {
        return None;
    }
    let mut ids = vec![format!("{nombre}.desktop")];
    if let Some((_, sin_lanzador)) = nombre.split_once('-') {
        ids.push(format!("{sin_lanzador}.desktop"));
    }
    Some((ids, scope))
}

/// `pid` es `ancestro` o un proceso suyo. `padre` lee el padre de un proceso.
pub fn desciende(pid: u32, ancestro: u32, padre: impl Fn(u32) -> Option<u32>) -> bool {
    let mut actual = pid;
    // Tope por si `/proc` cambia a mitad de camino y arma un ciclo.
    for _ in 0..64 {
        if actual == ancestro {
            return true;
        }
        match padre(actual) {
            Some(p) if p > 1 => actual = p,
            _ => return false,
        }
    }
    false
}

/// La abrió otra app: entre los ancestros de su proceso hay una ventana de otra clase (imv o
/// mpv que abre yazi, lo que se lanza desde una terminal). Lo que se abre con el lanzador, el
/// dock o un atajo cuelga de systemd o del compositor, que no tienen ventanas. Una app que abre
/// otra ventana suya (Steam y sus `steamwebhelper`) no cuenta como otra.
pub fn abierta_por_otra(
    nueva: &Abierta,
    ventanas: &[Abierta],
    padre: impl Fn(u32) -> Option<u32>,
) -> bool {
    let Some(arriba) = nueva.pid.and_then(&padre) else {
        return false;
    };
    ventanas
        .iter()
        .filter(|v| v.clase != nueva.clase)
        .filter_map(|v| v.pid)
        .any(|v| desciende(arriba, v, &padre))
}

/// La app de un ícono de bandeja por sus ventanas: la que es del mismo proceso, o de uno que
/// lanzó (Steam y su `steamwebhelper`). No al revés: lo que se abrió desde una terminal no es
/// de la terminal. Los juegos no cuentan, aunque Steam los lance.
pub fn de_ventanas(
    pid: u32,
    abiertas: &[(Conocida, Abierta)],
    padre: impl Fn(u32) -> Option<u32>,
) -> Option<Conocida> {
    let sin_juegos = || abiertas.iter().filter(|(_, a)| !a.juego);
    sin_juegos()
        .find(|(_, a)| a.pid == Some(pid))
        .or_else(|| sin_juegos().find(|(_, a)| a.pid.is_some_and(|p| desciende(p, pid, &padre))))
        .map(|(c, _)| c.clone())
}

/// Un `.desktop` candidato para un proceso, sin depender de GIO.
pub struct CandidatoDesktop<'a> {
    pub id: &'a str,
    pub ejecutable: Option<&'a str>,
    pub wm_class: Option<&'a str>,
    /// `Exec` solo lanza el binario (con o sin códigos `%u`, `%F`…), sin argumentos fijos como
    /// `steam://rungameid/...` o `--app-id=...`.
    pub sin_args: bool,
}

/// Qué tan bien encaja un `.desktop` con el nombre del proceso (`exe`/`comm`); más chico es
/// mejor, `None` si no corresponde. Prioriza el id del `.desktop` y `StartupWMClass`, y a igual
/// ejecutable prefiere la entrada sin argumentos fijos para que un acceso directo de un juego o
/// una PWA en `~/.local/share/applications/` no pise a la app (`steam.desktop`, el navegador).
pub fn rango_desktop(c: &CandidatoDesktop<'_>, nombres: &[&str]) -> Option<u8> {
    if nombres.is_empty() {
        return None;
    }
    let id_base = c.id.strip_suffix(".desktop").unwrap_or(c.id);
    let mismo = |s: &str| nombres.iter().any(|n| s.eq_ignore_ascii_case(n));
    let es_ejecutable = c.ejecutable.is_some_and(|e| nombres.contains(&e));
    let id_exacto = mismo(id_base);
    let id_final = id_base.rsplit('.').next().is_some_and(mismo);
    let clase = c.wm_class.is_some_and(mismo);
    match (id_exacto, es_ejecutable, id_final || clase, c.sin_args) {
        (true, true, _, _) => Some(0),
        (true, false, _, _) => Some(1),
        (false, true, true, true) => Some(2),
        (false, true, true, false) => Some(3),
        (false, true, false, true) => Some(4),
        (false, true, false, false) => Some(5),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abierta(dir: &str, clase: &str, ws: i64, historia: i32) -> Abierta {
        Abierta {
            direccion: dir.into(),
            clase: clase.into(),
            titulo: format!("título de {dir}"),
            ws,
            historia,
            juego: false,
            pid: None,
        }
    }

    fn app(clave: &str) -> Conocida {
        Conocida {
            clave: clave.into(),
            nombre: clave.to_uppercase(),
        }
    }

    fn par(clave: &str, a: Abierta) -> (Conocida, Abierta) {
        (app(clave), a)
    }

    fn activos(v: &[i64]) -> BTreeSet<i64> {
        v.iter().copied().collect()
    }

    #[test]
    fn sin_clase_no_entra() {
        let c = |id: &str, clase: &str| Cliente {
            id: id.into(),
            clase: clase.into(),
            titulo: String::new(),
            ws: 1,
            rect: Default::default(),
            salida: String::new(),
            historia: 0,
            juego: clase.starts_with("steam_app_"),
            pid: None,
            inhibe: false,
        };
        let v = de_clientes(&[c("0x1", "kitty"), c("0x5", ""), c("0x6", "steam_app_1")]);
        assert_eq!(
            v.iter().map(|a| a.direccion.as_str()).collect::<Vec<_>>(),
            ["0x1", "0x6"]
        );
        assert!(!v[0].juego);
        assert!(v[1].juego);
    }

    #[test]
    fn un_punto_por_ventana_y_una_raya_para_la_enfocada() {
        let abiertas = [
            par("kitty", abierta("0x1", "kitty", 1, 1)),
            par("kitty", abierta("0x2", "kitty", 1, 0)),
            par("kitty", abierta("0x3", "kitty", 3, 2)),
        ];
        let v = armar(&[], &abiertas, &activos(&[1]), &[]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].marcas, [Marca::Foco, Marca::Aca, Marca::Otro]);
        assert!(v[0].foco);
        assert_eq!(v[0].filas[2].espacio, "III");
    }

    #[test]
    fn sin_foco_en_lo_que_se_ve_no_hay_raya() {
        // La última enfocada quedó en otro workspace: la de este, vacío, no tiene foco.
        let abiertas = [par("kitty", abierta("0x1", "kitty", 2, 0))];
        let v = armar(&[], &abiertas, &activos(&[1]), &[]);
        assert_eq!(v[0].marcas, [Marca::Otro]);
        assert!(!v[0].foco);
    }

    #[test]
    fn las_marcas_tienen_tope_y_la_raya_no_se_pierde() {
        let abiertas: Vec<_> = (0..6)
            .map(|i| par("k", abierta(&format!("0x{i}"), "k", 2, 5 - i)))
            .collect();
        let v = armar(&[], &abiertas, &activos(&[2]), &[]);
        assert_eq!(v[0].marcas.len(), TOPE_MARCAS);
        assert_eq!(v[0].marcas[0], Marca::Foco);
        assert_eq!(v[0].filas.len(), 6);
    }

    #[test]
    fn primero_las_usadas_en_su_orden_y_despues_las_otras_abiertas() {
        let frecuentes = [app("vesktop"), app("obsidian")];
        let abiertas = [
            par("kitty", abierta("0x1", "kitty", 1, 0)),
            par("obsidian", abierta("0x2", "obsidian", 1, 1)),
            par("brave", abierta("0x3", "brave", 1, 2)),
        ];
        let v = armar(&frecuentes, &abiertas, &activos(&[1]), &[]);
        let claves: Vec<_> = v.iter().map(|p| p.clave.as_str()).collect();
        assert_eq!(claves, ["vesktop", "obsidian", "kitty", "brave"]);
        assert!(v[0].marcas.is_empty(), "una usada cerrada no lleva marcas");
        assert_eq!(v[1].marcas.len(), 1, "una usada abierta no se repite");
        assert_eq!(
            v.iter().map(|p| p.seccion).collect::<Vec<_>>(),
            [
                Seccion::Usada,
                Seccion::Usada,
                Seccion::Abierta,
                Seccion::Abierta
            ]
        );
    }

    #[test]
    fn si_no_entran_se_van_primero_las_cerradas() {
        let frecuentes = [app("a"), app("b"), app("c")];
        let abiertas = [
            par("b", abierta("0x1", "b", 1, 0)),
            par("d", abierta("0x2", "d", 1, 1)),
        ];
        let v = armar(&frecuentes, &abiertas, &activos(&[1]), &[]);
        assert_eq!(entran(&v, 4), [0, 1, 2, 3]);
        assert_eq!(entran(&v, 3), [0, 1, 3], "se va c, la última cerrada");
        assert_eq!(entran(&v, 2), [1, 3], "después a");
        assert_eq!(entran(&v, 1), [1], "con todas abiertas, la última");
    }

    #[test]
    fn la_isla_queda_centrada_y_las_celdas_adentro() {
        let d = disponer(1000.0, &[false, false, true], 0);
        let isla = d.isla.unwrap();
        assert!((isla.x0 - (1000.0 - isla.x1)).abs() <= 1.0);
        assert_eq!(isla.height(), ALTO_ISLA);
        for c in &d.celdas {
            assert!(c.x0 >= isla.x0 && c.x1 <= isla.x1);
            assert_eq!(c.width(), CELDA_ANCHO);
        }
        let raya = d.raya.unwrap();
        assert!(raya > d.celdas[1].x1 && raya < d.celdas[2].x0);
    }

    #[test]
    fn con_de_un_solo_tipo_no_hay_raya() {
        assert_eq!(disponer(1000.0, &[true, true], 0).raya, None);
        assert_eq!(disponer(1000.0, &[false, false], 0).raya, None);
        assert_eq!(disponer(1000.0, &[], 0), Disposicion::default());
    }

    #[test]
    fn lo_que_entra_cabe_en_la_salida() {
        for ancho in [400.0, 1280.0, 2560.0] {
            let n = tope(ancho, 0);
            let isla = disponer(ancho, &vec![true; n], 0).isla.unwrap();
            assert!(isla.x0 >= MARGEN, "{ancho}");
            let mitad = n / 2;
            let con_raya: Vec<bool> = (0..n).map(|i| i >= mitad).collect();
            let isla = disponer(ancho, &con_raya, 0).isla.unwrap();
            assert!(isla.x0 >= MARGEN, "{ancho} con raya");
        }
    }

    #[test]
    fn el_puntero_acierta_entre_celdas_y_contra_el_borde_de_abajo() {
        let d = disponer(1000.0, &[true, true], 0);
        let (a, b) = (d.celdas[0], d.celdas[1]);
        let abajo = ALTO_CAPA as f64 - 1.0;
        assert_eq!(d.celda_en(a.center().x, abajo), Some(0));
        assert_eq!(d.celda_en(a.x1 + 1.0, a.y0), Some(0));
        assert_eq!(d.celda_en(b.x0 - 1.0, a.y0), Some(1));
        assert_eq!(d.celda_en(a.center().x, 0.0), None, "arriba de la isla");
        assert_eq!(d.celda_en(0.0, abajo), None, "al costado");
    }

    #[test]
    fn oculta_recibe_el_puntero_solo_en_el_borde() {
        let d = disponer(1000.0, &[true], 0);
        let alto = f64::from(ALTO_CAPA);
        let isla = d.isla.unwrap();
        assert_eq!(d.region(alto, true).unwrap().y0, isla.y0);
        assert_eq!(d.region(alto, false).unwrap().y0, alto - 2.0);
        assert_eq!(d.region(alto, false).unwrap().y1, alto);
    }

    #[test]
    fn las_marcas_quedan_centradas() {
        let m = marcas_en(100.0, &[Marca::Foco, Marca::Aca]);
        let total = m[1].0 + m[1].1 - m[0].0;
        assert_eq!(m[0].0 - (100.0 - total / 2.0), 0.0);
        assert_eq!(m[0].1, 14.0);
        assert_eq!(m[1].1, ALTO_PUNTO);
        assert!(marcas_en(100.0, &[]).is_empty());
    }

    #[test]
    fn un_click_pasa_a_la_siguiente_y_da_la_vuelta() {
        let fila = |d: &str, foco| Fila {
            direccion: d.into(),
            ws: 1,
            espacio: "I".into(),
            titulo: String::new(),
            foco,
        };
        assert_eq!(siguiente(&[fila("a", false), fila("b", false)]), Some("a"));
        assert_eq!(siguiente(&[fila("a", true), fila("b", false)]), Some("b"));
        assert_eq!(siguiente(&[fila("a", false), fila("b", true)]), Some("a"));
        assert_eq!(siguiente(&[fila("a", true)]), Some("a"));
        assert_eq!(siguiente(&[]), None);
    }

    #[test]
    fn cuenta_solo_las_ventanas_nuevas_y_no_los_juegos() {
        let mut c = Contador::default();
        let mut v = vec![abierta("0x1", "kitty", 1, 0)];
        assert!(
            c.nuevas(&v).is_empty(),
            "las de la primera lectura ya estaban"
        );
        assert!(c.nuevas(&v).is_empty());
        v.push(abierta("0x2", "brave", 1, 1));
        assert_eq!(c.nuevas(&v).len(), 1);
        assert!(c.nuevas(&v).is_empty(), "no cuenta dos veces");
        let mut juego = abierta("0x3", "steam_app_1", 1, 2);
        juego.juego = true;
        v.push(juego);
        assert!(c.nuevas(&v).is_empty());
        v.remove(0);
        assert!(c.nuevas(&v).is_empty(), "cerrar no suma");
    }

    #[test]
    fn un_titulo_que_cambia_no_despierta_con_el_globo_cerrado() {
        let mut f = Filtro;
        assert!(f.importa(&CambioVentanas::Foco("abc".into()), false));
        assert!(!f.importa(&CambioVentanas::Titulo, false));
        assert!(
            f.importa(&CambioVentanas::Titulo, true),
            "con el globo se ve"
        );
        assert!(f.importa(&CambioVentanas::Lista, false));
    }

    fn de_bandeja(item: &str, clave: &str) -> DeBandeja {
        DeBandeja {
            item: item.into(),
            app: app(clave),
        }
    }

    #[test]
    fn la_bandeja_se_junta_a_su_app_o_va_al_final() {
        let frecuentes = [app("steam"), app("kitty")];
        let abiertas = [
            par("kitty", abierta("0x1", "kitty", 1, 0)),
            par("brave", abierta("0x2", "brave", 1, 1)),
            par("openrgb", abierta("0x3", "openrgb", 2, 2)),
        ];
        let bandeja = [
            de_bandeja(":1.5/steam", "steam"),
            de_bandeja(":1.6/rgb", "openrgb"),
            de_bandeja(":1.7/cachy", "bandeja:Cachy-Update"),
        ];
        let v = armar(&frecuentes, &abiertas, &activos(&[1]), &bandeja);
        let claves: Vec<_> = v.iter().map(|p| p.clave.as_str()).collect();
        assert_eq!(
            claves,
            ["steam", "kitty", "brave", "openrgb", "bandeja:Cachy-Update"]
        );
        assert_eq!(
            v[0].bandeja.as_deref(),
            Some(":1.5/steam"),
            "fundida en su pieza"
        );
        assert_eq!(v[0].marcas, [Marca::Fondo], "de fondo, sin ventanas");
        assert_eq!(v[1].marcas, [Marca::Foco]);
        assert_eq!(v[2].seccion, Seccion::Abierta);
        assert_eq!(v[3].seccion, Seccion::Bandeja, "con ventana no se muda");
        assert_eq!(
            v[3].marcas,
            [Marca::Otro],
            "con ventana, su punto de siempre"
        );
        assert_eq!(v[4].seccion, Seccion::Bandeja);
        assert_eq!(v[4].marcas, [Marca::Fondo]);
    }

    #[test]
    fn si_no_entran_lo_de_fondo_se_queda() {
        let frecuentes = [app("a"), app("b")];
        let bandeja = [de_bandeja(":1.5/a", "a")];
        let v = armar(&frecuentes, &[], &activos(&[1]), &bandeja);
        assert_eq!(entran(&v, 1), [0], "se va b, cerrada; a corre de fondo");
    }

    #[test]
    fn la_bandeja_entra_entera_aunque_no_haya_lugar() {
        let frecuentes = [app("a"), app("b")];
        let abiertas = [par("b", abierta("0x1", "b", 1, 0))];
        let bandeja = [de_bandeja(":1.5/x", "x"), de_bandeja(":1.6/y", "y")];
        let v = armar(&frecuentes, &abiertas, &activos(&[1]), &bandeja);
        assert_eq!(v[2].seccion, Seccion::Bandeja);
        assert_eq!(entran(&v, 3), [1, 2, 3], "se va a, cerrada");
        assert_eq!(entran(&v, 2), [2, 3], "después b, aunque esté abierta");
        assert_eq!(entran(&v, 1), [2, 3], "la bandeja no se recorta");
    }

    #[test]
    fn la_raya_aparta_solo_la_bandeja() {
        assert_eq!(disponer(1000.0, &[false, false], 0).raya, None);
        assert_eq!(disponer(1000.0, &[true, true], 0).raya, None);
        let d = disponer(1000.0, &[false, false, true, true], 0);
        let raya = d.raya.unwrap();
        assert!(raya > d.celdas[1].x1 && raya < d.celdas[2].x0);
    }

    #[test]
    fn las_cuotas_van_al_final_tras_su_raya_y_restan_lugar() {
        let d = disponer(1000.0, &[false, true], 3);
        assert_eq!(d.celdas.len(), 5);
        let (raya, cuotas) = (d.raya.unwrap(), d.raya_cuotas.unwrap());
        assert!(raya > d.celdas[0].x1 && raya < d.celdas[1].x0);
        assert!(cuotas > d.celdas[1].x1 && cuotas < d.celdas[2].x0);
        let isla = d.isla.unwrap();
        assert!(d.celdas[4].x1 <= isla.x1);
        // Solas no llevan raya.
        assert_eq!(disponer(1000.0, &[], 2).raya_cuotas, None);
        for ancho in [400.0, 1280.0] {
            let n = tope(ancho, 3);
            assert!(n < tope(ancho, 0));
            let isla = disponer(ancho, &vec![false; n], 3).isla.unwrap();
            assert!(isla.x0 >= MARGEN, "{ancho}");
        }
    }

    #[test]
    fn la_unidad_de_systemd_dice_la_app() {
        let c =
            |u: &str| format!("0::/user.slice/user-1000.slice/user@1000.service/app.slice/{u}\n");
        assert_eq!(
            apps_de_unidad(&c("app-steam@autostart.service")),
            Some((vec!["steam.desktop".into()], false))
        );
        assert_eq!(
            apps_de_unidad(&c("app-vesktop-104722.scope")),
            Some((vec!["vesktop.desktop".into()], true))
        );
        assert_eq!(
            apps_de_unidad(&c("app-arch\\x2dupdate\\x2dtray@autostart.service")),
            Some((
                vec![
                    "arch-update-tray.desktop".into(),
                    "update-tray.desktop".into()
                ],
                false
            ))
        );
        assert_eq!(
            apps_de_unidad(&c("app-gnome-org.gnome.Nautilus-12.scope")).map(|(v, _)| v),
            Some(vec![
                "gnome-org.gnome.Nautilus.desktop".into(),
                "org.gnome.Nautilus.desktop".into()
            ])
        );
        assert_eq!(apps_de_unidad(&c("openrgb.service")), None);
    }

    #[test]
    fn la_bandeja_se_reconoce_por_el_proceso_de_sus_ventanas() {
        // 10 lanza a 11 (Steam y su steamwebhelper) y a 12 (un juego); 20 es una terminal que
        // lanzó a 21.
        let padre = |p: u32| match p {
            11 | 12 => Some(10),
            21 => Some(20),
            _ => Some(1),
        };
        let con_pid = |dir: &str, clase: &str, pid: u32, juego: bool| {
            let mut a = abierta(dir, clase, 1, 0);
            a.pid = Some(pid);
            a.juego = juego;
            par(clase, a)
        };
        let abiertas = [
            con_pid("0x1", "steam_app_1", 12, true),
            con_pid("0x2", "steam", 11, false),
            con_pid("0x3", "kitty", 20, false),
        ];
        assert_eq!(de_ventanas(10, &abiertas, padre).unwrap().clave, "steam");
        assert_eq!(de_ventanas(20, &abiertas, padre).unwrap().clave, "kitty");
        assert_eq!(
            de_ventanas(21, &abiertas, padre),
            None,
            "no es de la terminal"
        );
        assert_eq!(
            de_ventanas(12, &abiertas[..1], padre),
            None,
            "los juegos no cuentan"
        );
    }

    #[test]
    fn lo_que_abre_otra_app_no_es_abrirla_como_tal() {
        // 20 es kitty con yazi adentro (21), que abrió imv (23) por un sh (22); 30 es Steam y
        // 31 un `steamwebhelper` suyo con otra ventana; 40 se abrió con un atajo.
        let padre = |p: u32| match p {
            21 => Some(20),
            22 => Some(21),
            23 => Some(22),
            31 => Some(30),
            _ => Some(1),
        };
        let con_pid = |clase: &str, pid: u32| {
            let mut a = abierta(&format!("0x{pid}"), clase, 1, 0);
            a.pid = Some(pid);
            a
        };
        let ventanas = [
            con_pid("yazi", 20),
            con_pid("imv", 23),
            con_pid("steam", 30),
            con_pid("steam", 31),
            con_pid("brave", 40),
        ];
        let por_otra = |i: usize| abierta_por_otra(&ventanas[i], &ventanas, padre);
        assert!(por_otra(1), "imv desde yazi");
        assert!(!por_otra(0), "yazi con un atajo");
        assert!(!por_otra(3), "otra ventana de Steam");
        assert!(!por_otra(4), "brave con un atajo");
        let sin_pid = abierta("0x9", "x", 1, 0);
        assert!(!abierta_por_otra(&sin_pid, &ventanas, padre));
    }

    #[test]
    fn un_lugar_libre_lo_ocupa_la_que_se_abre() {
        let mut v = vec![app("a")];
        ocupar_libre(&mut v, app("b"), 2);
        assert_eq!(v, [app("a"), app("b")], "al final");
        ocupar_libre(&mut v, app("a"), 3);
        assert_eq!(v.len(), 2, "ya estaba");
        ocupar_libre(&mut v, app("c"), 2);
        assert_eq!(v, [app("a"), app("b")], "sin lugar");
    }

    #[test]
    fn las_mas_usadas_saltean_lo_desinstalado() {
        let usos = [
            ("a.desktop", 1),
            ("b.desktop", 9),
            ("c.desktop", 5),
            ("d.desktop", 5),
        ];
        let v = mas_usadas(
            &usos,
            |id| (id != "b.desktop").then(|| id.to_uppercase()),
            2,
        );
        assert_eq!(
            v.iter().map(|c| c.clave.as_str()).collect::<Vec<_>>(),
            ["c.desktop", "d.desktop"]
        );
    }

    fn pieza_de(clave: &str, seccion: Seccion) -> Pieza {
        Pieza {
            clave: clave.into(),
            nombre: clave.into(),
            filas: Vec::new(),
            marcas: Vec::new(),
            foco: false,
            seccion,
            bandeja: None,
        }
    }

    fn claves(v: &[Pieza]) -> Vec<&str> {
        v.iter().map(|p| p.clave.as_str()).collect()
    }

    fn texto(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn el_orden_propio_manda_en_cada_tramo_y_lo_nuevo_va_al_final() {
        let mut v = vec![
            pieza_de("a", Seccion::Usada),
            pieza_de("b", Seccion::Usada),
            pieza_de("c", Seccion::Abierta),
            pieza_de("d", Seccion::Abierta),
            pieza_de("x", Seccion::Bandeja),
            pieza_de("y", Seccion::Bandeja),
        ];
        // «y» guardada antes que «c» no salta de tramo; «d» no está guardada.
        ordenar(&mut v, &texto(&["c", "y", "b", "x", "a"]));
        assert_eq!(claves(&v), ["c", "b", "a", "d", "y", "x"]);
        ordenar(&mut v, &[]);
        assert_eq!(
            claves(&v),
            ["c", "b", "a", "d", "y", "x"],
            "sin orden no se mueve nada"
        );
    }

    #[test]
    fn al_soltar_las_que_no_se_ven_conservan_su_lugar() {
        // «z» está cerrada: no se ve, pero estaba entre «a» y «b».
        let orden = texto(&["a", "z", "b", "c"]);
        let nuevo = reordenar(
            &orden,
            &texto(&["a", "b", "c", "n"]),
            &texto(&["c", "a", "b", "n"]),
        );
        assert_eq!(nuevo, texto(&["c", "z", "a", "b", "n"]));
        // Lo guardado, ordenado, da lo que se soltó.
        let mut v: Vec<Pieza> = ["a", "b", "c", "n"]
            .iter()
            .map(|c| pieza_de(c, Seccion::Abierta))
            .collect();
        ordenar(&mut v, &nuevo);
        assert_eq!(claves(&v), ["c", "a", "b", "n"]);
        // La primera vez no hay nada guardado.
        assert_eq!(
            reordenar(&[], &texto(&["a", "b"]), &texto(&["b", "a"])),
            texto(&["b", "a"])
        );
    }

    #[test]
    fn el_arrastre_no_cruza_la_raya() {
        let b = [false, false, false, true, true];
        assert_eq!(tramo(&b, 1), 0..=2);
        assert_eq!(tramo(&b, 4), 3..=4);
        let d = disponer(1920.0, &b, 0);
        // La primera app arrastrada hasta el fondo se queda en la última app.
        assert_eq!(destino(&d.celdas, &tramo(&b, 0), 0, 2000.0), 2);
        assert_eq!(destino(&d.celdas, &tramo(&b, 4), 4, -2000.0), 3);
        assert_eq!(destino(&d.celdas, &tramo(&b, 0), 0, 70.0), 1);
        assert_eq!(destino(&d.celdas, &tramo(&b, 0), 0, 20.0), 0);
    }

    #[test]
    fn las_otras_se_corren_un_lugar_hacia_el_hueco() {
        // La 1 va a la 3: la 2 y la 3 se corren a la izquierda.
        assert_eq!([0, 2, 3, 4].map(|j| corrida(j, 1, 3)), [0, 1, 2, 4]);
        // La 3 va a la 1: la 1 y la 2 se corren a la derecha.
        assert_eq!([0, 1, 2, 4].map(|j| corrida(j, 3, 1)), [0, 2, 3, 4]);
    }

    #[test]
    fn elegir_desktop_no_confunde_steam_con_un_juego_ni_al_navegador_con_una_pwa() {
        fn elegir<'a>(candidatos: &[CandidatoDesktop<'a>], nombres: &[&str]) -> Option<&'a str> {
            candidatos
                .iter()
                .filter_map(|c| Some((rango_desktop(c, nombres)?, c.id)))
                .min_by_key(|(r, _)| *r)
                .map(|(_, id)| id)
        }
        let c = |id, ejecutable, wm_class, sin_args| CandidatoDesktop {
            id,
            ejecutable,
            wm_class,
            sin_args,
        };

        // Juego en `~/.local/share/applications/` antes que `steam.desktop`.
        let steam = [
            c("Barotrauma.desktop", Some("steam"), None, false),
            c("Deep Rock Galactic.desktop", Some("steam"), None, false),
            c("steam.desktop", Some("steam"), None, true),
        ];
        assert_eq!(elegir(&steam, &["steam"]), Some("steam.desktop"));

        // `steam.desktop` con `Exec=env ...` sigue ganando sobre el acceso directo del juego.
        let steam_env = [
            c("Barotrauma.desktop", Some("steam"), None, false),
            c("steam.desktop", Some("env"), None, false),
        ];
        assert_eq!(elegir(&steam_env, &["steam"]), Some("steam.desktop"));

        // Reverse-DNS (`org.openrgb.OpenRGB.desktop`) gana sobre un acceso directo con flags.
        let openrgb = [
            c("openrgb-noche.desktop", Some("openrgb"), None, false),
            c("org.openrgb.OpenRGB.desktop", Some("openrgb"), None, true),
        ];
        assert_eq!(
            elegir(&openrgb, &["openrgb"]),
            Some("org.openrgb.OpenRGB.desktop")
        );

        // Navegador sin argumentos fijos gana sobre una PWA que aparece antes.
        let brave = [
            c("brave-abcdef-Default.desktop", Some("brave"), Some("crx_abcdef"), false),
            c("brave-browser.desktop", Some("brave"), Some("brave-browser"), true),
        ];
        assert_eq!(elegir(&brave, &["brave"]), Some("brave-browser.desktop"));

        // Si solo existe una entrada con flags, sigue matcheando.
        let unico = [c("mi-app.desktop", Some("foo"), None, false)];
        assert_eq!(elegir(&unico, &["foo"]), Some("mi-app.desktop"));

        // Sin nombres no matchea nada.
        assert_eq!(elegir(&steam, &[]), None);
    }
}
