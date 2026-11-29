//! Dónde cae cada cosa del panel arriba de las notificaciones, y con qué color: las tarjetas y
//! sus listas, los niveles, las cuotas y el reproductor. Cada cuadro, de arriba abajo.

use std::time::{Duration, Instant};

use morgan_motor::color::{Color, Paleta, con_alfa, contraste, luminancia, mezclar};
use morgan_motor::curva::Revelado;
use morgan_motor::parley::Layout;
use morgan_motor::texto;
use morgan_motor::vello::kurbo::{Point, Rect};

use super::trazo::{Degrade, Trazo};
use super::{ANCHO, ENTRE, Hoja, Objetivo, RADIO, Ui};
use crate::centro::marquesina;
use crate::centro::vista::{
    BotonCampo, BotonRepro, Contenido, Cuota, ListaId, Nivel, Opcion, Toque, VistaQr,
};

/// La tarjeta: 8 de relleno, el cuadrito de 36 y 10 hasta el texto.
const RELLENO: f64 = 8.0;
pub const CUADRO: f64 = 36.0;
/// El QR de una Wi-Fi guardada, el cuadrito encendido en grande: un QR de 29 módulos (el de una
/// clave común) con su margen sale de 3 px por módulo.
const QR_LADO: f64 = 132.0;
const AL_TEXTO: f64 = 10.0;
/// Las opciones de una lista: la columna del glifo (32 más 4) y 10 hasta el texto.
const COLUMNA_GLIFO: f64 = 32.0;
const TRAS_GLIFO: f64 = 4.0;
/// El slider: el relleno de la escala (4 arriba, 14 a la derecha, 2 abajo) alrededor de los 10
/// de alto mínimo de una escala de GTK, con el canal de 5 centrado (2 abajo de su borde).
const ESCALA_ALTO: f64 = 16.0;
const CANAL_Y: f64 = 6.0;
const CANAL_ALTO: f64 = 5.0;
const ESCALA_DERECHA: f64 = 14.0;
/// El reproductor.
const CARATULA: f64 = 72.0;
const BOTON_REPRO: f64 = 32.0;
const ICONO_REPRO: f64 = 16.0;
/// Lo apagado del reproductor (mezclar o repetir sin poner), y un botón deshabilitado (el
/// `-gtk-icon-filter: opacity(0.5)` del tema; el color sigue siendo el de la hoja).
const APAGADO: f32 = 0.5;

/// Los colores del QR, con una sola regla para cualquier tema: la placa es el degradé de los
/// íconos encendidos (`primary → tertiary`) y los módulos, el rol más oscuro de la paleta. Si un
/// extremo de la placa no llega a 4,5:1 contra los módulos, se aclara hacia el rol más claro lo
/// justo para llegar; en los temas oscuros no hace falta y la placa queda igual a un ícono.
pub(super) fn colores_qr(p: &Paleta) -> (Color, Color, Color) {
    let roles = [
        p.surface,
        p.surface_container_low,
        p.surface_container,
        p.on_surface,
        p.on_surface_variant,
        p.primary,
        p.tertiary,
    ];
    let por_luz = |x: &&Color, y: &&Color| luminancia(x).total_cmp(&luminancia(y));
    let tinta = *roles.iter().min_by(por_luz).expect("roles");
    let claro = *roles.iter().max_by(por_luz).expect("roles");
    let aclarar = |c: &Color| {
        (0..=20)
            .map(|k| mezclar(c, &claro, k as f32 / 20.0))
            .find(|m| contraste(m, &tinta) >= 4.5)
            .unwrap_or(claro)
    };
    (aclarar(&p.primary), aclarar(&p.tertiary), tinta)
}

/// El cuadrito encendido: la sombra `tertiary` y el degradé diagonal de `a` a `b`. Lo usan los
/// íconos de las tarjetas puestas (`primary → tertiary`) y la placa del QR (`colores_qr`).
fn cuadrito_encendido(h: &mut Hoja, r: Rect, p: &Paleta, a: Color, b: Color) {
    h.trazos.push(Trazo::Sombra {
        r,
        radio: RADIO,
        color: con_alfa(&p.tertiary, 0.3),
        spread: 0.0,
        blur: 6.0,
    });
    h.trazos.push(Trazo::Degrade {
        r,
        radio: RADIO,
        a,
        b,
        forma: Degrade::Diagonal,
    });
}

/// Una caja de campo (`cc-campo`) ya medida: el glifo en la columna de las opciones, el botón
/// de la derecha en la de los tildes y el texto entre los dos.
struct MarcoCampo {
    caja: Rect,
    col: Rect,
    texto: Rect,
    boton: Option<Rect>,
}

fn op(c: &Color, a: f32) -> Color {
    con_alfa(c, c[3] * a)
}

/// Lo que se ve de algo que se despliega: el alto entero por la fracción, como un
/// `GtkRevealer`.
fn visto(alto: f64, f: f64) -> f64 {
    (alto * f).round()
}

impl Ui {
    fn escala_f(&self) -> f64 {
        f64::from(self.rotulos.escala())
    }

    pub(super) fn ancho(&self, l: &Layout<u8>) -> f64 {
        texto::caja(l).0 / self.escala_f()
    }

    /// El alto de la caja de una etiqueta de GTK con ese texto.
    pub(super) fn alto(&self, l: &Layout<u8>) -> f64 {
        texto::alto_de_linea(l) / self.escala_f()
    }

    pub(super) fn armar_todo(&mut self, h: &mut Hoja, ahora: Instant) {
        let mut y = self.armar_tarjetas(h, 0.0, ahora);
        y += ENTRE;
        y = self.armar_niveles(h, y, ahora);
        if self.datos.reproductor.is_some() {
            y += ENTRE;
            y = self.armar_reproductor(h, y, ahora);
        }
        y += ENTRE;
        y = self.armar_avisos(h, y, ahora);
        h.alto = y;
    }

    /// Encendido con el puntero o con el foco del teclado a la vista.
    pub(super) fn luz(&mut self, o: Objetivo, ahora: Instant) -> f32 {
        let si = self.encima == Some(o) || (self.foco_visible && self.foco == Some(o));
        self.animos.luz(o, si, ahora)
    }

    /// El fondo de algo que se toca: el tinte de reposo, el del puntero, y el de lo abierto.
    fn fondo(
        &mut self,
        o: Objetivo,
        reposo: f32,
        puntero: f32,
        abierto: bool,
        ahora: Instant,
    ) -> Color {
        let p = &self.paleta;
        let (base, encendido) = (op(&p.on_surface, reposo), op(&p.primary, puntero));
        let l = self.luz(o, ahora);
        if abierto {
            op(&self.paleta.primary, 0.2)
        } else {
            mezclar(&base, &encendido, l)
        }
    }

    // ── Tarjetas ──

