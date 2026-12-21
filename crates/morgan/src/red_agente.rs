//! El agente de secretos de NetworkManager: contesta cuando NetworkManager necesita una clave
//! que no tiene (la red cambió de clave, una red empresarial, al reconectar). Sin un agente,
//! esa conexión falla en silencio (VibePanel #260). La clave se pide en el mismo diálogo que
//! polkit (`polkit::PedidoClave`).
//!
//! Lo que pide: la `psk` (WPA personal y WPA3), la `wep-key0` (WEP) y la `password` de 802.1x.
//! Lo demás (las VPN, que piden por el diálogo de su plugin) se contesta `NoSecrets`.
//!
//! No guarda nada: con capacidades 0, NetworkManager guarda las claves él mismo (en el perfil,
//! para todos los usuarios), como cuando morgan conecta desde el centro.
//!
//! Si NetworkManager se reinicia, el registro se pierde: se sigue su nombre en el bus y se
//! vuelve a registrar (VibePanel #232).

use std::collections::HashMap;
use std::rc::Rc;

use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::polkit::{PedidoClave, Polkit};

const NM: &str = "org.freedesktop.NetworkManager";
const RUTA: &str = "/org/freedesktop/NetworkManager/SecretAgent";
const IDENTIDAD: &str = "org.morgan.red";

/// `NM_SECRET_AGENT_GET_SECRETS_FLAG_ALLOW_INTERACTION`: sin esto, nadie está mirando.
const PUEDE_PREGUNTAR: u32 = 0x1;

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
enum ErrorAgente {
    #[zbus(error)]
    ZBus(zbus::Error),
    UserCanceled(String),
    NoSecrets(String),
}

/// La clave que va en `setting`, según lo que es la conexión.
pub fn clave_de(setting: &str, gestion: Option<&str>) -> Option<&'static str> {
    match (setting, gestion) {
        ("802-11-wireless-security", Some("wpa-psk" | "sae" | "wpa-none")) => Some("psk"),
        ("802-11-wireless-security", Some("none")) => Some("wep-key0"),
        ("802-1x", _) => Some("password"),
        _ => None,
    }
}

