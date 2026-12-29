//! Cada superficie del shell sin compositor, siempre igual: datos inventados, imágenes
//! generadas, instantes y paletas fijos. Son la referencia para cambiar algo del motor sin que
//! cambie lo que se ve (`comparar-capturas.py`, en las notas, compara dos carpetas):
//!
//!   MORGAN_CAPTURAS=/tmp/x cargo test -p morgan capturas_de_referencia -- --ignored
//!
//! Cada escena sale con las dos paletas y las dos sombras, sobre un fondo claro y uno oscuro:
//! un error de alfa se ve sobre uno de los dos.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use morgan_motor::Scene;
use morgan_motor::color::Paleta;
use morgan_motor::forma::Borde;
use morgan_motor::gpu::Gpu;
use morgan_motor::peniko::{Color, ImageData};
use morgan_motor::texto::Textos;
use smithay_client_toolkit::seat::keyboard::Keysym;

use crate::centro::dibujo::{
    Ui, ajustes::AjustesUi, calculadora::CalculadoraUi, fondos, launcher::LauncherUi,
    menu::MenuUi, permiso::PermisoUi, toasts, ventanas::VentanasUi,
};
use crate::centro::vista::*;
use crate::compositor::{Espacio, Espacios};
use crate::cuotas::{Agente, Fila as FilaCuota, Grupo as GrupoCuota, Vista};
use crate::notificaciones::modelo::Urgencia;

/// Con 0,85 el fondo de los paneles cae justo entre dos valores y vello redondea para uno u otro
/// lado según la corrida.
const OPACIDAD: f32 = 0.87;
const OSCURA: &str = "@define-color primary #9fcafd;
@define-color tertiary #d6bee5;
@define-color on_surface #e1e2e8;
@define-color on_surface_variant #c2c7cf;
@define-color error #ffb4ab;
@define-color surface #101418;
@define-color surface_container #1d2024;
@define-color surface_container_low #191c20;
@define-color outline_variant #42474e;
";
const CLARA: &str = "@define-color primary #6d5e0f;
@define-color tertiary #43664d;
@define-color on_surface #1e1b13;
@define-color on_surface_variant #4b4739;
@define-color error #ba1a1a;
@define-color surface #fff9ee;
@define-color surface_container #f4eddf;
@define-color surface_container_low #faf3e5;
@define-color outline_variant #cdc6b4;
";

/// Una foto opaca: un degradé con franjas, para que se note si se corre o se difumina.
fn foto(w: u32, h: u32, tinte: u8) -> ImageData {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let franja = if (x / 8 + y / 8) % 2 == 0 { 40 } else { 0 };
            let (r, g) = ((x * 200 / w) as u8, (y * 200 / h) as u8);
            px.extend_from_slice(&[r + franja, g + franja, tinte, 255]);
        }
    }
    crate::pixeles::rgba(px, w, h)
}

/// Un disco con el borde y un agujero translúcidos, sin premultiplicar, como un ícono.
fn disco(lado: u32, c: [u8; 3]) -> Vec<u8> {
    let m = f64::from(lado) / 2.0;
    let mut px = Vec::with_capacity((lado * lado * 4) as usize);
    for y in 0..lado {
        for x in 0..lado {
            let d = (f64::from(x) + 0.5 - m).hypot(f64::from(y) + 0.5 - m);
            let borde = (m - 1.0 - d).clamp(0.0, 1.0);
            let a = if d < m / 3.0 { 0.5 } else { 1.0 } * borde;
            px.extend_from_slice(&[c[0], c[1], c[2], (a * 255.0).round() as u8]);
        }
    }
    px
}

fn icono(lado: u32, c: [u8; 3]) -> ImageData {
    crate::pixeles::rgba(disco(lado, c), lado, lado)
}

/// El mismo disco como llega de un tema de íconos: premultiplicado.
fn icono_tema(lado: u32, c: [u8; 3]) -> ImageData {
    let mut px = disco(lado, c);
    for p in px.as_chunks_mut::<4>().0 {
        for i in 0..3 {
            p[i] = (u16::from(p[i]) * u16::from(p[3]) / 255) as u8;
        }
    }
    crate::icono::de_pixeles(px, lado, lado)
}

struct Tema {
    paleta: Paleta,
    borde: Borde,
}

