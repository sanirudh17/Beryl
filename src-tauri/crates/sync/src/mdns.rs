// SPDX-License-Identifier: AGPL-3.0-only
//! LAN room advertisement and discovery via mDNS (`mdns-sd`, BUILD §9, D-060).
//!
//! Service type: `_beryl-room._tcp.local.`.
//! Only public metadata (`room`, `project`, `host`, port) is advertised — the 256-bit room key
//! is NEVER broadcast over mDNS and lives strictly in the invite link's `#key=` fragment.

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::{Deserialize, Serialize};
use specta::Type;

pub const SERVICE_TYPE: &str = "_beryl-room._tcp.local.";

/// A Beryl room discovered on the local network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LanRoomAdvert {
    pub room_id: String,
    pub project_name: String,
    pub host_name: String,
    pub addr: String,
}

/// Active mDNS advertisement; unregisters cleanly when dropped.
pub struct MdnsAdvertiser {
    daemon: ServiceDaemon,
    fullname: String,
}

impl MdnsAdvertiser {
    pub fn start(
        room_id: &str,
        project_name: &str,
        host_name: &str,
        port: u16,
    ) -> Result<Self, String> {
        let daemon = ServiceDaemon::new().map_err(|e| format!("mdns daemon: {e}"))?;
        let instance = format!("beryl-{room_id}");
        let host_label = format!("beryl-{room_id}.local.");
        let mut props = HashMap::new();
        props.insert("room".to_owned(), room_id.to_owned());
        props.insert("project".to_owned(), project_name.chars().take(64).collect());
        props.insert("host".to_owned(), host_name.chars().take(48).collect());

        let ip = local_lan_ip().unwrap_or_else(|| "127.0.0.1".parse().expect("loopback"));
        let info = ServiceInfo::new(
            SERVICE_TYPE,
            &instance,
            &host_label,
            ip,
            port,
            Some(props),
        )
        .map_err(|e| format!("mdns service info: {e}"))?;
        let fullname = info.get_fullname().to_owned();
        daemon
            .register(info)
            .map_err(|e| format!("mdns register: {e}"))?;
        Ok(Self { daemon, fullname })
    }
}

impl Drop for MdnsAdvertiser {
    fn drop(&mut self) {
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}

/// Discovers Beryl rooms currently advertised on the LAN within `timeout`.
pub fn discover_lan_rooms(timeout: Duration) -> Result<Vec<LanRoomAdvert>, String> {
    let daemon = ServiceDaemon::new().map_err(|e| format!("mdns daemon: {e}"))?;
    let rx = daemon
        .browse(SERVICE_TYPE)
        .map_err(|e| format!("mdns browse: {e}"))?;
    let deadline = Instant::now() + timeout;
    let mut found: HashMap<String, LanRoomAdvert> = HashMap::new();

    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left.min(Duration::from_millis(120))) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let Some(room_id) = info.get_property_val_str("room").map(str::to_owned) else {
                    continue;
                };
                let project_name = info
                    .get_property_val_str("project")
                    .unwrap_or("Untitled")
                    .to_owned();
                let host_name = info
                    .get_property_val_str("host")
                    .unwrap_or("Host")
                    .to_owned();
                let ip = info
                    .get_addresses_v4()
                    .into_iter()
                    .next()
                    .map(IpAddr::V4)
                    .or_else(|| info.get_addresses().iter().next().map(|s| s.to_ip_addr()));
                let Some(ip) = ip else { continue };
                let addr = format!("{ip}:{}", info.get_port());
                found.insert(
                    room_id.clone(),
                    LanRoomAdvert {
                        room_id,
                        project_name,
                        host_name,
                        addr,
                    },
                );
            }
            Ok(_) => {}
            Err(_) => {}
        }
    }

    let _ = daemon.stop_browse(SERVICE_TYPE);
    let _ = daemon.shutdown();
    let mut list: Vec<LanRoomAdvert> = found.into_values().collect();
    list.sort_by(|a, b| a.room_id.cmp(&b.room_id));
    Ok(list)
}

/// Best-effort local non-loopback IPv4 address for LAN invite links (falls back to 127.0.0.1).
pub fn local_lan_ip() -> Option<IpAddr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_unspecified() { None } else { Some(ip) }
}
