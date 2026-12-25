//! De dónde vino un aviso, para ir ahí al clickearlo cuando la app no lo hace sola.

use crate::compositor::Cliente;

/// El proceso y sus ancestros, del más cercano al más lejano. Se lee al llegar el aviso:
/// el que lo mandó (`notify-send`) puede haber terminado al clickear.
pub fn cadena(pid: u32) -> Vec<u32> {
    cadena_con(pid, |p| {
        let stat = std::fs::read_to_string(format!("/proc/{p}/stat")).ok()?;
        padre(&stat)
    })
}

fn cadena_con(pid: u32, padre_de: impl Fn(u32) -> Option<u32>) -> Vec<u32> {
    let mut v = Vec::new();
    let mut p = Some(pid);
    while let Some(x) = p.filter(|x| *x > 1 && !v.contains(x)) {
        v.push(x);
        p = padre_de(x);
    }
    v
}

/// El cuarto campo de `stat`. El segundo es el nombre, que puede traer espacios y paréntesis.
fn padre(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// A cuál ir: ninguna si no hay, o si el foco ya está en una tan buena como la mejor (otra
/// ventana de la app no cuenta cuando se sabe cuál mandó el aviso).
pub fn destino<'a>(posibles: &[(usize, &'a str)], activa: Option<&str>) -> Option<&'a str> {
    let (mejor, id) = *posibles.first()?;
    let ya = posibles
        .iter()
        .any(|(r, v)| *r == mejor && Some(*v) == activa);
    (!ya).then_some(id)
}

/// Las ventanas que pueden ser el origen, con su rango, la mejor primero: las del proceso que mandó, las de
/// su app, las del ancestro más cercano que tenga (la terminal de un script). Entre iguales,
/// la que tuvo el foco último.
pub fn ventanas<'a>(
    cadena: &[u32],
    clases: &[String],
    abiertas: &'a [Cliente],
) -> Vec<(usize, &'a str)> {
    let rango = |v: &Cliente| -> Option<usize> {
        let en_cadena = v.pid.and_then(|p| cadena.iter().position(|c| *c == p));
        if en_cadena == Some(0) {
            Some(0)
        } else if clases.iter().any(|c| c.eq_ignore_ascii_case(&v.clase)) {
            Some(1)
        } else {
            en_cadena.map(|i| i + 1)
        }
    };
    let mut v: Vec<(usize, i32, &str)> = abiertas
        .iter()
        .filter_map(|c| Some((rango(c)?, c.historia, c.id.as_str())))
        .collect();
    v.sort_unstable();
    v.into_iter().map(|(r, _, id)| (r, id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(id: &str, clase: &str, pid: u32, historia: i32) -> Cliente {
        Cliente {
            id: id.into(),
            clase: clase.into(),
            titulo: String::new(),
            ws: 1,
            rect: Default::default(),
            salida: String::new(),
            historia,
            juego: false,
            pid: Some(pid),
            inhibe: false,
        }
    }

    #[test]
    fn la_cadena_sube_hasta_antes_de_init() {
        let padres = |p| match p {
            30 => Some(20),
            20 => Some(10),
            10 => Some(1),
            _ => None,
        };
        assert_eq!(cadena_con(30, padres), [30, 20, 10]);
        assert_eq!(padre("7 (a ) b) S 42 7 7"), Some(42));
    }

    #[test]
    fn otra_ventana_de_la_app_no_es_haber_llegado() {
        let posibles = [(0, "la-que-aviso"), (1, "otra"), (1, "mas")];
        assert_eq!(destino(&posibles, Some("otra")), Some("la-que-aviso"));
        assert_eq!(destino(&posibles, Some("la-que-aviso")), None);
        assert_eq!(destino(&posibles[1..], Some("mas")), None);
        assert_eq!(destino(&[], Some("x")), None);
    }

    #[test]
    fn primero_el_proceso_despues_la_app_despues_la_terminal() {
        let abiertas = [
            v("terminal", "kitty", 10, 0),
            v("app-vieja", "Signal", 50, 3),
            v("app", "signal", 51, 1),
            v("propia", "otra", 30, 2),
        ];
        let clases = ["signal".to_string()];
        assert_eq!(
            ventanas(&[30, 20, 10], &clases, &abiertas),
            [(0, "propia"), (1, "app"), (1, "app-vieja"), (3, "terminal")]
        );
        assert_eq!(ventanas(&[99, 10], &[], &abiertas), [(2, "terminal")]);
        assert!(ventanas(&[], &[], &abiertas).is_empty());
    }
}