/// Lo que se dibuja de una superficie: su nombre, su tamaño en píxeles y la escena.
type Captura = (&'static str, (u32, u32), Scene);

fn escena(pintar: impl FnOnce(&mut Scene)) -> Scene {
    let mut s = Scene::new();
    pintar(&mut s);
    s
}

fn cuota(agente: Agente, fraccion: f64, alerta: bool) -> Vista {
    let fila = |nombre: &str, porcentaje: &str, alerta| FilaCuota {
        nombre: nombre.into(),
        porcentaje: porcentaje.into(),
        renueva: "󰑓 2h03".into(),
        alerta,
        apagada: false,
    };
    Vista {
        agente,
        tiempo: "2h03".into(),
        fraccion: Some(fraccion),
        alerta,
        viejo: false,
        hace: Some("hace 3 h".into()),
        grupos: vec![
            GrupoCuota {
                nombre: None,
                filas: vec![fila("5 h", "64%", false), fila("semana", "8%", true)],
            },
            GrupoCuota {
                nombre: Some("Otros modelos".into()),
                filas: vec![fila("semana", "91%", false)],
            },
        ],
    }
}

fn barra(t: &mut Textos, tema: &Tema) -> Vec<Captura> {
    use crate::barra::dibujo::*;
    let app = |clave: &str, c, ws, foco| App {
        clave: clave.into(),
        nombre: clave.into(),
        imagen: Some(icono_tema(28, c)),
        ventanas: vec![Ventana { ws, foco }],
    };
    let estado = Estado {
        espacios: Espacios {
            espacios: [(1, 2), (2, 1), (3, 0), (4, 1)]
                .map(|(id, ventanas)| Espacio {
                    id,
                    monitor: "DP-1".into(),
                    ventanas,
                    nombre: id.to_string(),
                })
                .to_vec(),
            activos: vec![("DP-1".into(), 2)],
            enfocada: Some("DP-1".into()),
            urgentes: [4].into(),
            por_salida: false,
        },
        fijos: BTreeMap::from([("DP-1".into(), vec![1, 2, 3])]),
        fecha: "17 de octubre".into(),
        hora: "21:37".into(),
        avisos: 3,
        privacidad: vec!["󰍬", "󰄀"],
        grabacion: Some("1:23".into()),
        bandeja: vec![
            Icono { clave: "a".into(), tooltip: "Uno".into(), imagen: Some(icono(28, [200, 90, 60])) },
            Icono { clave: "b".into(), tooltip: "Dos".into(), imagen: Some(icono_tema(28, [60, 160, 90])) },
        ],
        apps: vec![
            app("Archivos", [80, 140, 220], 1, false),
            app("Firefox", [230, 120, 40], 2, true),
        ],
        cuotas: vec![cuota(Agente::Claude, 0.64, false), cuota(Agente::Gemini, 0.08, true)],
        ..Estado::default()
    };
    let ahora = Instant::now();
    let mut v = Vec::new();
    for (nombre, escala) in [("barra", 1), ("barra-escala-2", 2)] {
        let rotulos = Rotulos::armar(t, &estado, "DP-1", escala as f32, 1);
        let lugar = ubicar(1600.0, &rotulos, estado.bandeja.len(), 1.0);
        let animos = Animos::default();
        let s = escena(|s| {
            Pintura {
                estado: &estado,
                rotulos: &rotulos,
                lugar: &lugar,
                animos: &animos,
                paleta: &tema.paleta,
                opacidad: OPACIDAD,
                ahora,
                latido: 0.8,
            }
            .pintar(s, (1600, ALTO), f64::from(escala));
        });
        v.push((nombre, (1600 * escala, ALTO * escala), s));
    }
    let l = armar_globo(t, "3 notificaciones", 1.0);
    let s = escena(|s| pintar_globo(s, &l, &tema.paleta, OPACIDAD, 1.0));
    v.push(("barra-globo", globo_tam(&l, 1.0), s));
    let g = crate::globo_cuotas::Globo::armar(t, &cuota(Agente::Gemini, 0.64, false), 1.0);
    let s = escena(|s| g.pintar(s, &tema.paleta, OPACIDAD, 1.0));
    v.push(("globo-cuota", g.tam(), s));
    v
}

fn dock(t: &mut Textos, tema: &Tema) -> Vec<Captura> {
    use crate::dock::dibujo::*;
    use crate::dock::modelo::*;
    let pieza = |nombre: &str, marcas: Vec<Marca>, foco, seccion| Pieza {
        clave: nombre.to_lowercase(),
        nombre: nombre.into(),
        filas: [("II", "Un título de ventana", true), ("VIII", "Otra, con un título que no entra en el globo", false)]
            .map(|(espacio, titulo, foco)| Fila {
                direccion: titulo.into(),
                ws: 2,
                espacio: espacio.into(),
                titulo: titulo.into(),
                foco,
            })
            .to_vec(),
        marcas,
        foco,
        seccion,
        bandeja: None,
    };
    let piezas = [
        pieza("Firefox", vec![Marca::Foco, Marca::Aca], true, Seccion::Usada),
        pieza("Archivos", vec![Marca::Otro, Marca::Otro], false, Seccion::Usada),
        pieza("Obsidian", vec![], false, Seccion::Abierta),
        pieza("Discord", vec![Marca::Fondo], false, Seccion::Bandeja),
    ];
    let iconos = [
        icono_tema(38, [230, 120, 40]),
        icono_tema(76, [80, 140, 220]),
        icono(64, [140, 90, 220]),
        icono(38, [90, 100, 240]),
    ];
    let vistas = [cuota(Agente::Claude, 0.64, false), cuota(Agente::Gemini, 0.08, true)];
    let rotulos: Vec<RotulosCuota> = vistas.iter().map(|v| RotulosCuota::armar(t, v, 1.0)).collect();
    let tam = (800, ALTO_CAPA);
    let d = disponer(800.0, &[false, false, false, true], 2);
    let s = escena(|s| {
        pintar_dock(
            s,
            &d,
            &piezas.iter().zip(&iconos).collect::<Vec<_>>(),
            &vistas.iter().zip(&rotulos).collect::<Vec<_>>(),
            &[0.0, 1.0, 0.5, 0.0, 1.0, 0.0],
            &[0.0; 4],
            None,
            1.0,
            &tema.paleta,
            OPACIDAD,
            tema.borde,
            tam,
            1.0,
        );
    });
    let mut v = vec![("dock", tam, s)];
    let r = Rotulos::armar(t, &piezas[0], 1.0);
    let s = escena(|s| pintar_globo(s, &r, &[0.0, 1.0], &tema.paleta, OPACIDAD, 1.0));
    v.push(("dock-globo", r.tam, s));
    v
}

fn calendario(t: &mut Textos, tema: &Tema) -> Vec<Captura> {
    use crate::calendario::dibujo::*;
    use crate::calendario::modelo::Clima;
    HOY_FIJO.set(Some((2026, 10, 17)));
    let clima = |glifo: &str, temperaturas: &str| Clima {
        descripcion: "Parcialmente nublado".into(),
        temperaturas: temperaturas.into(),
        glifo: glifo.into(),
    };
    let evento = |dia: u8, resumen: &str| crate::agenda::Evento {
        inicio: format!("2026-10-{dia}T12:00:00Z"),
        dia_entero: true,
        resumen: resumen.into(),
        lugar: "Una sala".into(),
    };
    let cal = Cal {
        mes: (2026, 10),
        elegido: (2026, 10, 19),
        clima: vec![clima("󰖕", "24° / 13°"), clima("󰖗", "19° / 11°"), clima("󰖙", "27° / 15°")],
        ahora: Some("21°".into()),
        eventos: vec![evento(12, "Uno que ya pasó"), evento(19, "Reunión"), evento(28, "Dentista")],
        version: 1,
    };
    let ahora = Instant::now();
    let hoja = Hoja::armar(t, &cal, 460, 1.0);
    let mut animos = Animos::default();
    animos.encima(Objetivo::Despues, true, ahora);
    let s = escena(|s| {
        Pintura {
            hoja: &hoja,
            animos: &animos,
            paleta: &tema.paleta,
            opacidad: OPACIDAD,
            borde: tema.borde,
            ahora: ahora + Duration::from_secs(2),
            bajada: 0.0,
            marquesina: 0.0,
        }
        .pintar(s, 1.0);
    });
    HOY_FIJO.set(None);
    vec![("calendario", (460, 760), s)]
}

fn osd(t: &mut Textos, tema: &Tema) -> Vec<Captura> {
    use crate::osd::{ALTO, ANCHO, Aviso, Cuerpo, dibujo};
    let tam = (ANCHO as u32, ALTO as u32);
    let nivel = |fraccion: f64, apagada| Aviso {
        icono: Some("󰕾".into()),
        titulo: "Volumen".into(),
        cuerpo: Cuerpo::Barra { fraccion, porcentaje: fraccion * 100.0, apagada },
        ms: 1000,
    };
    [
        ("osd-nivel", nivel(0.64, false)),
        ("osd-mudo", nivel(0.4, true)),
        ("osd-estado", Aviso::estado("󰂛", "No molestar", "Activado", true, 1000)),
        ("osd-fallo", Aviso::fallo("󰌾", "Bloqueo", "Contraseña incorrecta", 1000)),
    ]
    .into_iter()
    .map(|(nombre, a)| {
        let rot = dibujo::Rotulos::armar(t, &a, tam.0, 1.0, 1);
        let s = escena(|s| {
            dibujo::pintar(s, &a, &rot, &tema.paleta, OPACIDAD, tema.borde, tam, 1.0);
        });
        (nombre, tam, s)
    })
    .collect()
}

fn aviso(id: u32, titulo: &str, cuerpo: &str) -> Aviso {
    Aviso {
        id,
        titulo: titulo.into(),
        cuerpo: cuerpo.into(),
        urgencia: Urgencia::Normal,
        llegada: crate::notificaciones::servidor::ahora() - 5 * 60,
        imagen: None,
        icono: false,
        chico: None,
        previa: None,
        progreso: None,
        acciones: Vec::new(),
    }
}

fn avisos() -> Vec<Aviso> {
    vec![
        Aviso {
            imagen: Some(foto(40, 40, 120)),
            chico: Some(icono(16, [90, 100, 240])),
            acciones: vec![
                ("a".into(), "Responder".into(), None),
                ("b".into(), "Marcar como leído".into(), None),
            ],
            ..aviso(1, "Ana", "Un mensaje con <b>negrita</b>, <i>itálica</i> y <u>subrayado</u>")
        },
        Aviso {
            urgencia: Urgencia::Critica,
            imagen: Some(icono_tema(24, [220, 60, 60])),
            icono: true,
            ..aviso(2, "Batería baja", "Queda un 5 %")
        },
        Aviso {
            previa: Some((foto(256, 144, 60), 256, 144)),
            progreso: Some(40),
            ..aviso(3, "Captura", "Guardada en Imágenes")
        },
    ]
}

fn centro(tema: &Tema) -> Vec<Captura> {
    let tarjeta = |glifo: &str, titulo: &str, estado: &str, encendida, alerta, que| Tarjeta {
        glifo: glifo.into(),
        titulo: titulo.into(),
        estado: estado.into(),
        encendida,
        alerta,
        que,
    };
    let nivel = |id, glifo: &str, nombre: &str, valor, mudo| Nivel {
        id,
        glifo: glifo.into(),
        nombre: nombre.into(),
        valor,
        mudo,
        escuchando: false,
        glifo_accion: Some(4),
        lista: Some(ListaId::Salida),
        mover: 5,
    };
    let simbolo = || Some(icono(16, [0, 0, 0]));
    let mut ui = Ui::new(tema.paleta, OPACIDAD, tema.borde);
    ui.tam = (460, 900);
    ui.datos.tarjetas = vec![
        tarjeta("󰤨", "Red", "Casa", true, false, Toque::Lista(ListaId::Red)),
        tarjeta("󰂯", "Bluetooth", "Apagado", false, false, Toque::Lista(ListaId::Bluetooth)),
        tarjeta("󰂛", "No molestar", "Apagado", false, false, Toque::Accion(1)),
        tarjeta("󰐥", "Sesión", "3 h encendida", false, true, Toque::Lista(ListaId::Sesion)),
    ];
    ui.datos.niveles = vec![
        nivel(NivelId::Salida, "󰋋", "Auriculares", 64.0, false),
        nivel(NivelId::Microfono, "󰍭", "Micrófono", 30.0, true),
    ];
    ui.datos.bateria = Some(Medidor {
        glifo: "󰂀".into(),
        nombre: "Batería".into(),
        renueva: "2 h".into(),
        porcentaje: "82%".into(),
        fraccion: 0.82,
        apagada: false,
        alerta: false,
    });
    ui.datos.iconos = Iconos {
        play: simbolo(),
        pausa: simbolo(),
        anterior: simbolo(),
        siguiente: simbolo(),
        mezcla: simbolo(),
        repetir: simbolo(),
        repetir_uno: simbolo(),
        contraer: simbolo(),
        cerrar: simbolo(),
    };
    ui.datos.reproductor = Some(Reproductor {
        caratula: Some(foto(96, 96, 180)),
        titulo: "Una canción".into(),
        subtitulo: "Alguien".into(),
        sonando: true,
        mezcla: Some(true),
        repetir: Some("Track".into()),
        puede_anterior: true,
        puede_siguiente: false,
    });
    ui.datos.grupos = vec![
        Grupo { clave: "x".into(), nombre: "Mensajes".into(), avisos: avisos() },
        Grupo { clave: "y".into(), nombre: "Correo".into(), avisos: vec![aviso(9, "Un correo", "Hola")] },
    ];
    let clave = "una-clave-2026";
    let mut casa = Opcion::new("󰤨", "Casa", Some(true), 8);
    casa.abierta = true;
    casa.qr = Some(VistaQr {
        generacion: 1,
        subtitulo: "WPA2 · Escaneá para conectar".into(),
        qr: crate::red::MatrizQr::generar(&crate::red::texto_qr_wifi(
            "Casa",
            crate::red::Seguridad::Psk,
            Some(clave),
            false,
        )),
        cerrada: true,
        clave: Some((crate::red::ClaveQr::new(clave.into()), 31)),
        cerrar: 32,
    });
    ui.datos.listas.insert(
        ListaId::Red,
        Contenido::Opciones(vec![
            Opcion::new("󰤨", "Wi-Fi", Some(true), 7),
            casa,
            Opcion::new("󰤢", "Vecino", None, 9),
        ]),
    );
    let t0 = Instant::now();
    ui.marquesina = t0 + Duration::from_secs(60);
    let mut v = Vec::new();
    for (nombre, con_red) in [("centro", false), ("centro-red", true)] {
        ui.desplegar(con_red.then_some(ListaId::Red), t0);
        ui.armar(1.0, t0);
        ui.armar(1.0, t0 + Duration::from_secs(5));
        v.push((nombre, ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0))));
    }
    v
}

