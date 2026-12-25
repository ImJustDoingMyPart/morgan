//! El aviso de una `config.toml` que no se puede leer (idea de mist): morgan arranca igual con
//! lo de fábrica, y este aviso fijo dice archivo, línea, columna y qué está mal. «Reintentar»
//! la vuelve a leer: si ya está bien, reinicia morgan (`morgan.service`) para usarla; si no,
//! el aviso se reemplaza con el error nuevo. Mientras tanto el menú no guarda (`Menu`), porque
//! escribiría lo de fábrica encima de lo que el usuario está arreglando.

use std::path::Path;

use super::modelo::{Accion, Imagen, Notificacion, Urgencia};

pub const CATEGORIA: &str = "x-morgan.config";
const REINTENTAR: &str = "reintentar";

pub fn es(n: &Notificacion) -> bool {
    n.categoria.as_deref() == Some(CATEGORIA)
}

/// `línea 3, columna 5: mensaje`, desde el lugar que señala el error de toml en `texto`.
pub fn ubicar(texto: &str, e: &toml::de::Error) -> String {
    let mensaje = e.message().trim();
    let Some(inicio) = e.span().map(|s| s.start) else {
        return mensaje.to_owned();
    };
    let antes = &texto[..inicio.min(texto.len())];
    let linea = antes.matches('\n').count() + 1;
    let columna = antes.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    trf!("línea {}, columna {}: {}", linea, columna, mensaje)
}

/// Lo que dice el aviso del error de `config::load`.
pub fn detalle(ruta: &Path, e: &crate::config::Error) -> String {
    match e {
        crate::config::Error::Parse(_, t) => {
            let texto = std::fs::read_to_string(ruta).unwrap_or_default();
            format!("{}, {}", corta(ruta), ubicar(&texto, t))
        }
        otro => otro.to_string(),
    }
}

/// Con `~` en vez del home: entra en el aviso.
fn corta(ruta: &Path) -> String {
    match ruta.strip_prefix(glib::home_dir()) {
        Ok(r) => format!("~/{}", r.display()),
        Err(_) => ruta.display().to_string(),
    }
}

pub fn notificacion(detalle: &str, llegada: i64) -> Notificacion {
    Notificacion {
        id: 0,
        app: "morgan".into(),
        entrada: None,
        nombre_app: None,
        icono_app: None,
        resumen: tr!("La config tiene un error").into(),
        cuerpo: glib::markup_escape_text(&trf!(
            "{}\nmorgan arrancó con lo de fábrica y el menú no guarda hasta que se arregle.",
            detalle
        ))
        .to_string(),
        acciones: vec![Accion {
            clave: REINTENTAR.into(),
            etiqueta: tr!("Reintentar").into(),
        }],
        urgencia: Urgencia::Critica,
        categoria: Some(CATEGORIA.into()),
        imagen: Some(Imagen::Nombre("dialog-warning-symbolic".into())),
        residente: true,
        transitoria: false,
        progreso: None,
        vence_ms: 0,
        llegada,
        vista: None,
        pid: None,
        origen: Vec::new(),
        sonido: Default::default(),
    }
}

/// Si este morgan es el de `morgan.service`: solo ese se reinicia (uno de prueba en un anidado
/// reiniciaría al de la sesión real).
fn es_el_servicio() -> bool {
    std::fs::read_to_string("/proc/self/cgroup").is_ok_and(|c| c.contains("/morgan.service"))
}

/// Lo que hace «Reintentar»: `Ok` si ya está bien (y se reinicia), o el error nuevo.
pub fn reintentar(ruta: &Path) -> Result<(), String> {
    match crate::config::load(ruta) {
        Ok(_) if es_el_servicio() => {
            crate::comando::lanzar(&["systemctl", "--user", "restart", "morgan"]);
            Ok(())
        }
        Ok(_) => Err(tr!("ya está bien: reiniciá morgan para usarla").into()),
        Err(e) => Err(detalle(ruta, &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linea_y_columna() {
        let texto = "[idle]\nlock = 20\n[bar\ntv = 1\n";
        let e = toml::from_str::<toml::Table>(texto).unwrap_err();
        let u = ubicar(texto, &e);
        assert!(u.starts_with("línea 3, columna "), "{u}");
        let texto = "[idle]\nlock = \"veinte\"\n";
        let e = crate::config::parse(texto).unwrap_err();
        let u = ubicar(texto, &e);
        assert!(u.starts_with("línea 2, columna 8: "), "{u}");
    }

    #[test]
    fn es_el_aviso_y_es_fijo() {
        let n = notificacion("x", 0);
        assert!(es(&n) && n.residente && n.urgencia == Urgencia::Critica);
        assert_eq!(n.acciones[0].clave, REINTENTAR);
    }
}
