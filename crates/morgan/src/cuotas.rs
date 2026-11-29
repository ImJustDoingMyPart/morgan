//! Solo fuentes documentadas: el payload de la status line de Claude Code y el de Antigravity
//! CLI (los guarda `dist/morgan-cuota`) y el `rate_limits` que Codex escribe en sus sesiones.
//!
//! - Un dato que falta no es un cero: `restante: None` se pinta «—».
//! - Cada lectura dice cuándo la observó el agente, no cuándo la leyó morgan.
//! - Una ventana que pasó su renovación queda pendiente: no se llena sola.
//! - Las ventanas no se suman.

use std::path::{Path, PathBuf};

use serde_json::Value;

pub const UMBRAL: f64 = 0.2;

const VIEJO: i64 = 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agente {
    Claude,
    Codex,
    Gemini,
}

pub const AGENTES: [Agente; 3] = [Agente::Claude, Agente::Codex, Agente::Gemini];

/// El color de la marca de un agente, para su logo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Marca {
    Color([f32; 4]),
    /// En diagonal, de arriba a la izquierda a abajo a la derecha.
    Degrade([[f32; 4]; 3]),
}

const fn rgb(r: u8, g: u8, b: u8) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

impl Agente {
    pub fn nombre(self) -> &'static str {
        match self {
            Agente::Claude => "Claude Code", // no-tr
            Agente::Codex => "Codex", // no-tr
            Agente::Gemini => "Gemini", // no-tr
        }
    }

    /// Gemini no tiene logo en la Nerd Font: va su estrella de cuatro puntas.
    /// Los colores de cada marca, como los que trae la imagen de una app: son del agente, no del
    /// tema (Roberto, 2026-11-29). Codex no tiene: el logo de OpenAI es monocromo y va con el
    /// color del texto.
    pub fn marca(self) -> Option<Marca> {
        match self {
            Agente::Claude => Some(Marca::Color(rgb(0xD9, 0x77, 0x57))),
            Agente::Codex => None,
            Agente::Gemini => Some(Marca::Degrade([
                rgb(0x47, 0x96, 0xE3),
                rgb(0x91, 0x77, 0xC7),
                rgb(0xCA, 0x66, 0x73),
            ])),
        }
    }

    pub fn glifo(self) -> &'static str {
        match self {
            Agente::Claude => "\u{ec82}",
            Agente::Codex => "\u{ec81}",
            Agente::Gemini => "\u{f0ae2}",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ventana {
    pub grupo: Option<String>,
    pub minutos: Option<u32>,
    pub clave: String,
    pub restante: Option<f64>,
    pub renueva: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lectura {
    pub observada: Option<i64>,
    pub ventanas: Vec<Ventana>,
}


fn porcentaje_usado(v: &Value) -> Option<f64> {
    let p = v.as_f64()?;
    (p.is_finite() && (0.0..=100.0).contains(&p)).then(|| 1.0 - p / 100.0)
}

fn fraccion(v: &Value) -> Option<f64> {
    let f = v.as_f64()?;
    (f.is_finite() && (0.0..=1.0).contains(&f)).then_some(f)
}

pub fn claude(cuota: &Value) -> Vec<Ventana> {
    let mut v = Vec::new();
    for (clave, minutos) in [("five_hour", 300), ("seven_day", 10080)] {
        let Some(w) = cuota.get(clave).filter(|w| w.is_object()) else {
            continue;
        };
        v.push(Ventana {
            grupo: None,
            minutos: Some(minutos),
            clave: clave.to_owned(),
            restante: w.get("used_percentage").and_then(porcentaje_usado),
            renueva: w.get("resets_at").and_then(Value::as_i64),
        });
    }
    v
}

/// Claves `<grupo>-<ventana>` (`gemini-5h`, `3p-weekly`…); `reset_in_seconds` cuenta desde
/// `observada`.
pub fn gemini(cuota: &Value, observada: i64) -> Vec<Ventana> {
    let Some(mapa) = cuota.as_object() else {
        return Vec::new();
    };
    let mut v: Vec<Ventana> = mapa
        .iter()
        .map(|(clave, w)| {
            let (grupo, ventana) = clave.rsplit_once('-').unwrap_or(("", clave));
            let grupo = match grupo {
                "gemini" => None,
                "3p" => Some(tr!("otros modelos").to_owned()),
                otro => Some(otro.to_owned()),
            };
            let minutos = match ventana {
                "5h" => Some(300),
                "weekly" => Some(10080),
                _ => None,
            };
            let restante = w.get("remaining_fraction").and_then(fraccion);
            // Intacta, Antigravity manda `reset_in_seconds: 0`: no hay renovación en curso.
            let renueva = w
                .get("reset_in_seconds")
                .and_then(Value::as_i64)
                .filter(|&s| s > 0 || restante.is_none_or(|r| r < 1.0))
                .map(|s| observada + s);
            Ventana {
                grupo,
                minutos,
                clave: clave.clone(),
                restante,
                renueva,
            }
        })
        .collect();
    ordenar(&mut v);
    v
}

/// `secondary` es `null` en el plan gratis, que tiene una sola ventana de 30 días.
pub fn codex(cuota: &Value) -> Vec<Ventana> {
    let mut v: Vec<Ventana> = ["primary", "secondary"]
        .into_iter()
        .filter_map(|clave| {
            let w = cuota.get(clave).filter(|w| w.is_object())?;
            Some(Ventana {
                grupo: None,
                minutos: w
                    .get("window_minutes")
                    .and_then(Value::as_u64)
                    .and_then(|m| u32::try_from(m).ok()),
                clave: clave.to_owned(),
                restante: w.get("used_percent").and_then(porcentaje_usado),
                renueva: w.get("resets_at").and_then(Value::as_i64),
            })
        })
        .collect();
    ordenar(&mut v);
    v
}

fn ordenar(v: &mut [Ventana]) {
    v.sort_by(|a, b| {
        (
            a.grupo.is_some(),
            &a.grupo,
            a.minutos.unwrap_or(u32::MAX),
            &a.clave,
        )
            .cmp(&(
                b.grupo.is_some(),
                &b.grupo,
                b.minutos.unwrap_or(u32::MAX),
                &b.clave,
            ))
    });
}

fn guardada(ruta: &Path) -> Option<(i64, Value)> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(ruta).ok()?).ok()?;
    Some((v.get("observada")?.as_i64()?, v.get("cuota")?.clone()))
}