fn permiso(tema: &Tema) -> Vec<Captura> {
    let mut ui = PermisoUi::new(tema.paleta, OPACIDAD, tema.borde);
    ui.tam = (900, 500);
    let t0 = Instant::now();
    ui.poner(VistaPermiso {
        usuario: "ana".into(),
        mensaje: "Se requiere autenticación para ejecutar un programa".into(),
        detalle: Some("/usr/bin/programa".into()),
        placeholder: "Contraseña".into(),
        generacion: 1,
        ..VistaPermiso::default()
    });
    ui.armar(1.0, t0 + Duration::from_secs(2));
    vec![("permiso", ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0)))]
}

fn notificaciones(tema: &Tema) -> Vec<Captura> {
    let mut ui = toasts::ToastsUi::new(tema.paleta, OPACIDAD, tema.borde);
    ui.tam = (toasts::ANCHO, 700);
    ui.avisos = avisos();
    let t0 = Instant::now();
    ui.armar(1.0, t0);
    ui.armar(1.0, t0 + Duration::from_secs(2));
    vec![("toasts", ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0)))]
}

fn launcher(tema: &Tema) -> Vec<Captura> {
    let fila = |icono, nombre: &str, generico: Option<&str>, resaltes, abierta| FilaLauncher {
        icono,
        nombre: nombre.into(),
        generico: generico.map(Into::into),
        resaltes,
        resaltes_generico: Vec::new(),
        tipo: TipoFila::Cierra,
        carpeta: false,
        abierta,
    };
    let mut ui = LauncherUi::new(tema.paleta, OPACIDAD, tema.borde);
    ui.tam = (1000, 700);
    ui.abrir("Apps".into(), false);
    let vacia = ListaLauncher {
        texto: (1, 0),
        version: 1,
        filas: Vec::new(),
        elegida: 0,
        en_carpeta: false,
        vaciar: Some("Buscar…".into()),
    };
    ui.poner_lista(vacia.clone());
    ui.tecla(Keysym::f, Some("f"), false);
    ui.tecla(Keysym::i, Some("i"), false);
    let imagen = |c| Some(IconoFila::Imagen(icono_tema(24, c)));
    ui.poner_lista(ListaLauncher {
        texto: (1, 2),
        version: 2,
        filas: vec![
            fila(imagen([80, 140, 220]), "Archivos", None, vec![], true),
            fila(imagen([230, 120, 40]), "Firefox", Some("Navegador web"), vec![(0, 2)], false),
            fila(Some(IconoFila::Simbolico(icono(24, [0, 0, 0]))), "Configurar", None, vec![(3, 5)], false),
            fila(None, "Una app con un nombre larguísimo que no entra en la fila del launcher", Some("y un genérico"), vec![], false),
        ],
        vaciar: None,
        ..vacia
    });
    ui.tecla(Keysym::Down, None, false);
    let t0 = Instant::now();
    ui.armar(1.0, t0);
    ui.armar(1.0, t0 + Duration::from_secs(2));
    let mut v = vec![("launcher", ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0)))];
    // El selector de emoji: los de color salen de la fuente.
    let emoji = |vista| fila(None, vista, None, vec![], false);
    ui.poner_lista(ListaLauncher {
        texto: (1, 2),
        version: 3,
        filas: vec![
            emoji("😀  cara sonriendo"),
            emoji("❤️  corazón rojo"),
            emoji("🇦🇷  bandera: Argentina"),
            emoji("👩‍💻  programadora 🚀 con un emoji en el texto"),
        ],
        elegida: 0,
        en_carpeta: false,
        vaciar: None,
    });
    ui.armar(1.0, t0 + Duration::from_secs(3));
    ui.armar(1.0, t0 + Duration::from_secs(6));
    v.push(("launcher-emoji", ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0))));
    v
}