    fn armar_tarjetas(&mut self, h: &mut Hoja, y0: f64, ahora: Instant) -> f64 {
        let ancho_col = (ANCHO - ENTRE) / 2.0;
        let mut y = y0;
        let n = self.datos.tarjetas.len();
        for fila in 0..n.div_ceil(2) {
            // El alto de la fila es el de su tarjeta más alta.
            let mut alto_fila: f64 = 0.0;
            let mut armadas = Vec::new();
            for col in 0..2 {
                let i = fila * 2 + col;
                let Some(t) = self.datos.tarjetas.get(i).cloned() else {
                    continue;
                };
                let max = ancho_col - RELLENO - CUADRO - AL_TEXTO - RELLENO;
                let titulo = self.rotulos.recortada(&t.titulo, 14.0, max);
                let estado = self.rotulos.recortada(&t.estado, 12.0, max);
                let (th, eh) = (self.alto(&titulo), self.alto(&estado));
                alto_fila = alto_fila.max(RELLENO * 2.0 + CUADRO.max(th + eh));
                armadas.push((i, col, t, titulo, estado));
            }
            for (i, col, t, titulo, estado) in armadas {
                let x = col as f64 * (ancho_col + ENTRE);
                let r = Rect::new(x, y, x + ancho_col, y + alto_fila);
                let o = Objetivo::Tarjeta(i);
                let abierta = matches!(t.que, Toque::Lista(l) if self.abierta == Some(l));
                let fondo = self.fondo(o, 0.06, 0.14, abierta, ahora);
                h.objetivo(o, r, true);
                h.trazos
                    .push(Trazo::escalar(r, self.animos.escala(o, ahora)));
                h.trazos.push(Trazo::Caja {
                    r,
                    radio: RADIO,
                    color: fondo,
                });
                let cy = y + ((alto_fila - CUADRO) / 2.0).floor();
                let cuadro = Rect::new(x + RELLENO, cy, x + RELLENO + CUADRO, cy + CUADRO);
                let p = self.paleta;
                if t.encendida {
                    cuadrito_encendido(h, cuadro, &p, p.primary, p.tertiary);
                } else {
                    h.trazos.push(Trazo::Caja {
                        r: cuadro,
                        radio: RADIO,
                        color: op(&p.on_surface, 0.08),
                    });
                }
                let glifo = self.rotulos.linea(&t.glifo, 18.0, 400.0);
                h.trazos.push(Trazo::Glifo {
                    l: glifo,
                    c: cuadro.center(),
                    color: if t.encendida { p.surface } else { p.on_surface },
                });
                let (th, eh) = (self.alto(&titulo), self.alto(&estado));
                let tx = x + RELLENO + CUADRO + AL_TEXTO;
                let ty = y + ((alto_fila - th - eh) / 2.0).floor();
                h.trazos.push(Trazo::Texto {
                    l: titulo,
                    x: tx,
                    y: ty,
                    color: p.on_surface,
                });
                let color_estado = if t.alerta {
                    op(&p.error, 0.5)
                } else if t.encendida {
                    op(&p.tertiary, 0.9)
                } else {
                    op(&p.on_surface, 0.5)
                };
                h.trazos.push(Trazo::Texto {
                    l: estado,
                    x: tx,
                    y: ty + th,
                    color: color_estado,
                });
                h.trazos.push(Trazo::Fin);
            }
            y += alto_fila + if fila + 1 < n.div_ceil(2) { ENTRE } else { 0.0 };
        }
        // Las listas de las tarjetas, debajo de la grilla, en su orden.
        let listas: Vec<ListaId> = self
            .datos
            .tarjetas
            .iter()
            .filter_map(|t| match t.que {
                Toque::Lista(l) => Some(l),
                Toque::Accion(_) => None,
            })
            .collect();
        for l in listas {
            y = self.armar_lista(h, l, 0.0, ANCHO, y, 4.0, ahora);
        }
        y
    }

    // ── Listas ──