fn carpeta_guardadas() -> PathBuf {
    glib::user_cache_dir().join("morgan/cuotas")
}

/// Lee solo la cola de cada archivo: el evento se reescribe en cada turno.
fn ultima_de_codex() -> Option<(i64, Value)> {
    let mut archivos = recientes_codex(&glib::home_dir().join(".codex/sessions"));
    archivos.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    let (mas_reciente_t, mas_reciente_ruta) = archivos.first()?;

    type CacheCodex = Option<(PathBuf, std::time::SystemTime, Option<(i64, Value)>)>;
    thread_local! {
        static CACHE: std::cell::RefCell<CacheCodex> =
            const { std::cell::RefCell::new(None) };
    }
    if let Some((ruta, t, res)) = CACHE.with(|c| c.borrow().clone())
        && &ruta == mas_reciente_ruta
        && &t == mas_reciente_t
    {
        return res;
    }

    let resultado = archivos
        .iter()
        .take(5)
        .find_map(|(_, ruta)| ultima_linea_con_cuota(&cola(ruta)?));
    CACHE.with(|c| {
        *c.borrow_mut() = Some((mas_reciente_ruta.clone(), *mas_reciente_t, resultado.clone()));
    });
    resultado
}

/// Las carpetas de adentro, de la más nueva a la más vieja (se llaman `2026`, `11`, `29`).
fn carpetas_desc(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|e| e.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| b.cmp(a));
    v
}

/// Las sesiones de los dos últimos días con sesiones (`año/mes/día`): una sesión que sigue
/// después de medianoche queda en la carpeta del día en que empezó. Leerlas todas, cada minuto,
/// recorría el historial entero.
fn recientes_codex(raiz: &Path) -> Vec<(std::time::SystemTime, PathBuf)> {
    let mut dias = Vec::new();
    'buscar: for anio in carpetas_desc(raiz) {
        for mes in carpetas_desc(&anio) {
            for dia in carpetas_desc(&mes) {
                dias.push(dia);
                if dias.len() == 2 {
                    break 'buscar;
                }
            }
        }
    }
    let mut salida = Vec::new();
    for dia in dias {
        let Ok(entradas) = std::fs::read_dir(&dia) else {
            continue;
        };
        for e in entradas.flatten() {
            let ruta = e.path();
            if ruta.extension().is_some_and(|x| x == "jsonl")
                && let Ok(t) = e.metadata().and_then(|m| m.modified())
            {
                salida.push((t, ruta));
            }
        }
    }
    salida
}