/// El de una app (la bandeja, el dock) y el de sistema.
fn menus(tema: &Tema) -> Vec<Captura> {
    use crate::bandeja::menu::Marca;
    use crate::menu::arbol::{self, Control, Que, Seccion, ajuste, opcion};
    let nodo = |id, etiqueta: &str, habilitado, marca, prefijo: Option<(&str, bool)>| NodoMenu {
        id,
        etiqueta: etiqueta.into(),
        habilitado,
        marca,
        hijos: Vec::new(),
        prefijo: prefijo.map(|(p, r)| (p.to_owned(), r)),
    };
    let mut ui = MenuUi::new(
        Menu {
            salida: String::new(),
            lugar: LugarMenu::Dock { centro: 200, abajo: 20 },
            titulo: Some("Steam".into()),
            secciones: vec![
                vec![
                    nodo(1, "Una ventana", true, None, Some(("II", true))),
                    nodo(2, "Otra", true, None, Some(("VIII", false))),
                ],
                vec![
                    nodo(3, "Con casilla", true, Some(Marca::Casilla(true)), None),
                    nodo(4, "Elegida", true, Some(Marca::Radio(true)), None),
                    nodo(5, "Apagada", false, None, None),
                ],
            ],
        },
        tema.paleta,
        OPACIDAD,
    );
    ui.tam = (400, 320);
    let t0 = Instant::now();
    ui.armar(1.0, t0);
    ui.armar(1.0, t0 + Duration::from_secs(2));
    let mut v = vec![("menu", ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0)))];

    // Los cursores son las únicas imágenes que llegan en BGRA.
    let cursor = |c: [u8; 3]| {
        let bgra = icono_tema(24, [c[2], c[1], c[0]]);
        crate::menu::cursores::Muestra { ancho: 24, alto: 24, bgra: bgra.data.data().to_vec() }
    };
    let galeria = ["Uno", "Dos", "Tres"].map(|n| arbol::Opcion {
        activa: n == "Dos",
        cursor: Some(vec![cursor([230, 60, 40]), cursor([40, 90, 230])].into()),
        ..opcion(n, "", Que::Fondos)
    });
    let mut ui = AjustesUi::new(tema.paleta, OPACIDAD, tema.borde);
    ui.tam = (1280, 800);
    ui.abrir();
    let fila = |glifo, titulo: &str, seccion| FilaIndice {
        glifo,
        titulo: titulo.into(),
        donde: None,
        resaltes: Vec::new(),
        resaltes_donde: Vec::new(),
        seccion,
        destino: None,
    };
    ui.poner_indice(IndiceAjustes {
        filas: vec![
            fila(Some('󰏘'), "Apariencia", None),
            fila(None, "Cursor", Some(0)),
            fila(None, "Otra", Some(1)),
            fila(Some('󰕾'), "Sonido", None),
        ],
        elegida: 0,
        desplegar: false,
        version: 1,
    });
    ui.poner_pagina(PaginaAjustes {
        titulo: "Apariencia".into(),
        secciones: Some(vec![
            Seccion {
                titulo: "Cursor",
                filas: vec![arbol::Fila::Galeria { titulo: None, opciones: galeria.to_vec() }],
            },
            Seccion {
                titulo: "Otra",
                filas: vec![
                    ajuste("Una casilla", "con su explicación", Control::Casilla { activa: true, que: Que::Fondos }),
                    ajuste("Otra casilla", "", Control::Casilla { activa: false, que: Que::Fondos }),
                    ajuste("Una lista", "", Control::Lista(vec![opcion("Elegida", "", Que::Fondos)])),
                    ajuste("Un botón", "que confirma", Control::Confirmar(Que::Fondos)),
                ],
            },
        ]),
        entra: false,
        version: 1,
        elegir: None,
    });
    ui.armar(1.0, t0);
    ui.armar(1.0, t0 + Duration::from_secs(2));
    v.push(("menu-sistema", ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0))));
    v
}