    /// La lista `l` desplegada debajo de `y`, del ancho dado; `lado` es su relleno a los
    /// costados (4 en las de las tarjetas, 0 en las de los niveles, que caen en sus columnas).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn armar_lista(
        &mut self,
        h: &mut Hoja,
        l: ListaId,
        x: f64,
        ancho: f64,
        y: f64,
        lado: f64,
        ahora: Instant,
    ) -> f64 {
        let f = self.revelado(l, ahora);
        // Abriéndose desde cero se arma igual: lo que tiene el foco ya está.
        if f <= 0.0 && self.abierta != Some(l) {
            return y;
        }
        let Some(contenido) = self.datos.listas.get(&l).cloned() else {
            return y;
        };
        let mut sub = Hoja::default();
        let alto = match contenido {
            Contenido::Opciones(ops) => {
                if ops.is_empty() {
                    return y;
                }
                self.armar_opciones(&mut sub, l, &ops, ancho, lado, ahora)
            }
            Contenido::Cuotas(filas) => self.armar_cuotas(&mut sub, &filas, ancho, ahora),
        };
        let v = visto(alto, f);
        // Se despliega hacia abajo: lo de abajo asoma primero.
        h.incrustar(
            sub,
            x,
            y + v - alto,
            Rect::new(x - 20.0, y, x + ancho + 20.0, y + v),
        );
        y + v
    }

    /// Las opciones en su recuadro (`cc-lista`), con 8 arriba; devuelve el alto.
    fn armar_opciones(
        &mut self,
        h: &mut Hoja,
        l: ListaId,
        ops: &[Opcion],
        ancho: f64,
        lado: f64,
        ahora: Instant,
    ) -> f64 {
        if l == ListaId::Red {
            self.sincronizar_qr(ops, ahora);
        }
        let top = ENTRE;
        let mut y = top + 4.0;
        let inicio = h.trazos.len();
        for (i, o) in ops.iter().enumerate() {
            y = self.armar_opcion(h, l, i, o, lado, ancho - lado * 2.0, y, ahora);
            if let Some(c) = &o.campo {
                y = self.armar_campo(h, l, c, lado, ancho - lado * 2.0, y, ahora);
            }
            if l == ListaId::Red
                && let Some(qr) = self
                    .qr_abierto
                    .as_ref()
                    .filter(|(n, _, _)| n == &o.texto)
                    .map(|(_, q, _)| q.clone())
            {
                let f = self.revelado_qr.valor(ahora);
                let mut sub = Hoja::default();
                let alto = self.armar_qr(&mut sub, &qr, lado, ancho - lado * 2.0, ahora);
                let v = visto(alto, f);
                h.incrustar(
                    sub,
                    0.0,
                    y + v - alto,
                    Rect::new(0.0, y, ancho, y + v),
                );
                y += v;
            }
        }
        y += 4.0;
        h.trazos.insert(
            inicio,
            Trazo::Caja {
                r: Rect::new(0.0, top, ancho, y),
                radio: RADIO,
                color: op(&self.paleta.on_surface, 0.04),
            },
        );
        y
    }

    fn sincronizar_qr(&mut self, ops: &[Opcion], ahora: Instant) {
        let dura = crate::animaciones::dur(super::DESPLIEGUE);
        if let Some((nombre, q)) = ops.iter().find_map(|o| o.qr.as_ref().map(|q| (&o.texto, q))) {
            if self.ver_qr.0 != q.generacion {
                self.ver_qr = (q.generacion, false);
            }
            let ya_abierta = self
                .qr_abierto
                .as_ref()
                .is_some_and(|(n, _, ab)| n == nombre && *ab);
            self.qr_abierto = Some((nombre.clone(), q.clone(), true));
            if !ya_abierta {
                self.revelado_qr.ir(true, dura, ahora);
            }
        } else if let Some((_, _, ab)) = &mut self.qr_abierto {
            if *ab {
                *ab = false;
                self.revelado_qr.ir(false, dura, ahora);
            }
            if self.revelado_qr.valor(ahora) <= 0.0 {
                self.qr_abierto = None;
            }
        }
    }

    /// Una opción (`cc-opcion`): 6 arriba y abajo, `lado` a los costados; glifo, texto y el
    /// tilde de lo puesto.
    #[allow(clippy::too_many_arguments)]
    fn armar_opcion(
        &mut self,
        h: &mut Hoja,
        l: ListaId,
        i: usize,
        o: &Opcion,
        x: f64,
        ancho: f64,
        y: f64,
        ahora: Instant,
    ) -> f64 {
        let marcada = o.marcada == Some(true);
        let tilde = marcada.then(|| self.rotulos.linea("󰄬", 14.0, 400.0));
        let ancho_tilde = tilde.as_ref().map_or(0.0, |t| self.ancho(t) + 4.0 + 10.0);
        let tx = x + 4.0 + COLUMNA_GLIFO + TRAS_GLIFO + 10.0;
        let max = (x + ancho - 4.0 - ancho_tilde - tx).max(0.0);
        let texto = self.rotulos.recortada(&o.texto, 14.0, max);
        let glifo = self.rotulos.linea(&o.glifo, 14.0, 400.0);
        let alto = 12.0 + self.alto(&texto).max(self.alto(&glifo));
        let r = Rect::new(x, y, x + ancho, y + alto);
        let obj = Objetivo::Opcion(l, i);
        let p = self.paleta;
        let fondo = self.fondo(obj, 0.0, 0.14, o.abierta, ahora);
        h.objetivo(obj, r, o.habilitada);
        let desliza = o.derecha.is_some() || o.izquierda.is_some();
        if desliza {
            h.deslizables.push((obj, r));
        }
        let dx = self.deslices.get(&obj).map_or(0.0, |d| d.dx(ahora));
        if dx != 0.0 {
            self.pista(
                h,
                r,
                dx,
                o.derecha.as_ref().map(|d| (d.glifo, d.texto.as_str())),
                o.izquierda.as_ref().map(|d| (d.glifo, d.texto.as_str())),
            );
        }
        let alfa =
            if o.habilitada { 1.0 } else { 0.6 } * crate::deslizable::opacidad(dx, ancho) as f32;
        h.trazos.push(Trazo::Grupo {
            r,
            escala: self.animos.escala(obj, ahora),
            dx,
            dy: 0.0,
            alfa,
        });
        h.trazos.push(Trazo::Caja {
            r,
            radio: RADIO,
            color: fondo,
        });
        let gy = y + 6.0;
        let col = Rect::new(x + 4.0, gy, x + 4.0 + COLUMNA_GLIFO, gy + self.alto(&glifo));
        let color_glifo = if marcada {
            p.tertiary
        } else {
            op(&p.on_surface, 0.7)
        };
        h.trazos.push(Trazo::Glifo {
            l: glifo,
            c: col.center(),
            color: color_glifo,
        });
        h.trazos.push(Trazo::Texto {
            l: texto,
            x: tx,
            y: gy,
            color: p.on_surface,
        });
        if let Some(t) = tilde {
            let w = self.ancho(&t);
            let caja = Rect::new(
                x + ancho - 4.0 - 4.0 - w,
                gy,
                x + ancho - 4.0 - 4.0,
                gy + self.alto(&t),
            );
            h.trazos.push(Trazo::Glifo {
                l: t,
                c: caja.center(),
                color: p.tertiary,
            });
        }
        h.trazos.push(Trazo::Fin);
        y + alto
    }

    pub(super) fn pista(
        &mut self,
        h: &mut Hoja,
        r: Rect,
        dx: f64,
        derecha: Option<(&str, &str)>,
        izquierda: Option<(&str, &str)>,
    ) {
        pista(
            &mut self.rotulos,
            &self.paleta,
            h,
            r,
            dx,
            derecha,
            izquierda,
        );
    }

    // ── Niveles ──

    /// Tres cajas, cada una solo si tiene algo: el audio (salida, apps, micrófono), el brillo y
    /// la batería (a la vista como un nivel, con la barra de las cuotas: no se arrastra).
    fn armar_niveles(&mut self, h: &mut Hoja, y0: f64, ahora: Instant) -> f64 {
        let (brillo, audio): (Vec<Nivel>, Vec<Nivel>) = self
            .datos
            .niveles
            .iter()
            .cloned()
            .partition(|n| n.id == crate::centro::vista::NivelId::Brillo);
        let bateria = self.datos.bateria.clone();
        let mut y = y0 - ENTRE;
        for grupo in [audio, brillo] {
            if grupo.is_empty() {
                continue;
            }
            y = self.caja_de_niveles(h, y + ENTRE, |ui, h, y| {
                grupo
                    .iter()
                    .fold(y, |y, n| ui.armar_nivel(h, n, 8.0, ANCHO - 16.0, y, ahora))
            });
        }
        if let Some(c) = &bateria {
            y = self.caja_de_niveles(h, y + ENTRE, |ui, h, y| {
                ui.armar_cuota(h, c, None, 8.0, ANCHO - 16.0, y, ahora)
            });
        }
        y
    }

    /// Una caja `cc-niveles` desde `y0`, con 4 arriba y abajo alrededor de lo que arma `filas`;
    /// devuelve dónde termina.
    fn caja_de_niveles(
        &mut self,
        h: &mut Hoja,
        y0: f64,
        filas: impl FnOnce(&mut Self, &mut Hoja, f64) -> f64,
    ) -> f64 {
        let inicio = h.trazos.len();
        let y = filas(self, h, y0 + 4.0) + 4.0;
        h.trazos.insert(
            inicio,
            Trazo::Caja {
                r: Rect::new(0.0, y0, ANCHO, y),
                radio: RADIO,
                color: op(&self.paleta.on_surface, 0.06),
            },
        );
        y
    }

    /// Un nivel (`cc-nivel`, 4 arriba y abajo): el glifo en su columna, y en la otra el nombre
    /// y el porcentaje encima del slider; debajo, su lista.
    fn armar_nivel(
        &mut self,
        h: &mut Hoja,
        n: &Nivel,
        x: f64,
        ancho: f64,
        y0: f64,
        ahora: Instant,
    ) -> f64 {
        let p = self.paleta;
        let y = y0 + 4.0;
        let valor = match self.arrastrando {
            Some((id, v)) if id == n.id => v,
            _ => n.valor,
        };
        // El glifo.
        let caja_glifo = Rect::new(x, y, x + CUADRO, y + CUADRO);
        let og = Objetivo::Glifo(n.id);
        let glifo = self.rotulos.linea(&n.glifo, 18.0, 400.0);
        let color_glifo = if n.mudo {
            p.error
        } else if n.escuchando {
            mezclar(&p.tertiary, &p.primary, self.luz(og, ahora))
        } else if n.glifo_accion.is_some() {
            mezclar(&p.on_surface, &p.primary, self.luz(og, ahora))
        } else {
            p.on_surface
        };
        if n.glifo_accion.is_some() {
            h.objetivo(og, caja_glifo, true);
        }
        h.trazos
            .push(Trazo::escalar(caja_glifo, self.animos.escala(og, ahora)));
        h.trazos.push(Trazo::Glifo {
            l: glifo,
            c: caja_glifo.center(),
            color: color_glifo,
        });
        h.trazos.push(Trazo::Fin);

        // El rótulo y el slider.
        let cx = x + CUADRO + AL_TEXTO;
        let cw = x + ancho - cx;
        let porcentaje = if n.mudo {
            tr!("mudo").to_owned()
        } else {
            format!("{valor:.0}%")
        };
        let lp = self.rotulos.linea(&porcentaje, 12.0, 400.0);
        let wp = self.ancho(&lp);
        let nombre = self
            .rotulos
            .recortada(&n.nombre, 12.0, (cw - wp - 6.0).max(0.0));
        let lh = self.alto(&nombre).max(self.alto(&lp));
        let alto_col = lh + 2.0 + ESCALA_ALTO;
        let cy = y + ((CUADRO - alto_col) / 2.0).floor();
        let on = Objetivo::Nombre(n.id);
        let abierta = n.lista.is_some_and(|l| self.abierta == Some(l));
        let r_nombre = Rect::new(cx, cy, cx + self.ancho(&nombre), cy + lh);
        // La etiqueta tiene su color (`.cc-nivel .rotulo label`): con el puntero o la lista
        // abierta solo sube la opacidad.
        let color_nombre = if n.lista.is_some() {
            let l = if abierta { 1.0 } else { self.luz(on, ahora) };
            op(&p.on_surface, 0.5 + 0.5 * l)
        } else {
            op(&p.on_surface, 0.5)
        };
        if n.lista.is_some() {
            h.objetivo(on, r_nombre, true);
        }
        h.trazos
            .push(Trazo::escalar(r_nombre, self.animos.escala(on, ahora)));
        h.trazos.push(Trazo::Texto {
            l: nombre,
            x: cx,
            y: cy,
            color: color_nombre,
        });
        h.trazos.push(Trazo::Fin);
        h.trazos.push(Trazo::Texto {
            l: lp,
            x: cx + cw - wp,
            y: cy,
            color: if n.mudo { p.error } else { p.tertiary },
        });
        let sy = cy + lh + 2.0;
        let canal = Rect::new(
            cx,
            sy + CANAL_Y,
            cx + cw - ESCALA_DERECHA,
            sy + CANAL_Y + CANAL_ALTO,
        );
        self.armar_slider(h, n, canal, valor, ahora);
        let mut y = y + CUADRO;
        if let Some(l) = n.lista {
            y = self.armar_lista(h, l, x - 8.0 + 8.0, ancho, y, 0.0, ahora);
        }
        y + 4.0
    }

    /// El canal, lo lleno con el degradé y la perilla, que crece con el foco y se achica
    /// mientras se arrastra.
    fn armar_slider(&mut self, h: &mut Hoja, n: &Nivel, canal: Rect, valor: f64, ahora: Instant) {
        let p = self.paleta;
        // El degradé en `r`, con los colores repartidos en `de` (el lleno entero).
        let degrade = |r: Rect, de: Rect| Trazo::Degrade {
            r,
            radio: RADIO,
            a: p.primary,
            b: p.tertiary,
            forma: Degrade::Horizontal { de },
        };
        let o = Objetivo::Slider(n.id);
        // Donde responde: el canal con su alto de escala.
        let zona = Rect::new(
            canal.x0 - 5.0,
            canal.y0 - CANAL_Y,
            canal.x1 + 5.0,
            canal.y0 - CANAL_Y + ESCALA_ALTO,
        );
        h.objetivo(o, zona, true);
        h.trazos.push(Trazo::Caja {
            r: canal,
            radio: RADIO,
            color: op(&p.outline_variant, 0.6),
        });
        let cx = canal.x0 + canal.width() * (valor / 100.0).clamp(0.0, 1.0);
        let lleno = Rect::new(canal.x0, canal.y0, cx, canal.y1);
        if lleno.width() > 0.0 {
            if n.mudo {
                h.trazos.push(Trazo::Caja {
                    r: lleno,
                    radio: RADIO,
                    color: op(&p.on_surface, 0.25),
                });
            } else if let Some(voz) = self.vumetro.filter(|_| n.escuchando) {
                // Escuchando: el lleno apagado y, encima, encendido hasta donde llega la voz.
                h.trazos.push(Trazo::Grupo {
                    r: lleno,
                    escala: 1.0,
                    dx: 0.0,
                    dy: 0.0,
                    alfa: 0.35,
                });
                h.trazos.push(degrade(lleno, lleno));
                h.trazos.push(Trazo::Fin);
                let voz = Rect::new(lleno.x0, lleno.y0, lleno.x0 + lleno.width() * voz, lleno.y1);
                if voz.width() > 0.0 {
                    h.trazos.push(degrade(voz, lleno));
                }
            } else {
                h.trazos.push(degrade(lleno, lleno));
            }
        }
        let encima = self.luz(o, ahora);
        let tam = self.perilla(n.id, o, ahora);
        let c = Point::new(cx, canal.center().y);
        let r = Rect::new(
            c.x - tam / 2.0,
            c.y - tam / 2.0,
            c.x + tam / 2.0,
            c.y + tam / 2.0,
        );
        if !n.mudo {
            let enfocada = self.foco_visible && self.foco == Some(o);
            let apretada = self.apretado == Some(o);
            // Las sombras de la hoja: en reposo, con el puntero, apretada y con el foco.
            let capas: [(f32, f64, f64); 2] = if enfocada {
                [(0.6, 1.0, 4.0), (0.3, 3.0, 10.0)]
            } else if apretada {
                [(0.5, 1.0, 4.0), (0.25, 2.0, 8.0)]
            } else {
                let k = f64::from(encima);
                [
                    (0.35 + 0.15 * encima, k, 3.0),
                    (0.25 * encima, 2.0 * k, 6.0 * k),
                ]
            };
            for (a, spread, blur) in capas {
                h.trazos.push(Trazo::Sombra {
                    r,
                    radio: tam / 2.0,
                    color: con_alfa(&p.tertiary, a),
                    spread,
                    blur,
                });
            }
        }
        h.trazos.push(Trazo::Caja {
            r,
            radio: tam / 2.0,
            color: if n.mudo {
                p.on_surface_variant
            } else {
                p.tertiary
            },
        });
    }

    /// El tamaño de la perilla, con su transición de 120 ms: 10, 7 apretada, 14 con el foco.
    fn perilla(&mut self, id: crate::centro::vista::NivelId, o: Objetivo, ahora: Instant) -> f64 {
        let destino = if self.apretado == Some(o) {
            7.0
        } else if self.foco_visible && self.foco == Some(o) {
            14.0
        } else {
            10.0
        };
        let t = self
            .perillas
            .entry(id)
            .or_insert_with(|| morgan_motor::curva::Transicion::new(10.0));
        t.ir(
            destino,
            crate::animaciones::dur(Duration::from_millis(120)),
            ahora,
        );
        f64::from(t.valor(ahora))
    }

    // ── Cuotas ──

    /// La caja de las cuotas (`cc-niveles`, con 8 arriba) con una fila por agente y sus otras
    /// ventanas desplegables; devuelve el alto.
    fn armar_cuotas(&mut self, h: &mut Hoja, filas: &[Cuota], ancho: f64, ahora: Instant) -> f64 {
        let top = ENTRE;
        let inicio = h.trazos.len();
        let mut y = top + 4.0;
        for (i, c) in filas.iter().enumerate() {
            let tocable = !c.otras.is_empty();
            y = self.armar_cuota(h, c, tocable.then_some(i), 8.0, ancho - 16.0, y, ahora);
            let f = self
                .revelados_cuotas
                .get(&i)
                .map_or(0.0, |r| r.valor(ahora));
            if f > 0.0 && tocable {
                let mut sub = Hoja::default();
                let mut sy = ENTRE + 4.0;
                for o in &c.otras {
                    sy = self.armar_cuota(&mut sub, o, None, 0.0, ancho - 16.0, sy, ahora);
                }
                sy += 4.0;
                sub.trazos.insert(
                    0,
                    Trazo::Caja {
                        r: Rect::new(0.0, ENTRE, ancho - 16.0, sy),
                        radio: RADIO,
                        color: op(&self.paleta.on_surface, 0.04),
                    },
                );
                let v = visto(sy, f);
                h.incrustar(sub, 8.0, y + v - sy, Rect::new(0.0, y, ancho, y + v));
                y += v;
            }
        }
        y += 4.0;
        h.trazos.insert(
            inicio,
            Trazo::Caja {
                r: Rect::new(0.0, top, ancho, y),
                radio: RADIO,
                color: op(&self.paleta.on_surface, 0.06),
            },
        );
        y
    }

    /// Una fila de cuotas: un nivel con el canal del slider, sin perilla.
    #[allow(clippy::too_many_arguments)]
    fn armar_cuota(
        &mut self,
        h: &mut Hoja,
        c: &Cuota,
        tocable: Option<usize>,
        x: f64,
        ancho: f64,
        y0: f64,
        ahora: Instant,
    ) -> f64 {
        let p = self.paleta;
        let y = y0 + 4.0;
        let caja_glifo = Rect::new(x, y, x + CUADRO, y + CUADRO);
        let glifo = self.rotulos.linea(&c.glifo, 18.0, 400.0);
        h.trazos.push(Trazo::Glifo {
            l: glifo,
            c: caja_glifo.center(),
            color: if c.alerta { p.error } else { p.on_surface },
        });
        let cx = x + CUADRO + AL_TEXTO;
        let cw = x + ancho - cx;
        let lp = self.rotulos.linea(&c.porcentaje, 12.0, 400.0);
        let wp = self.ancho(&lp);
        let renueva = (!c.renueva.is_empty()).then(|| self.rotulos.linea(&c.renueva, 12.0, 400.0));
        let wr = renueva.as_ref().map_or(0.0, |r| self.ancho(r) + 6.0);
        let nombre = self
            .rotulos
            .recortada(&c.nombre, 12.0, (cw - wp - 6.0 - wr).max(0.0));
        let lh = self.alto(&nombre).max(self.alto(&lp));
        let alto_col = lh + 2.0 + ESCALA_ALTO;
        let cy = y + ((CUADRO - alto_col) / 2.0).floor();
        let r_nombre = Rect::new(cx, cy, cx + self.ancho(&nombre), cy + lh);
        // Como el nombre de un nivel: con el puntero o la lista abierta sube la opacidad, y
        // apretado se achica.
        let (color_nombre, escala) = match tocable {
            Some(i) => {
                let o = Objetivo::Cuota(i);
                h.objetivo(o, r_nombre, true);
                let l = if self.cuota == Some(i) {
                    1.0
                } else {
                    self.luz(o, ahora)
                };
                (
                    op(&p.on_surface, 0.5 + 0.5 * l),
                    self.animos.escala(o, ahora),
                )
            }
            None => (op(&p.on_surface, 0.5), 1.0),
        };
        h.trazos.push(Trazo::escalar(r_nombre, escala));
        h.trazos.push(Trazo::Texto {
            l: nombre,
            x: cx,
            y: cy,
            color: color_nombre,
        });
        h.trazos.push(Trazo::Fin);
        if let Some(r) = renueva {
            h.trazos.push(Trazo::Texto {
                l: r,
                x: cx + cw - wp - wr,
                y: cy,
                color: op(&p.on_surface, 0.5),
            });
        }
        h.trazos.push(Trazo::Texto {
            l: lp,
            x: cx + cw - wp,
            y: cy,
            color: if c.alerta { p.error } else { p.tertiary },
        });
        // El canal del slider, sin la perilla.
        let by = cy + lh + 2.0 + CANAL_Y;
        let canal = Rect::new(cx, by, cx + cw - ESCALA_DERECHA, by + CANAL_ALTO);
        let alfa = if c.apagada { 0.5 } else { 1.0 };
        h.trazos.push(Trazo::Grupo {
            r: canal,
            escala: 1.0,
            dx: 0.0,
            dy: 0.0,
            alfa,
        });
        h.trazos.push(Trazo::Caja {
            r: canal,
            radio: RADIO,
            color: op(&p.outline_variant, 0.6),
        });
        let lleno = Rect::new(
            canal.x0,
            canal.y0,
            canal.x0 + canal.width() * c.fraccion.clamp(0.0, 1.0),
            canal.y1,
        );
        if lleno.width() > 0.0 {
            h.trazos.push(Trazo::Sombra {
                r: lleno,
                radio: RADIO,
                color: con_alfa(&p.tertiary, 0.35),
                spread: 0.0,
                blur: 4.0,
            });
            h.trazos.push(Trazo::Degrade {
                r: lleno,
                radio: RADIO,
                a: p.primary,
                b: p.tertiary,
                forma: Degrade::Horizontal { de: lleno },
            });
        }
        h.trazos.push(Trazo::Fin);
        y + CUADRO + 4.0
    }

    // ── Reproductor ──

    fn armar_reproductor(&mut self, h: &mut Hoja, y0: f64, ahora: Instant) -> f64 {
        let Some(r) = self.datos.reproductor.clone() else {
            return y0;
        };
        let p = self.paleta;
        let x = 8.0;
        let mut y = y0 + 8.0;
        // Arriba: la carátula y los textos al lado, centrados.
        let tx = if r.caratula.is_some() {
            x + CARATULA + 12.0
        } else {
            x
        };
        let tw = ANCHO - 8.0 - tx;
        let titulo = self.rotulos.linea(&r.titulo, 14.0, 400.0);
        let sub = (!r.subtitulo.is_empty()).then(|| self.rotulos.recortada(&r.subtitulo, 12.0, tw));
        let th = self.alto(&titulo);
        let sh = sub.as_ref().map_or(0.0, |s| self.alto(s) + 4.0);
        let alto_arriba = if r.caratula.is_some() {
            CARATULA.max(th + sh)
        } else {
            th + sh
        };
        let fin = y0 + 8.0 + alto_arriba + BOTON_REPRO + 8.0;
        let caja = Rect::new(0.0, y0, ANCHO, fin);
        h.trazos.push(Trazo::Caja {
            r: caja,
            radio: RADIO,
            color: op(&p.on_surface, 0.06),
        });
        self.armar_ecualizador(h, caja, ahora);
        if let Some(img) = &r.caratula {
            h.trazos.push(Trazo::Imagen {
                img: img.clone(),
                r: Rect::new(
                    x,
                    y + ((alto_arriba - CARATULA) / 2.0).floor(),
                    x + CARATULA,
                    y + ((alto_arriba - CARATULA) / 2.0).floor() + CARATULA,
                ),
                radio: RADIO,
                alfa: 1.0,
            });
        }
        let ty = y + ((alto_arriba - th - sh) / 2.0).floor();
        // El título en marquesina si no entra.
        let sobra = (self.ancho(&titulo) - tw).max(0.0);
        self.sobra_titulo = sobra;
        let t = ahora
            .saturating_duration_since(self.marquesina)
            .as_secs_f64();
        let corrido = marquesina::posicion(t, sobra).round();
        h.trazos.push(Trazo::Recorte {
            r: Rect::new(tx, ty, tx + tw, ty + th),
            radio: 0.0,
        });
        h.trazos.push(Trazo::Texto {
            l: titulo,
            x: tx - corrido,
            y: ty,
            color: p.on_surface,
        });
        h.trazos.push(Trazo::Fin);
        if let Some(s) = sub {
            h.trazos.push(Trazo::Texto {
                l: s,
                x: tx,
                y: ty + th + 4.0,
                color: op(&p.on_surface, 0.5),
            });
        }
        y += alto_arriba;

        // Los botones, centrados, cada 6.
        let mut botones = Vec::new();
        if let Some(m) = r.mezcla {
            botones.push((
                BotonRepro::Mezcla,
                self.datos.iconos.mezcla.clone(),
                true,
                m,
            ));
        }
        botones.push((
            BotonRepro::Anterior,
            self.datos.iconos.anterior.clone(),
            r.puede_anterior,
            true,
        ));
        let play = if r.sonando {
            self.datos.iconos.pausa.clone()
        } else {
            self.datos.iconos.play.clone()
        };
        botones.push((BotonRepro::Play, play, true, true));
        botones.push((
            BotonRepro::Siguiente,
            self.datos.iconos.siguiente.clone(),
            r.puede_siguiente,
            true,
        ));
        if let Some(rep) = &r.repetir {
            let icono = if rep == "Track" { // no-tr
                self.datos.iconos.repetir_uno.clone()
            } else {
                self.datos.iconos.repetir.clone()
            };
            botones.push((BotonRepro::Repetir, icono, true, rep != "None")); // no-tr
        }
        let total = botones.len() as f64 * BOTON_REPRO + (botones.len() as f64 - 1.0) * 6.0;
        let mut bx = ((ANCHO - total) / 2.0).floor();
        for (b, icono, habilitado, encendido) in botones {
            let rb = Rect::new(bx, y, bx + BOTON_REPRO, y + BOTON_REPRO);
            let o = Objetivo::Repro(b);
            let color = if !habilitado {
                op(&p.on_surface, APAGADO)
            } else {
                let c = mezclar(&p.on_surface, &p.primary, self.luz(o, ahora));
                op(&c, if encendido { 1.0 } else { APAGADO })
            };
            if habilitado {
                h.objetivo(o, rb, true);
            }
            if let Some(img) = icono {
                let c = rb.center();
                let ri = Rect::new(
                    c.x - ICONO_REPRO / 2.0,
                    c.y - ICONO_REPRO / 2.0,
                    c.x + ICONO_REPRO / 2.0,
                    c.y + ICONO_REPRO / 2.0,
                );
                h.trazos
                    .push(Trazo::escalar(rb, self.animos.escala(o, ahora)));
                h.trazos.push(Trazo::Mascara { img, r: ri, color });
                h.trazos.push(Trazo::Fin);
            }
            bx += BOTON_REPRO + 6.0;
        }
        fin
    }

    /// Barras finas desde abajo hasta el 75 % del alto, en espejo, cada una con su tramo del
    /// degradé de toda la tarjeta; se desvanece en 600 ms.
    fn armar_ecualizador(&mut self, h: &mut Hoja, caja: Rect, ahora: Instant) {
        let alfa = self.ecualizador.0.valor(ahora) * 0.22;
        let niveles = &self.ecualizador.1;
        let n = niveles.len();
        if alfa <= 0.0 || n == 0 {
            return;
        }
        let p = self.paleta;
        const SEPARACION: f64 = 3.0;
        let w = ((caja.width() - SEPARACION * (n as f64 - 1.0)) / n as f64).max(1.0);
        h.trazos.push(Trazo::Recorte {
            r: caja,
            radio: RADIO,
        });
        h.trazos.push(Trazo::Grupo {
            r: caja,
            escala: 1.0,
            dx: 0.0,
            dy: 0.0,
            alfa,
        });
        for (i, v) in niveles.iter().enumerate() {
            let alto = (v * caja.height() * 0.75).max(w);
            let x = caja.x0 + i as f64 * (w + SEPARACION);
            let barra = Rect::new(x, caja.y1 - alto, x + w, caja.y1);
            h.trazos.push(Trazo::Degrade {
                r: barra,
                radio: w / 2.0,
                a: p.primary,
                b: p.tertiary,
                forma: Degrade::Horizontal { de: caja },
            });
        }
        h.trazos.push(Trazo::Fin);
        h.trazos.push(Trazo::Fin);
    }

    /// El campo debajo de una opción (`cc-clave`, 2 arriba y abajo): la caja del launcher
    /// con el glifo, lo escrito y un botón, y el aviso debajo.
    /// El alto de una caja de campo: 6 arriba y abajo de una línea de 14.
    fn alto_campo(&mut self) -> f64 {
        let m = self.rotulos.linea("M", 14.0, 400.0);
        6.0 + self.alto(&m) + 6.0
    }

    /// Mide una caja de campo en `y`, con un botón a la derecha de ancho `boton`. La comparten
    /// el campo de las listas y las filas de la tarjeta del QR.
    fn marco_campo(&mut self, x: f64, y: f64, ancho: f64, boton: Option<f64>) -> MarcoCampo {
        let alto = self.alto_campo();
        let linea = |x0: f64, x1: f64| Rect::new(x0, y + 6.0, x1, y + alto - 6.0);
        let col = linea(x + 4.0, x + 4.0 + COLUMNA_GLIFO);
        let boton = boton.map(|w| linea(x + ancho - 10.0 - w, x + ancho - 10.0));
        let fin = boton.map_or(x + ancho - 10.0, |b| b.x0 - 10.0);
        MarcoCampo {
            caja: Rect::new(x, y, x + ancho, y + alto),
            col,
            texto: linea(col.x1 + TRAS_GLIFO + 10.0, fin),
            boton,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn armar_campo(
        &mut self,
        h: &mut Hoja,
        l: ListaId,
        c: &crate::centro::vista::Campo,
        x: f64,
        ancho: f64,
        y0: f64,
        ahora: Instant,
    ) -> f64 {
        let p = self.paleta;
        let mut y = y0 + 2.0;
        let (tf, latido) = self.animo_campo(l, c, ahora);
        let (dx, tinte, aviso_alfa) = fallo_de_campo(tf);
        if let Some(caja) = &c.caja {
            let entrada = self.campos.entry(l).or_default();
            entrada.preparar(c.generacion);
            let ver = entrada.ver;
            let lb = caja.boton.map(|b| {
                let s = match b {
                    BotonCampo::Ojo if ver => "\u{F0209}",
                    BotonCampo::Ojo => "\u{F0208}",
                    BotonCampo::Tilde(_) => "󰄬",
                };
                self.rotulos.linea(s, pt_glifo(), 400.0)
            });
            let m = self.marco_campo(x, y, ancho, lb.as_ref().map(|l| self.ancho(l)));
            let r = m.caja;
            h.trazos.push(Trazo::Grupo {
                r,
                escala: 1.0,
                dx,
                dy: 0.0,
                alfa: latido,
            });
            h.trazos.push(Trazo::Caja {
                r,
                radio: RADIO,
                color: mezclar(&op(&p.on_surface, 0.06), &op(&p.error, 0.3), tinte),
            });
            let glifo = self.rotulos.linea(caja.glifo, pt_glifo(), 400.0);
            h.trazos.push(Trazo::Glifo {
                l: glifo,
                c: m.col.center(),
                color: op(&p.on_surface, 0.7),
            });
            // El botón de la derecha, en la columna de los tildes.
            if let (Some(b), Some(lb), Some(rb)) = (caja.boton, lb, m.boton) {
                let o = Objetivo::BotonCampo(l);
                let color = if caja.ocupado {
                    op(&p.on_surface, 0.5)
                } else {
                    mezclar(&p.on_surface, &p.primary, self.luz(o, ahora))
                };
                if !caja.ocupado {
                    h.objetivo(o, rb, matches!(b, BotonCampo::Tilde(_)));
                }
                h.trazos.push(Trazo::Glifo {
                    l: lb,
                    c: rb.center(),
                    color,
                });
            }
            let zona = m.texto;
            let o = Objetivo::Campo(l);
            let editable = caja.fijo.is_none() && !caja.ocupado;
            if editable {
                h.objetivo(o, zona, true);
            }
            let enfocado = self.foco == Some(o);
            self.armar_entrada(h, l, caja, zona, enfocado, ahora);
            h.trazos.push(Trazo::Fin);
            y += r.height();
        }
        if let Some((aviso, error)) = &c.aviso {
            y += 4.0;
            let ancho_aviso = ancho - 50.0 - 4.0;
            let la = self
                .rotulos
                .parrafo(&glib_escape(aviso), 12.0, ancho_aviso, 0);
            let al = texto::caja(&la).1 / self.escala_f();
            let alfa = if *error { aviso_alfa } else { 1.0 };
            h.trazos.push(Trazo::Grupo {
                r: Rect::ZERO,
                escala: 1.0,
                dx: 0.0,
                dy: 0.0,
                alfa,
            });
            h.trazos.push(Trazo::Texto {
                l: la,
                x: x + 50.0,
                y,
                color: if *error {
                    p.error
                } else {
                    op(&p.on_surface, 0.5)
                },
            });
            h.trazos.push(Trazo::Fin);
            y += al + 2.0;
        }
        y + 2.0
    }

    /// La tarjeta desplegable debajo de una Wi-Fi guardada: a la izquierda el código QR sobre el
    /// cuadrito encendido (ver `colores_qr`) y a la derecha el
    /// título/estado, la clave con el ojo y el botón de copiar.
    fn armar_qr(
        &mut self,
        h: &mut Hoja,
        qr: &VistaQr,
        x: f64,
        ancho: f64,
        ahora: Instant,
    ) -> f64 {
        let p = self.paleta;
        let y = 2.0;
        let alto_caja = RELLENO * 2.0 + QR_LADO;
        let r = Rect::new(x, y, x + ancho, y + alto_caja);
        h.trazos.push(Trazo::Caja {
            r,
            radio: RADIO,
            color: op(&p.on_surface, 0.06),
        });

        let cuadro = Rect::new(
            x + RELLENO,
            y + RELLENO,
            x + RELLENO + QR_LADO,
            y + RELLENO + QR_LADO,
        );
        let (a, b, tinta) = colores_qr(&p);
        cuadrito_encendido(h, cuadro, &p, a, b);

        let n = qr.qr.lado;
        if n > 0 && qr.qr.modulos.len() == n * n {
            let e = self.escala_f();
            let px_cuadro = (QR_LADO * e).round();
            let mod_px = (px_cuadro / (n as f64 + 6.0)).floor().max(2.0);
            let qr_px = mod_px * n as f64;
            let ox = cuadro.x0 + ((px_cuadro - qr_px) / 2.0).floor() / e;
            let oy = cuadro.y0 + ((px_cuadro - qr_px) / 2.0).floor() / e;
            let paso = mod_px / e;
            // Cada tramo seguido de módulos de una fila, una caja.
            for ry in 0..n {
                let fila = &qr.qr.modulos[ry * n..(ry + 1) * n];
                let mut rx = 0;
                while rx < n {
                    if !fila[rx] {
                        rx += 1;
                        continue;
                    }
                    let ini = rx;
                    while rx < n && fila[rx] {
                        rx += 1;
                    }
                    h.trazos.push(Trazo::Caja {
                        r: Rect::new(
                            ox + ini as f64 * paso,
                            oy + ry as f64 * paso,
                            ox + rx as f64 * paso,
                            oy + (ry + 1) as f64 * paso,
                        ),
                        radio: 0.0,
                        color: tinta,
                    });
                }
            }
        }

        let dx = cuadro.x1 + AL_TEXTO;
        let dw = (x + ancho - RELLENO - dx).max(0.0);
        let titulo = self.rotulos.recortada(tr!("Compartir Wi-Fi"), 14.0, dw);
        let sub = self.rotulos.recortada(&qr.subtitulo, 12.0, dw);
        let (th, sh) = (self.alto(&titulo), self.alto(&sub));
        let ty = if qr.clave.is_some() {
            cuadro.y0 + 2.0
        } else {
            cuadro.y0 + ((QR_LADO - th - sh) / 2.0).floor()
        };
        h.trazos.push(Trazo::Texto {
            l: titulo,
            x: dx,
            y: ty,
            color: p.on_surface,
        });
        h.trazos.push(Trazo::Texto {
            l: sub,
            x: dx,
            y: ty + th,
            color: p.on_surface_variant,
        });

        if let Some((clave, _)) = &qr.clave {
            // Dos cajas de campo apoyadas en el pie del QR: la clave con el ojo y «Copiar clave».
            let alto_fila = self.alto_campo();
            let by = cuadro.y1 - alto_fila;
            let ky = by - 6.0 - alto_fila;

            let ver = self.ver_qr.1;
            let g_ojo = self
                .rotulos
                .linea(if ver { "\u{F0209}" } else { "\u{F0208}" }, pt_glifo(), 400.0);
            let k = self.marco_campo(dx, ky, dw, Some(self.ancho(&g_ojo)));
            h.trazos.push(Trazo::Caja {
                r: k.caja,
                radio: RADIO,
                color: op(&p.on_surface, 0.06),
            });
            let g_llave = self.rotulos.linea("󰌆", pt_glifo(), 400.0);
            h.trazos.push(Trazo::Glifo {
                l: g_llave,
                c: k.col.center(),
                color: op(&p.on_surface, 0.7),
            });
            if let Some(rb) = k.boton {
                h.objetivo(Objetivo::VerQr, rb, true);
                let luz_ojo = self.luz(Objetivo::VerQr, ahora);
                h.trazos.push(Trazo::Glifo {
                    l: g_ojo,
                    c: rb.center(),
                    color: mezclar(&p.on_surface, &p.primary, luz_ojo),
                });
            }
            let l_clave = if ver {
                self.rotulos.recortada(clave.as_str(), 14.0, k.texto.width())
            } else {
                let n_chars = clave.as_str().chars().count().clamp(8, 24);
                let puntos: String = std::iter::repeat_n('•', n_chars).collect();
                self.rotulos.recortada(&puntos, 14.0, k.texto.width())
            };
            h.trazos.push(Trazo::Texto {
                l: l_clave,
                x: k.texto.x0,
                y: k.texto.y0,
                color: p.on_surface,
            });

            // Botón para copiar la clave.
            let c = self.marco_campo(dx, by, dw, None);
            let o_copiar = Objetivo::CopiarQr;
            let fondo_copiar = self.fondo(o_copiar, 0.06, 0.14, false, ahora);
            let luz_copiar = self.luz(o_copiar, ahora);
            h.objetivo(o_copiar, c.caja, true);
            h.trazos
                .push(Trazo::escalar(c.caja, self.animos.escala(o_copiar, ahora)));
            h.trazos.push(Trazo::Caja {
                r: c.caja,
                radio: RADIO,
                color: fondo_copiar,
            });
            let g_copiar = self.rotulos.linea("󰆏", pt_glifo(), 400.0);
            h.trazos.push(Trazo::Glifo {
                l: g_copiar,
                c: c.col.center(),
                color: mezclar(&op(&p.on_surface, 0.7), &p.primary, luz_copiar),
            });
            let l_copiar = self
                .rotulos
                .recortada(tr!("Copiar clave"), 14.0, c.texto.width());
            h.trazos.push(Trazo::Texto {
                l: l_copiar,
                x: c.texto.x0,
                y: c.texto.y0,
                color: p.on_surface,
            });
            h.trazos.push(Trazo::Fin);
        }

        y + alto_caja + 2.0
    }
}

impl Ui {
    /// Desde cuándo tiembla el campo de `l` (segundos, mientras dura) y su opacidad por el
    /// latido mientras está ocupado (el `grabando` del menú de sistema: 1 → 0,55 → 1 en 1 s).
    fn animo_campo(
        &mut self,
        l: ListaId,
        c: &crate::centro::vista::Campo,
        ahora: Instant,
    ) -> (Option<f64>, f32) {
        let visto = self.fallos.get(&l).map_or(0, |(n, _)| *n);
        if c.fallo > visto {
            self.fallos.insert(l, (c.fallo, ahora));
        }
        let tf = self
            .fallos
            .get(&l)
            .filter(|(n, _)| *n == c.fallo && c.fallo > 0)
            .map(|(_, t)| ahora.saturating_duration_since(*t).as_secs_f64())
            .filter(|t| *t < crate::animaciones::dur(Duration::from_secs(3)).as_secs_f64());
        let ocupado = c.caja.as_ref().is_some_and(|k| k.ocupado);
        let latido = if ocupado {
            latido(*self.latidos.entry(l).or_insert(ahora), ahora)
        } else {
            self.latidos.remove(&l);
            1.0
        };
        if tf.is_some() || ocupado {
            self.campo_anda = true;
        }
        (tf, latido)
    }
}

/// El fallo de un campo, `tf` segundos después, como el de la clave del bloqueo a la mitad:
/// tiembla (420 ms) y se tiñe de `error` (el `fallo` del menú de sistema, que arranca más
/// fuerte, como el brillo del bloqueo) y se va de a poco; el aviso aparece después del
/// temblor. Da el corrimiento, el tinte y la opacidad del aviso.
pub(super) fn fallo_de_campo(tf: Option<f64>) -> (f64, f32, f32) {
    let temblor = crate::animaciones::dur(Duration::from_millis(420)).as_secs_f64();
    let dx = tf.map_or(0.0, |t| {
        f64::from(morgan_motor::curva::sacudida((t / temblor) as f32)) * 0.5
    });
    let tinte = tf.map_or(0.0, |t| {
        (-t / crate::animaciones::dur(Duration::from_millis(600)).as_secs_f64()).exp() as f32
    });
    let aviso_alfa = tf.map_or(1.0, |t| {
        let d = crate::animaciones::dur(Duration::from_millis(200)).as_secs_f64();
        ((t - temblor) / d).clamp(0.0, 1.0) as f32
    });
    (dx, tinte, aviso_alfa)
}

/// La opacidad de lo que se está probando, latiendo desde `desde` (el `grabando` del menú de
/// sistema: 1 → 0,55 → 1 en 1 s).
pub(super) fn latido(desde: Instant, ahora: Instant) -> f32 {
    let ciclo = crate::animaciones::dur(Duration::from_secs(1)).as_secs_f64();
    let f = (ahora.saturating_duration_since(desde).as_secs_f64() / ciclo).fract();
    let ida = 1.0 - (2.0 * f - 1.0).abs();
    1.0 - 0.45 * morgan_motor::curva::ease_in_out(ida as f32)
}

/// El tamaño de la letra que no fija la hoja: la de GTK (11 pt) en píxeles.
fn pt_glifo() -> f32 {
    texto::pt(11.0)
}

/// Un texto plano como markup (para los párrafos, que lo leen así).
pub(super) fn glib_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Si el título del reproductor no entra y anda en marquesina.
pub(super) fn titulo_no_entra(ui: &Ui) -> bool {
    ui.sobra_titulo > 0.0
}

/// Que el revelado de `k` vaya hacia `abrir`.
pub(super) fn revelar<K: std::hash::Hash + Eq>(
    m: &mut std::collections::HashMap<K, Revelado>,
    k: K,
    abrir: bool,
    dura: Duration,
    ahora: Instant,
) {
    m.entry(k)
        .or_insert_with(|| Revelado::new(!abrir))
        .ir(abrir, dura, ahora);
}

/// Lo que asoma debajo de una fila que se arrastra: la acción de ese lado.
#[allow(clippy::too_many_arguments)]
pub fn pista(
    rotulos: &mut super::Rotulos,
    p: &morgan_motor::color::Paleta,
    h: &mut Hoja,
    r: Rect,
    dx: f64,
    derecha: Option<(&str, &str)>,
    izquierda: Option<(&str, &str)>,
) {
    let asomo = crate::deslizable::asomo(dx, r.width()) as f32;
    let (accion, a_la_izquierda) = if dx > 0.0 {
        (derecha, true)
    } else {
        (izquierda, false)
    };
    h.trazos.push(Trazo::Grupo {
        r,
        escala: 1.0,
        dx: 0.0,
        dy: 0.0,
        alfa: asomo,
    });
    h.trazos.push(Trazo::Caja {
        r,
        radio: RADIO,
        color: op(&p.on_surface, 0.04),
    });
    if let Some((glifo, texto)) = accion {
        let l = rotulos.linea(&format!("{glifo}  {texto}"), 12.0, 400.0); // no-tr
        let e = f64::from(rotulos.escala());
        let (w, al) = (texto::caja(&l).0 / e, texto::alto_de_linea(&l) / e);
        let x = if a_la_izquierda {
            r.x0 + 16.0
        } else {
            r.x1 - 16.0 - w
        };
        h.trazos.push(Trazo::Texto {
            l,
            x,
            y: r.y0 + ((r.height() - al) / 2.0).floor(),
            color: op(&p.on_surface, 0.7),
        });
    }
    h.trazos.push(Trazo::Fin);
}
