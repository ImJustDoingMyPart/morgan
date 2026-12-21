//! El greeter con tarjetas (`tarjetas.rs`): la cuenta de arriba con la clave, las demás como
//! filas debajo y la sesión elegida desde el principio. Tocar una fila intercambia las
//! cuentas con una animación corta. El bloqueo no tiene elección.
//!
//! Es solo el modelo, como función del tiempo; lo dibuja `tarjetas.rs`.

use crate::escena::{MS, acotar, bezier, seg};

/// El intercambio de cuentas: la cabecera baja y se desvanece, y la nueva sube mientras
/// aparece (curvas de los fundidos de la hoja de `morgan-lock`).
pub const CANJE_SALE_MS: i64 = 130;
pub const CANJE_ENTRA_MS: i64 = 220;
/// Lo que baja la cabecera al salir y lo que sube al entrar.
const CANJE_DY: f32 = 12.0;

/// Los extremos, exactos: la curva da 1e-7 de más o de menos.
fn extremos(f: f32, k: f32) -> f32 {
    if f <= 0.0 {
        0.0
    } else if f >= 1.0 {
        1.0
    } else {
        k
    }
}

/// Un intercambio en curso: la cuenta `de` estaba arriba, la `a` estaba en la fila `fila`.
#[derive(Clone, Copy, Debug)]
struct Canje {
    de: usize,
    a: usize,
    fila: usize,
    t0: i64,
}

#[derive(Debug)]
pub struct Eleccion {
    pub usuarios: Vec<String>,
    pub sesiones: Vec<String>,
    pub u: usize,
    pub s: usize,
    /// Las cuentas de abajo, por índice de `usuarios`, en el orden en que se ven.
    pub otras: Vec<usize>,
    canje: Option<Canje>,
}

impl Eleccion {
    pub fn new(usuarios: Vec<String>, sesiones: Vec<String>, u: usize, s: usize) -> Self {
        let u = u.min(usuarios.len().saturating_sub(1));
        let s = s.min(sesiones.len().saturating_sub(1));
        let n_usuarios = usuarios.len();
        Eleccion {
            usuarios,
            sesiones,
            u,
            s,
            otras: (0..n_usuarios).filter(|&i| i != u).collect(),
            canje: None,
        }
    }

    /// La sesión siguiente, y la primera después de la última; `None` si no hay otra.
    pub fn siguiente_sesion(&mut self) -> Option<usize> {
        if self.sesiones.len() < 2 {
            return None;
        }
        self.s = (self.s + 1) % self.sesiones.len();
        Some(self.s)
    }

    /// Cambia de lugar la cuenta de arriba con la de la fila `fila`: la de arriba ocupa su
    /// lugar. Falso si no hay tal fila.
    pub fn intercambiar(&mut self, fila: usize, t: i64) -> bool {
        let Some(&a) = self.otras.get(fila) else {
            return false;
        };
        let de = self.u;
        self.otras[fila] = de;
        self.u = a;
        self.canje = Some(Canje { de, a, fila, t0: t });
        true
    }

/// La cabecera de la cuenta: (cuenta que se ve, corrimiento hacia abajo, opacidad).
    pub fn cabecera(&self, t: i64) -> (usize, f32, f32) {
        let Some(c) = self.canje else {
            return (self.u, 0.0, 1.0);
        };
        let dt = t - c.t0;
        if dt < CANJE_SALE_MS * MS {
            let f = acotar(seg(dt) / seg(CANJE_SALE_MS * MS), 0.0, 1.0);
            let k = extremos(f, bezier(0.33, 1.0, 0.68, 1.0, f));
            (c.de, CANJE_DY * k, 1.0 - k)
        } else {
            let f = acotar(seg(dt - CANJE_SALE_MS * MS) / seg(CANJE_ENTRA_MS * MS), 0.0, 1.0);
            let k = extremos(f, bezier(0.5, 1.0, 0.89, 1.0, f));
            (c.a, CANJE_DY * (1.0 - k), k)
        }
    }

    /// La fila `i` de las otras: (cuenta que se ve, opacidad). La tocada se vacía mientras la
    /// cabecera sale y se llena con la que estaba arriba mientras la otra entra.
    pub fn fila(&self, i: usize, t: i64) -> (usize, f32) {
        match self.canje {
            Some(c) if c.fila == i => {
                let (cuenta, _, alfa) = self.cabecera(t);
                (if cuenta == c.de { c.a } else { c.de }, alfa)
            }
            _ => (self.otras[i], 1.0),
        }
    }

    pub fn animando(&self, t: i64) -> bool {
        self.canje
            .is_some_and(|c| t - c.t0 < (CANJE_SALE_MS + CANJE_ENTRA_MS + 50) * MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_intercambio_baja_y_sube_con_la_otra_cuenta() {
        let mut x = Eleccion::new(vec!["a".into(), "b".into(), "c".into()], vec!["s".into()], 0, 0);
        assert_eq!(x.otras, [1, 2]);
        assert!(!x.intercambiar(2, 0), "no hay tal fila");
        assert!(x.intercambiar(1, 1000 * MS));
        // La de arriba ocupa el lugar de la tocada; las demás no se mueven.
        assert_eq!((x.u, x.otras.clone()), (2, vec![1, 0]));
        let t0 = 1000 * MS;
        assert_eq!(x.cabecera(t0), (0, 0.0, 1.0));
        assert_eq!(x.fila(1, t0), (2, 1.0), "la tocada todavía se ve entera");
        // Al terminar de salir: la vieja abajo y transparente; la fila, vacía.
        let (c, dy, a) = x.cabecera(t0 + CANJE_SALE_MS * MS - 1);
        assert_eq!(c, 0);
        assert!(dy > 11.0 && a < 0.01);
        // Entrando: la nueva sube y aparece; la fila se llena con la vieja.
        let (c, dy, a) = x.cabecera(t0 + CANJE_SALE_MS * MS + 20 * MS);
        assert_eq!(c, 2);
        assert!(dy > 0.0 && a < 1.0);
        let fin = t0 + (CANJE_SALE_MS + CANJE_ENTRA_MS) * MS;
        assert_eq!(x.cabecera(fin), (2, 0.0, 1.0));
        assert_eq!(x.fila(1, fin), (0, 1.0));
        assert_eq!(x.fila(0, fin), (1, 1.0), "las otras filas no se tocan");
        assert!(x.animando(t0 + 100 * MS) && !x.animando(fin + 1000 * MS));
    }

    #[test]
    fn quieto_no_anima() {
        let x = Eleccion::new(vec!["a".into(), "b".into()], vec!["s".into()], 0, 0);
        assert!(!x.animando(10_000 * MS));
    }
}