fn calculadora(tema: &Tema) -> Vec<Captura> {
    let mut ui = CalculadoraUi::new(tema.paleta, OPACIDAD, tema.borde);
    ui.tam = (700, 800);
    ui.abrir();
    ui.poner(VistaCalculadora {
        grande: "1.234,5".into(),
        vacia: false,
        chica: "1.000 + 234,5".into(),
        copiado: true,
        cinta: vec![("2 × 3".into(), "6".into()), ("10 ÷ 4".into(), "2,5".into())],
    });
    let t0 = Instant::now();
    ui.armar(1.0, t0);
    ui.armar(1.0, t0 + Duration::from_secs(2));
    vec![("calculadora", ui.tam, escena(|s| ui.pintar(s, 1.0, 0.0)))]
}

fn banda_de_fondos(tema: &Tema) -> Vec<Captura> {
    let mut ui = fondos::FondosUi::new(tema.paleta, OPACIDAD, tema.borde);
    let rutas: Vec<PathBuf> = (0..7).map(|i| PathBuf::from(format!("/f/{i}.jpg"))).collect();
    let (tx, _rx) = smithay_client_toolkit::reexports::calloop::channel::channel();
    ui.tam = (1280, fondos::FondosUi::alto(800));
    ui.abrir(
        VistaFondos {
            salida: None,
            carpeta: "Imágenes".into(),
            rutas: rutas.clone(),
            actual: Some(rutas[3].clone()),
            faltan: Vec::new(),
            cache: PathBuf::from("/nada"),
            volver: false,
        },
        800,
        tx,
    );
    // Elegida y puesta no son la misma: se ven las dos marcas.
    ui.tecla(Keysym::Right, None, false);
    for (i, ruta) in rutas.into_iter().enumerate() {
        ui.mini(fondos::Mini { generacion: 1, ruta, img: foto(256, 256, 30 * i as u8) });
    }
    let t0 = Instant::now();
    ui.armar(1.0, t0);
    ui.armar(1.0, t0 + Duration::from_secs(2));
    vec![("fondos", ui.tam, escena(|s| ui.pintar(s, 1.0)))]
}

