//! La salida y la puesta del sol de un día, en minutos de la hora local, para la luz nocturna
//! automática. Sin red: las ecuaciones de la NOAA (Solar Calculator, de "Astronomical
//! Algorithms" de Meeus), con el sol a −0,833° bajo el horizonte (refracción y radio del disco),
//! que es lo que dan los almanaques. Medido contra Open-Meteo (tests): ±2 min.

use std::f64::consts::PI;

/// `None` en la noche o el día polar: ese día el sol no cruza el horizonte.
///
/// `offset_min` es la diferencia de la hora local con UTC ese día (−180 en Buenos Aires).
pub fn salida_y_puesta(
    lat: f64,
    lon: f64,
    (anio, mes, dia): (i32, u32, u32),
    offset_min: i32,
) -> Option<(u32, u32)> {
    let rad = PI / 180.0;
    // Día juliano al mediodía UTC y siglos julianos desde J2000.
    let jd = juliano(anio, mes, dia) + 0.5;
    let t = (jd - 2_451_545.0) / 36_525.0;
    let l0 = (280.466_46 + t * (36_000.769_83 + t * 0.000_303_2)).rem_euclid(360.0);
    let m = 357.529_11 + t * (35_999.050_29 - 0.000_153_7 * t);
    let e = 0.016_708_634 - t * (0.000_042_037 + 0.000_000_126_7 * t);
    let c = (m * rad).sin() * (1.914_602 - t * (0.004_817 + 0.000_014 * t))
        + (2.0 * m * rad).sin() * (0.019_993 - 0.000_101 * t)
        + (3.0 * m * rad).sin() * 0.000_289;
    let verdadera = l0 + c;
    let omega = 125.04 - 1934.136 * t;
    let aparente = verdadera - 0.005_69 - 0.004_78 * (omega * rad).sin();
    let oblicuidad0 =
        23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.000_59 - t * 0.001_813))) / 60.0) / 60.0;
    let oblicuidad = oblicuidad0 + 0.002_56 * (omega * rad).cos();
    let declinacion = ((oblicuidad * rad).sin() * (aparente * rad).sin()).asin();
    let y = ((oblicuidad / 2.0) * rad).tan().powi(2);
    // Ecuación del tiempo, en minutos.
    let eq = 4.0 / rad
        * (y * (2.0 * l0 * rad).sin() - 2.0 * e * (m * rad).sin()
            + 4.0 * e * y * (m * rad).sin() * (2.0 * l0 * rad).cos()
            - 0.5 * y * y * (4.0 * l0 * rad).sin()
            - 1.25 * e * e * (2.0 * m * rad).sin());
    let cos_h = ((90.833 * rad).cos() / ((lat * rad).cos() * declinacion.cos()))
        - (lat * rad).tan() * declinacion.tan();
    if !(-1.0..=1.0).contains(&cos_h) {
        return None;
    }
    let h = cos_h.acos() / rad;
    let mediodia = 720.0 - 4.0 * lon - eq + f64::from(offset_min);
    let local = |minutos: f64| (minutos.round() as i64).rem_euclid(24 * 60) as u32;
    Some((local(mediodia - 4.0 * h), local(mediodia + 4.0 * h)))
}

/// El día juliano a las 0 h UTC (algoritmo de Meeus, calendario gregoriano).
fn juliano(anio: i32, mes: u32, dia: u32) -> f64 {
    let (mut a, mut m) = (anio, mes as i32);
    if m <= 2 {
        a -= 1;
        m += 12;
    }
    let b = 2 - a / 100 + a / 400;
    (365.25 * f64::from(a + 4716)).floor()
        + (30.6001 * f64::from(m + 1)).floor()
        + f64::from(dia)
        + f64::from(b)
        - 1524.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hm(minutos: u32) -> String {
        format!("{:02}:{:02}", minutos / 60, minutos % 60)
    }

    /// Open-Meteo (`daily=sunrise,sunset`, 2026-12-05), con las coordenadas que devolvió.
    #[test]
    fn contra_open_meteo() {
        let casos = [
            ((40.417583, -3.739399), 60, ("08:22", "17:48")),
            ((59.915844, 10.760788), 60, ("08:58", "15:16")),
            ((-33.848858, 151.19551), 660, ("05:37", "19:54")),
            ((-0.17574693, -78.486755), -300, ("06:00", "18:08")),
        ];
        for ((lat, lon), off, (sale, se_pone)) in casos {
            let (s, p) = salida_y_puesta(lat, lon, (2026, 12, 5), off).unwrap();
            let cerca = |a: u32, b: &str| {
                let (h, m) = b.split_once(':').unwrap();
                let b = h.parse::<u32>().unwrap() * 60 + m.parse::<u32>().unwrap();
                a.abs_diff(b) <= 2
            };
            assert!(
                cerca(s, sale),
                "salida en {lat},{lon}: {} y no {sale}",
                hm(s)
            );
            assert!(
                cerca(p, se_pone),
                "puesta en {lat},{lon}: {} y no {se_pone}",
                hm(p)
            );
        }
    }

    #[test]
    fn noche_polar() {
        assert_eq!(
            salida_y_puesta(69.648026, 18.943802, (2026, 12, 5), 60),
            None
        );
    }

    #[test]
    fn juliano_de_j2000() {
        assert_eq!(juliano(2000, 1, 1), 2_451_544.5);
    }
}