fn cola(ruta: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    const TOPE: u64 = 512 * 1024;
    let mut f = std::fs::File::open(ruta).ok()?;
    let largo = f.metadata().ok()?.len();
    let desde = largo.saturating_sub(TOPE);
    f.seek(SeekFrom::Start(desde)).ok()?;
    let a_leer = usize::try_from(largo - desde).unwrap_or(0);
    let mut bytes = Vec::with_capacity(a_leer);
    f.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn ultima_linea_con_cuota(texto: &str) -> Option<(i64, Value)> {
    texto.lines().rev().find_map(|l| {
        if !l.contains("\"rate_limits\"") {
            return None;
        }
        let v: Value = serde_json::from_str(l).ok()?;
        let cuota = v.get("payload")?.get("rate_limits")?;
        if !cuota.is_object() {
            return None;
        }
        let cuando = glib::DateTime::from_iso8601(v.get("timestamp")?.as_str()?, None)
            .ok()?
            .to_unix();
        Some((cuando, cuota.clone()))
    })
}

pub fn leer(agente: Agente) -> Lectura {
    let datos = match agente {
        Agente::Claude => guardada(&carpeta_guardadas().join("claude.json")),
        Agente::Gemini => guardada(&carpeta_guardadas().join("gemini.json")),
        Agente::Codex => ultima_de_codex(),
    };
    let Some((observada, cuota)) = datos else {
        return Lectura::default();
    };
    let ventanas = match agente {
        Agente::Claude => claude(&cuota),
        Agente::Gemini => gemini(&cuota, observada),
        Agente::Codex => codex(&cuota),
    };
    Lectura {
        observada: Some(observada),
        ventanas,
    }
}

pub fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}


impl Ventana {
    pub fn pendiente(&self, ahora: i64) -> bool {
        self.renueva.is_some_and(|r| r <= ahora)
    }

    pub fn vigente(&self, ahora: i64) -> Option<f64> {
        self.restante.filter(|_| !self.pendiente(ahora))
    }

    pub fn en_alerta(&self, ahora: i64) -> bool {
        self.vigente(ahora).is_some_and(|r| r < UMBRAL)
    }
}

/// Siempre la más corta del grupo principal: una más larga bajo el umbral no la reemplaza,
/// se ve en rojo al desplegar.
pub fn principal(l: &Lectura) -> Option<usize> {
    l.ventanas.iter().position(|v| v.grupo.is_none())
}

/// El largo de una ventana: «5 h», «semana», «30 d».
pub fn largo(v: &Ventana) -> String {
    match v.minutos {
        Some(10080) => tr!("semana").to_owned(),
        Some(m) if m % 1440 == 0 => format!("{} d", m / 1440),
        Some(m) if m % 60 == 0 => format!("{} h", m / 60),
        Some(m) => format!("{m} min"), // no-tr
        None => v.clave.clone(),
    }
}

/// Lo que falta, compacto para la barra y el dock: «45m», «2h03», «3d21», «11d».
pub fn lapso(segundos: i64) -> String {
    let m = (segundos.max(0) + 59) / 60;
    match m {
        m if m < 60 => format!("{}m", m.max(1)), // no-tr
        m if m < 24 * 60 => format!("{}h{:02}", m / 60, m % 60), // no-tr
        m if m < 10 * 24 * 60 => format!("{}d{:02}", m / 1440, m % 1440 / 60), // no-tr
        m => format!("{}d", m / 1440), // no-tr
    }
}

fn antiguedad(segundos: i64) -> String {
    match segundos.max(0) / 60 {
        m if m < 60 => format!("{m} min"), // no-tr
        m if m < 24 * 60 => format!("{} h", m / 60),
        m => format!("{} d", m / 1440),
    }
}