fn ventanas(tema: &Tema) -> Vec<Captura> {
    use crate::ventanas::modelo::{Franja, Lienzo, Rect, Ventana};
    let ventana = |dir: &str, ws, x, w| Ventana {
        direccion: dir.into(),
        clase: "kitty".into(),
        titulo: format!("Ventana {dir}"),
        ws,
        rect: Rect { x, y: 40, w, h: 1360 },
        monitor: Rect { x: 0, y: 0, w: 2560, h: 1440 },
        historia: 0,
    };
    let mut ui = VentanasUi::new(tema.paleta, OPACIDAD, tema.borde);
    ui.tam = (1280, 800);
    ui.abrir(VistaVentanas {
        salida: None,
        lienzo: Lienzo {
            ventanas: vec![
                ventana("a", 1, 10, 1260),
                ventana("b", 1, 1290, 1260),
                ventana("c", 2, 10, 2540),
            ],
            franjas: vec![
                Franja { ws: 1, ventanas: vec![0, 1] },
                Franja { ws: 2, ventanas: vec![2] },
            ],
            recientes: vec![0, 1, 2],
            ws_actual: Some(1),
        },
        sel: 1,
        por_esquina: false,
        iconos: vec![icono_tema(48, [80, 140, 220]); 3],
        fotos: vec![Some(foto(420, 453, 90)), Some(foto(420, 453, 200)), None],
        fondo: Some(foto(640, 360, 20)),
    });
    let t0 = Instant::now();
    ui.armar(1.0, t0);
    ui.armar(1.0, t0 + Duration::from_secs(2));
    vec![("ventanas", ui.tam, escena(|s| ui.pintar(s, 1.0)))]
}

