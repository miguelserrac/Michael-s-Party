//! Móviles como mandos: servidor web local, protocolo y sincronización con el juego.

mod menu;
pub mod protocol;
mod server;
mod sync;

use std::net::IpAddr;

use bevy::prelude::*;
use crossbeam_channel::Receiver;

pub use server::NetEvent;
pub use protocol::{BoardMap, BoardPlayer, BoardState, Button, Haptic, KindInfo, PhoneView};
pub use sync::{AvatarChanged, BoardFeed, Buzz, Emote, PhoneViews, host};

pub const DEFAULT_PORT: u16 = 7878;

/// Direcciones por las que se puede entrar desde la red local.
#[derive(Resource, Clone, Debug, Default)]
pub struct NetInfo {
    pub ips: Vec<IpAddr>,
    pub selected: usize,
    /// `None` si el servidor no pudo arrancar.
    pub port: Option<u16>,
}

impl NetInfo {
    pub fn url(&self) -> Option<String> {
        let ip = self.ips.get(self.selected % self.ips.len().max(1))?;
        Some(format!("http://{ip}:{}", self.port?))
    }
}

#[derive(Resource)]
pub struct Inbox(pub Receiver<NetEvent>);

pub struct NetworkPlugin;

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        let (tx, rx) = crossbeam_channel::unbounded();
        let port = match server::start(DEFAULT_PORT, tx) {
            Ok(p) => {
                info!("Servidor de mandos en el puerto {p}");
                Some(p)
            }
            Err(e) => {
                error!("No se pudo iniciar el servidor de mandos: {e}");
                None
            }
        };
        let info = NetInfo { ips: lan_ips(), selected: 0, port };
        info!("Conexión para móviles: {:?} (todas: {:?})", info.url(), info.ips);
        app.insert_resource(info).insert_resource(Inbox(rx));
        sync::plugin(app);
    }
}

/// IPv4 de la red local, primero la de la ruta por defecto y al final las de
/// adaptadores virtuales (VirtualBox, WSL, VPN…), que rara vez sirven.
fn lan_ips() -> Vec<IpAddr> {
    let main = local_ip_address::local_ip().ok();
    let mut ips: Vec<(u8, IpAddr)> = local_ip_address::list_afinet_netifas()
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, ip)| match ip {
            IpAddr::V4(v) => !v.is_loopback() && !v.is_link_local() && !v.is_unspecified(),
            IpAddr::V6(_) => false,
        })
        .map(|(name, ip)| (rank_interface(&name, Some(ip) == main), ip))
        .collect();
    ips.sort_by_key(|(r, _)| *r);
    let mut ips: Vec<IpAddr> = ips.into_iter().map(|(_, ip)| ip).collect();
    ips.dedup();
    if ips.is_empty() {
        ips.push(main.unwrap_or(IpAddr::from([127, 0, 0, 1])));
    }
    ips
}

fn rank_interface(name: &str, is_default: bool) -> u8 {
    let n = name.to_lowercase();
    let virtual_ = ["virtual", "vethernet", "vmware", "docker", "wsl", "tap", "tun", "vpn", "hamachi", "tailscale", "br-"]
        .iter()
        .any(|k| n.contains(k));
    match (is_default, virtual_) {
        (true, false) => 0,
        (false, false) => 1,
        (true, true) => 2,
        (false, true) => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_uses_selected_address() {
        let mut n = NetInfo {
            ips: vec![[192, 168, 1, 20].into(), [10, 0, 0, 5].into()],
            selected: 0,
            port: Some(7878),
        };
        assert_eq!(n.url().unwrap(), "http://192.168.1.20:7878");
        n.selected = 3;
        assert_eq!(n.url().unwrap(), "http://10.0.0.5:7878");
        n.port = None;
        assert_eq!(n.url(), None);
        assert_eq!(NetInfo::default().url(), None);
    }

    #[test]
    fn real_adapters_go_before_virtual_ones() {
        assert!(rank_interface("Wi-Fi", false) < rank_interface("vEthernet (WSL)", true));
        assert!(!lan_ips().is_empty());
    }
}