/// Una fila del globo: la ventana, lo que queda y cuándo se renueva.
#[derive(Clone, Debug, PartialEq)]
pub struct Fila {
    pub nombre: String,
    pub porcentaje: String,
    pub renueva: String,
    pub alerta: bool,
    /// Pasó su renovación o falta el dato: «—».
    pub apagada: bool,
}

/// Las filas de un grupo de modelos; el principal no tiene nombre.
#[derive(Clone, Debug, PartialEq)]
pub struct Grupo {
    pub nombre: Option<String>,
    pub filas: Vec<Fila>,
}

/// Un agente en la barra o el dock: su ventana principal a la vista y el resto en el globo.
#[derive(Clone, Debug, PartialEq)]
pub struct Vista {
    pub agente: Agente,
    /// Lo que falta para que se renueve la principal; vacío si está llena o ya se renovó.
    pub tiempo: String,
    /// Lo que queda de la principal, para la raya; `None` si ya se renovó o falta el dato.
    pub fraccion: Option<f64>,
    pub alerta: bool,
    /// El dato tiene más de una hora: cada fuente se actualiza solo mientras se usa su agente.
    pub viejo: bool,
    /// «hace 3 d», si es viejo.
    pub hace: Option<String>,
    pub grupos: Vec<Grupo>,
}

pub fn fila(v: &Ventana, ahora: i64) -> Fila {
    let vigente = v.vigente(ahora);
    let renueva = match (v.pendiente(ahora), v.renueva, vigente) {
        (true, _, _) => tr!("renovada").to_owned(),
        // Llena no hay nada que renovar (Antigravity tampoco lo dice).
        (_, _, Some(r)) if r >= 1.0 => String::new(),
        // `md-autorenew`: la fuente no tiene «↻».
        (_, Some(r), _) => format!("󰑓 {}", lapso(r - ahora)),
        _ => String::new(),
    };
    Fila {
        nombre: largo(v),
        porcentaje: vigente.map_or("—".to_owned(), |r| format!("{:.0}%", r * 100.0)),
        renueva,
        alerta: v.en_alerta(ahora),
        apagada: vigente.is_none(),
    }
}

/// Lo que se muestra de una lectura; nada si no tiene ventana principal.
pub fn vista(agente: Agente, l: &Lectura, ahora: i64) -> Option<Vista> {
    let principal = &l.ventanas[principal(l)?];
    let vigente = principal.vigente(ahora);
    let tiempo = match (vigente, principal.renueva) {
        (Some(r), Some(cuando)) if r < 1.0 => lapso(cuando - ahora),
        _ => String::new(),
    };
    let viejo = l.observada.is_some_and(|o| ahora - o >= VIEJO);
    let mut grupos: Vec<Grupo> = Vec::new();
    for v in &l.ventanas {
        let f = fila(v, ahora);
        match grupos.last_mut() {
            Some(g) if g.nombre == v.grupo => g.filas.push(f),
            _ => grupos.push(Grupo {
                nombre: v.grupo.clone(),
                filas: vec![f],
            }),
        }
    }
    Some(Vista {
        agente,
        tiempo,
        fraccion: vigente,
        alerta: principal.en_alerta(ahora),
        viejo,
        hace: l
            .observada
            .filter(|_| viejo)
            .map(|o| trf!("hace {}", antiguedad(ahora - o))),
        grupos,
    })
}

/// Las de los agentes con datos, en el orden fijo de `AGENTES`.
pub fn vistas(lecturas: &[(Agente, Lectura)], ahora: i64) -> Vec<Vista> {
    lecturas
        .iter()
        .filter_map(|(a, l)| vista(*a, l, ahora))
        .collect()
}