/// Cuántas veces se dibuja cada escena y, si no salen todas iguales, cuántas en total; ver
/// [`mediana`].
const VECES: usize = 5;
const VECES_SI_CAMBIA: usize = 41;

/// La mediana de cada byte. vello 0.11 suma los segmentos de un píxel en el orden en que los
/// reparte la placa, y el redondeo cambia algún píxel en 1 de una vez a otra.
fn mediana(veces: &[Vec<u8>]) -> Vec<u8> {
    let mut px = veces[0].clone();
    if veces.iter().all(|v| *v == px) {
        return px;
    }
    let mut b = vec![0; veces.len()];
    for (i, p) in px.iter_mut().enumerate() {
        for (b, v) in b.iter_mut().zip(veces) {
            *b = v[i];
        }
        b.sort_unstable();
        *p = b[b.len() / 2];
    }
    px
}

fn guardar(ruta: &Path, px: &[u8], (w, h): (u32, u32)) {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let f = std::io::BufWriter::new(std::fs::File::create(ruta).unwrap());
    // Sin filtro: el comparador lee las filas tal cual.
    PngEncoder::new_with_quality(f, CompressionType::Fast, FilterType::NoFilter)
        .write_image(px, w, h, image::ExtendedColorType::Rgba8)
        .unwrap();
}