fn texto(s: &Settings, grupo: &str, clave: &str) -> Option<String> {
    let v = s.get(grupo)?.get(clave)?;
    match &**v {
        Value::Str(t) => Some(t.to_string()),
        Value::Array(a) => {
            let bytes: Vec<u8> = a.iter().filter_map(|x| u8::try_from(x).ok()).collect();
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        _ => None,
    }
}

pub fn cookie(ruta: &str, setting: &str) -> String {
    format!("nm:{ruta}:{setting}")
}

/// Lo que contesta el hilo principal a un pedido.
enum Respuesta {
    Clave(String),
    Cancelada,
    /// El centro está probando una clave: un fallo lo cuenta él («Contraseña incorrecta»), no
    /// un segundo campo.
    NoPreguntar,
}

enum AlHilo {
    Pedir(PedidoClave, async_channel::Sender<Respuesta>),
    Cancelar(String),
}

/// zbus atiende en su propio hilo: el agente solo pasa los pedidos al principal por un canal
/// (como el de polkit).
struct Agente {
    al_hilo: async_channel::Sender<AlHilo>,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Agente {
    async fn get_secrets(
        &self,
        connection: Settings,
        connection_path: OwnedObjectPath,
        setting_name: String,
        _hints: Vec<String>,
        flags: u32,
    ) -> Result<Settings, ErrorAgente> {
        let gestion = texto(&connection, "802-11-wireless-security", "key-mgmt");
        let Some(campo) = clave_de(&setting_name, gestion.as_deref()) else {
            return Err(ErrorAgente::NoSecrets(setting_name));
        };
        if flags & PUEDE_PREGUNTAR == 0 {
            return Err(ErrorAgente::NoSecrets(setting_name));
        }
        let red = texto(&connection, "connection", "id")
            .or_else(|| texto(&connection, "802-11-wireless", "ssid"))
            .unwrap_or_default();
        let mensaje = if setting_name == "802-1x" {
            trf!(
                "La red «{}» pide la contraseña de tu cuenta para conectarse.",
                red
            )
        } else {
            trf!("La red «{}» pide su contraseña para conectarse.", red)
        };
        let usuario = texto(&connection, "802-1x", "identity");
        let pedido = PedidoClave {
            cookie: cookie(connection_path.as_str(), &setting_name),
            red: usuario.unwrap_or_else(|| red.clone()),
            mensaje,
            detalle: Some(tr!("NetworkManager la guarda en el perfil de la red").into()),
        };
        let (tx, rx) = async_channel::bounded(1);
        if self.al_hilo.send(AlHilo::Pedir(pedido, tx)).await.is_err() {
            return Err(ErrorAgente::NoSecrets(setting_name));
        }
        let valor = match rx.recv().await {
            Ok(Respuesta::Clave(v)) => v,
            Ok(Respuesta::NoPreguntar) => return Err(ErrorAgente::NoSecrets(setting_name)),
            _ => return Err(ErrorAgente::UserCanceled(setting_name)),
        };
        let mut grupo = HashMap::new();
        grupo.insert(
            campo.to_owned(),
            OwnedValue::try_from(Value::from(valor)).map_err(zbus::Error::from)?,
        );
        Ok(HashMap::from([(setting_name, grupo)]))
    }

    async fn cancel_get_secrets(&self, connection_path: OwnedObjectPath, setting_name: String) {
        let c = cookie(connection_path.as_str(), &setting_name);
        let _ = self.al_hilo.send(AlHilo::Cancelar(c)).await;
    }

    async fn save_secrets(&self, _connection: Settings, _connection_path: OwnedObjectPath) {}

    async fn delete_secrets(&self, _connection: Settings, _connection_path: OwnedObjectPath) {}
}

async fn registrar(conn: &zbus::Connection) {
    let r: zbus::Result<()> = async {
        zbus::Proxy::new(
            conn,
            NM,
            "/org/freedesktop/NetworkManager/AgentManager",
            "org.freedesktop.NetworkManager.AgentManager",
        )
        .await?
        .call("Register", &(IDENTIDAD,)) // no-tr
        .await
    }
    .await;
    match r {
        Ok(()) => eprintln!("morgan: red: agente de claves registrado"),
        Err(e) => eprintln!("morgan: red: no se registró el agente de claves: {e}"),
    }
}

pub fn arrancar(polkit: Polkit, probando: Rc<dyn Fn() -> bool>) {
    let (tx, rx) = async_channel::unbounded::<AlHilo>();
    glib::MainContext::default().spawn_local(async move {
        while let Ok(m) = rx.recv().await {
            match m {
                AlHilo::Cancelar(c) => polkit.cancelar_clave(&c),
                AlHilo::Pedir(_, r) if probando() => {
                    let _ = r.try_send(Respuesta::NoPreguntar);
                }
                AlHilo::Pedir(p, r) => {
                    let polkit = polkit.clone();
                    glib::MainContext::default().spawn_local(async move {
                        let v = match polkit.pedir_clave(p).await {
                            Some(c) => Respuesta::Clave(String::from_utf8_lossy(c.bytes()).into()),
                            None => Respuesta::Cancelada,
                        };
                        let _ = r.try_send(v);
                    });
                }
            }
        }
    });
    glib::MainContext::default().spawn_local(async move {
        let conn = match crate::sistema::bus().await {
            Ok(c) => c,
            Err(e) => return eprintln!("morgan: red: agente de claves: {e}"),
        };
        // Para probar en el anidado (`MORGAN_DEV`): también en su bus de sesión, que es privado;
        // en el del sistema solo NetworkManager puede llamar al agente.
        if std::env::var_os("MORGAN_DEV").is_some()
            && let Ok(s) = zbus::Connection::session().await
        {
            let _ = s
                .object_server()
                .at(
                    RUTA,
                    Agente {
                        al_hilo: tx.clone(),
                    },
                )
                .await;
            std::mem::forget(s);
        }
        if let Err(e) = conn.object_server().at(RUTA, Agente { al_hilo: tx }).await {
            return eprintln!("morgan: red: agente de claves: {e}");
        }
        registrar(&conn).await;
        if let Err(e) = seguir_a_nm(&conn).await {
            eprintln!("morgan: red: no se puede seguir a NetworkManager: {e}");
        }
    });
}

async fn seguir_a_nm(conn: &zbus::Connection) -> zbus::Result<()> {
    use futures_lite::StreamExt;
    let regla = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, NM)?
        .build();
    let mut senales = zbus::MessageStream::for_match_rule(regla, conn, Some(16)).await?;
    while let Some(Ok(m)) = senales.next().await {
        if let Ok((nombre, _, nuevo)) = m.body().deserialize::<(String, String, String)>()
            && nombre == NM
            && !nuevo.is_empty()
        {
            registrar(conn).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn que_clave_va_en_cada_setting() {
        assert_eq!(
            clave_de("802-11-wireless-security", Some("wpa-psk")),
            Some("psk")
        );
        assert_eq!(
            clave_de("802-11-wireless-security", Some("sae")),
            Some("psk")
        );
        assert_eq!(
            clave_de("802-11-wireless-security", Some("none")),
            Some("wep-key0")
        );
        assert_eq!(clave_de("802-11-wireless-security", Some("wpa-eap")), None);
        assert_eq!(clave_de("802-1x", None), Some("password"));
        assert_eq!(clave_de("vpn", None), None);
    }

    #[test]
    fn el_nombre_de_la_red_y_el_ssid_en_bytes() {
        let mut s: Settings = HashMap::new();
        let ssid = OwnedValue::try_from(Value::from(b"Casa".to_vec())).unwrap();
        s.insert(
            "802-11-wireless".into(),
            HashMap::from([("ssid".into(), ssid)]),
        );
        assert_eq!(
            texto(&s, "802-11-wireless", "ssid").as_deref(),
            Some("Casa")
        );
        assert_eq!(texto(&s, "connection", "id"), None);
    }
}