pub fn leer_todas() -> Vec<Vista> {
    let lecturas: Vec<_> = AGENTES.into_iter().map(|a| (a, leer(a))).collect();
    vistas(&lecturas, ahora())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AHORA: i64 = 1_791_310_000;

    #[test]
    fn claude_lee_las_dos_ventanas_como_lo_que_queda() {
        let v = claude(&json!({
            "five_hour": {"used_percentage": 38, "resets_at": AHORA + 600},
            "seven_day": {"used_percentage": 9.4, "resets_at": AHORA + 86400},
        }));
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].minutos, Some(300));
        assert!((v[0].restante.unwrap() - 0.62).abs() < 1e-9);
        assert_eq!(v[1].renueva, Some(AHORA + 86400));
    }

    #[test]
    fn un_porcentaje_que_falta_o_no_cierra_no_es_un_cero() {
        let v = claude(&json!({
            "five_hour": {"resets_at": AHORA},
            "seven_day": {"used_percentage": 140},
        }));
        assert_eq!(v[0].restante, None);
        assert_eq!(v[1].restante, None);
    }

    #[test]
    fn gemini_separa_los_grupos_y_ordena() {
        // Un payload real.
        let v = gemini(
            &json!({
                "3p-5h": {"remaining_fraction": 1, "reset_in_seconds": 17996},
                "3p-weekly": {"remaining_fraction": 1, "reset_in_seconds": 604796},
                "gemini-5h": {"remaining_fraction": 0.9781684, "reset_in_seconds": 11618},
                "gemini-weekly": {"remaining_fraction": 0.7975732, "reset_in_seconds": 66638},
            }),
            AHORA,
        );
        let claves: Vec<_> = v.iter().map(|w| w.clave.as_str()).collect();
        assert_eq!(claves, ["gemini-5h", "gemini-weekly", "3p-5h", "3p-weekly"]);
        assert_eq!(v[0].renueva, Some(AHORA + 11618));
        assert_eq!(v[3].grupo.as_deref(), Some("otros modelos"));
        assert_eq!(largo(&v[3]), "semana");
    }

    #[test]
    fn gemini_intacta_no_queda_renovada() {
        // Real (2026-11-29): una ventana sin usar viene al 100 % con `reset_in_seconds: 0`.
        let v = gemini(
            &json!({"3p-5h": {"remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z", "reset_in_seconds": 0}}),
            AHORA,
        );
        assert_eq!(v[0].renueva, None);
        let f = fila(&v[0], AHORA + 60);
        assert_eq!((f.porcentaje.as_str(), f.renueva.as_str()), ("100%", ""));
        // Gastada y en cero, sí pasó su renovación.
        let v = gemini(
            &json!({"3p-5h": {"remaining_fraction": 0.4, "reset_in_seconds": 0}}),
            AHORA,
        );
        assert_eq!(v[0].renueva, Some(AHORA));
    }

    #[test]
    fn gemini_nombra_tal_cual_una_ventana_que_no_conoce() {
        let v = gemini(&json!({"gemini-daily": {"remaining_fraction": 0.5}}), AHORA);
        assert_eq!(v[0].minutos, None);
        assert_eq!(largo(&v[0]), "gemini-daily");
    }

    #[test]
    fn codex_gratis_tiene_una_sola_ventana_de_30_dias() {
        // Un `rate_limits` real, del plan gratis.
        let l = r#"{"timestamp":"2026-10-06T18:12:12.373Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":41.0,"window_minutes":43200,"resets_at":1792268475},"secondary":null}}}"#;
        let otra = r#"{"timestamp":"2026-10-06T18:12:13Z","type":"event_msg","payload":{"type":"token_count","rate_limits":null}}"#;
        let (cuando, cuota) = ultima_linea_con_cuota(&format!("{l}\n{otra}\n")).unwrap();
        assert_eq!(cuando, 1_791_310_332);
        let v = codex(&cuota);
        assert_eq!(v.len(), 1);
        assert_eq!(largo(&v[0]), "30 d");
        assert!((v[0].restante.unwrap() - 0.59).abs() < 1e-9);
    }

    #[test]
    fn codex_solo_mira_los_dos_ultimos_dias() {
        let raiz = std::env::temp_dir().join(format!("morgan-codex-{}", std::process::id()));
        for (d, f) in [
            ("2026/10/31", "a.jsonl"),
            ("2026/11/02", "b.jsonl"),
            ("2026/11/30", "c.jsonl"),
            ("2025/12/31", "d.jsonl"),
        ] {
            std::fs::create_dir_all(raiz.join(d)).unwrap();
            std::fs::write(raiz.join(d).join(f), "").unwrap();
        }
        let mut nombres: Vec<String> = recientes_codex(&raiz)
            .into_iter()
            .map(|(_, r)| r.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        nombres.sort();
        std::fs::remove_dir_all(&raiz).unwrap();
        assert_eq!(nombres, ["b.jsonl", "c.jsonl"]);
    }

    fn ventana(minutos: u32, restante: f64, renueva: i64) -> Ventana {
        Ventana {
            grupo: None,
            minutos: Some(minutos),
            clave: String::new(),
            restante: Some(restante),
            renueva: Some(renueva),
        }
    }

    fn lectura(observada: i64, ventanas: Vec<Ventana>) -> Lectura {
        Lectura {
            observada: Some(observada),
            ventanas,
        }
    }

    #[test]
    fn la_principal_es_la_de_5_h_aunque_la_semanal_este_bajo_el_umbral() {
        let l = lectura(
            AHORA,
            vec![ventana(300, 0.9, AHORA + 60), ventana(10080, 0.1, AHORA + 60)],
        );
        let v = vista(Agente::Claude, &l, AHORA).unwrap();
        assert!(!v.alerta);
        // En el globo, la semanal se ve en alerta.
        assert!(v.grupos[0].filas[1].alerta);
    }

    #[test]
    fn sin_ventana_principal_no_se_muestra() {
        let mut otro = ventana(300, 0.5, AHORA + 60);
        otro.grupo = Some("otros modelos".into());
        assert_eq!(vista(Agente::Gemini, &lectura(AHORA, vec![otro]), AHORA), None);
        assert_eq!(vista(Agente::Codex, &Lectura::default(), AHORA), None);
    }

    #[test]
    fn la_vista_lleva_el_tiempo_compacto_y_los_grupos() {
        let mut otra = ventana(300, 1.0, AHORA + 60);
        otra.grupo = Some("otros modelos".into());
        let l = lectura(
            AHORA - 120,
            vec![
                ventana(300, 0.96, AHORA + 2 * 3600 + 3 * 60),
                ventana(10080, 0.13, AHORA + 3 * 86400 + 21 * 3600),
                otra,
            ],
        );
        let v = vista(Agente::Gemini, &l, AHORA).unwrap();
        assert_eq!(v.tiempo, "2h03");
        assert_eq!(v.fraccion, Some(0.96));
        assert!(!v.viejo && v.hace.is_none());
        assert_eq!(v.grupos.len(), 2);
        assert_eq!(v.grupos[1].nombre.as_deref(), Some("otros modelos"));
        let semana = &v.grupos[0].filas[1];
        assert_eq!(
            (semana.nombre.as_str(), semana.porcentaje.as_str(), semana.renueva.as_str()),
            ("semana", "13%", "󰑓 3d21")
        );
        assert_eq!(v.grupos[1].filas[0].renueva, "", "llena");
    }

    #[test]
    fn un_dato_viejo_dice_de_cuando_es() {
        let l = lectura(AHORA - 2 * 86400, vec![ventana(300, 0.62, AHORA + 600)]);
        let v = vista(Agente::Codex, &l, AHORA).unwrap();
        assert!(v.viejo);
        assert_eq!(v.hace.as_deref(), Some("hace 2 d"));
    }

    #[test]
    fn llena_o_renovada_no_tiene_tiempo() {
        let llena = vista(Agente::Claude, &lectura(AHORA, vec![ventana(300, 1.0, AHORA + 60)]), AHORA).unwrap();
        assert_eq!((llena.tiempo.as_str(), llena.fraccion), ("", Some(1.0)));
        let renovada =
            vista(Agente::Claude, &lectura(AHORA, vec![ventana(300, 0.05, AHORA - 1)]), AHORA).unwrap();
        assert_eq!((renovada.tiempo.as_str(), renovada.fraccion), ("", None));
        assert!(!renovada.alerta, "pasada la renovación ya no alerta");
        let f = &renovada.grupos[0].filas[0];
        assert_eq!((f.porcentaje.as_str(), f.renueva.as_str()), ("—", "renovada"));
        assert!(f.apagada);
    }

    #[test]
    fn lapsos() {
        assert_eq!(lapso(30), "1m");
        assert_eq!(lapso(12 * 60), "12m");
        assert_eq!(lapso(2 * 3600 + 3 * 60), "2h03");
        assert_eq!(lapso(6 * 86400 + 2 * 3600), "6d02");
        assert_eq!(lapso(11 * 86400 + 5 * 3600), "11d");
    }
}