#[test]
#[ignore = "necesita GPU; escribe en MORGAN_CAPTURAS"]
fn capturas_de_referencia() {
    let dir = PathBuf::from(std::env::var_os("MORGAN_CAPTURAS").expect("MORGAN_CAPTURAS"));
    std::fs::create_dir_all(&dir).unwrap();
    let mut gpu = Gpu::sin_display("morgan");
    let mut t = Textos::new();
    let fondos = [("sobre-oscuro", Color::from_rgb8(16, 24, 48)), ("sobre-claro", Color::from_rgb8(240, 236, 220))];
    for (paleta, css) in [("oscura", OSCURA), ("clara", CLARA)] {
        for (sombra, borde) in [("negra", Borde::Sombra), ("glow", Borde::Brillo)] {
            let tema = Tema { paleta: Paleta::desde_css(css), borde };
            let todas = [
                barra(&mut t, &tema),
                dock(&mut t, &tema),
                calendario(&mut t, &tema),
                osd(&mut t, &tema),
                centro(&tema),
                notificaciones(&tema),
                launcher(&tema),
                menus(&tema),
                calculadora(&tema),
                permiso(&tema),
                banda_de_fondos(&tema),
                ventanas(&tema),
            ];
            for (nombre, tam, s) in todas.into_iter().flatten() {
                for (fondo, color) in fondos {
                    let mut dibujar = |n| -> Vec<Vec<u8>> {
                        (0..n)
                            .flat_map(|_| gpu.sobre(&s, tam, &[color]).expect("dibujar"))
                            .collect()
                    };
                    let mut veces = dibujar(VECES);
                    if veces.iter().any(|v| *v != veces[0]) {
                        veces.extend(dibujar(VECES_SI_CAMBIA - VECES));
                    }
                    let ruta = dir.join(format!("{nombre}-{paleta}-{sombra}-{fondo}.png"));
                    guardar(&ruta, &mediana(&veces), tam);
                }
            }
        }
    }
}
