use super::digest;
#[cfg(target_os = "macos")]
mod bonjour;
#[cfg(target_os = "macos")]
pub use bonjour::Advertisement;

#[cfg(not(target_os = "macos"))]
use super::{PORT, USE_HTTPS};
#[cfg(not(target_os = "macos"))]
use mdns_sd::{DaemonEvent, IfKind, ServiceDaemon, ServiceInfo};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, net::Ipv4Addr, path::Path};

pub const DEFAULT_NAME: &str = "token-tracker.local";

pub fn hostname(input: &str) -> anyhow::Result<String> {
    let name = input.trim().to_ascii_lowercase();
    if name.is_empty() {
        return Ok(DEFAULT_NAME.into());
    }
    let label = name.strip_suffix(".local").unwrap_or("");
    anyhow::ensure!(
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "Enter a single host name ending in .local"
    );
    Ok(name)
}

#[derive(Default, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub preferred: String,
    pub hostname: String,
    pub trusted: BTreeSet<String>,
}

impl Preferences {
    pub fn load(dir: &Path) -> anyhow::Result<Self> {
        match fs::read(dir.join("networks.json")) {
            Ok(bytes) => {
                let mut prefs: Self = serde_json::from_slice(&bytes)?;
                prefs.hostname = hostname(&prefs.hostname)?;
                Ok(prefs)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.persist(dir.join("networks.json"))?;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lan {
    pub interface: String,
    pub index: u32,
    pub ip: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub gateway: Ipv4Addr,
    pub id: String,
}

fn network_id(router: Ipv4Addr, mac: [u8; 6]) -> Option<String> {
    if mac == [0; 6] || mac[0] & 1 != 0 || router.is_unspecified() {
        return None;
    }
    Some(digest([router.octets().as_slice(), &mac].concat()))
}

// Use the router verified by macOS for each active IPv4 service. A route
// alone can lack its link-layer address, including on multihomed Macs.
#[cfg(target_os = "macos")]
fn routers() -> std::collections::HashMap<(String, Ipv4Addr), [u8; 6]> {
    use core_foundation::{
        base::{CFType, TCFType},
        dictionary::CFDictionary,
        string::CFString,
    };
    use system_configuration::dynamic_store::SCDynamicStoreBuilder;
    let Some(store) = SCDynamicStoreBuilder::new("Token Tracker").build() else {
        return Default::default();
    };
    let Some(keys) = store.get_keys("State:/Network/Service/.*/IPv4") else {
        return Default::default();
    };
    keys.iter()
        .filter_map(|key| {
            let dict = store
                .get(key.to_string().as_str())?
                .downcast::<CFDictionary>()?;
            let read = |key: &str| {
                let key = CFString::new(key);
                let value = dict.find(key.as_CFTypeRef())?;
                // SAFETY: dynamic store property lists contain retained CF objects.
                let value = unsafe { CFType::wrap_under_get_rule(*value) };
                Some(value.downcast::<CFString>()?.to_string())
            };
            let ip = read("ARPResolvedIPAddress")?.parse().ok()?;
            let mac = read("ARPResolvedHardwareAddress")?
                .parse::<netdev::MacAddr>()
                .ok()?;
            Some(((read("InterfaceName")?, ip), mac.octets()))
        })
        .collect()
}

pub async fn available() -> Vec<Lan> {
    tokio::task::spawn_blocking(|| {
        let mut lans = Vec::new();
        #[cfg(target_os = "macos")]
        let routers = routers();
        for nic in netdev::get_interfaces() {
            if !nic.is_up() || nic.is_loopback() || nic.is_tun() {
                continue;
            }
            let Some(gw) = nic.gateway else { continue };
            for addr in nic.ipv4 {
                if !addr.addr().is_private() || addr.prefix_len() < 8 {
                    continue;
                }
                let Some(&gateway) = gw.ipv4.iter().find(|ip| addr.contains(*ip)) else {
                    continue;
                };
                #[cfg(target_os = "macos")]
                let mac = routers
                    .get(&(nic.name.clone(), gateway))
                    .copied()
                    .unwrap_or_default();
                #[cfg(not(target_os = "macos"))]
                let mac = gw.mac_addr.octets();
                let Some(id) = network_id(gateway, mac) else {
                    continue;
                };
                lans.push(Lan {
                    index: nic.index,
                    interface: nic.friendly_name.as_ref().unwrap_or(&nic.name).clone(),
                    ip: addr.addr(),
                    mask: addr.netmask(),
                    gateway,
                    id,
                });
            }
        }
        // An IP shared by multiple adapters cannot safely identify a listener.
        let mut seen = BTreeSet::new();
        let duplicates: BTreeSet<_> = lans
            .iter()
            .filter_map(|l| (!seen.insert(l.ip)).then_some(l.ip))
            .collect();
        lans.retain(|l| !duplicates.contains(&l.ip));
        lans
    })
    .await
    .unwrap_or_default()
}

pub fn select<'a>(lans: &'a [Lan], trusted: &BTreeSet<String>, preferred: &str) -> Option<&'a Lan> {
    // Never silently substitute another adapter for an explicit selection.
    if let Some(selected) = lans.iter().find(|lan| lan.id == preferred) {
        return trusted.contains(&selected.id).then_some(selected);
    }
    lans.iter().find(|lan| trusted.contains(&lan.id))
}

#[cfg(not(target_os = "macos"))]
pub struct Advertisement {
    daemon: ServiceDaemon,
    service: String,
    events: mdns_sd::Receiver<DaemonEvent>,
}

#[cfg(not(target_os = "macos"))]
impl Advertisement {
    pub async fn publish(name: &str, ip: Ipv4Addr, _index: u32) -> anyhow::Result<Self> {
        let kind = if USE_HTTPS {
            "_https._tcp.local."
        } else {
            "_http._tcp.local."
        };
        let mut info = ServiceInfo::new(
            kind,
            name.trim_end_matches(".local"),
            &format!("{name}."),
            std::net::IpAddr::V4(ip),
            PORT,
            None,
        )?;
        info.set_interfaces(vec![IfKind::Addr(ip.into())]);
        let daemon = ServiceDaemon::new()?;
        let ad = Self {
            events: daemon.monitor()?,
            service: info.get_fullname().into(),
            daemon,
        };
        ad.daemon.disable_interface(IfKind::All)?;
        ad.daemon.enable_interface(IfKind::Addr(ip.into()))?;
        ad.daemon.register(info)?;
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while !ad.check()? {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            Ok::<_, anyhow::Error>(())
        })
        .await
        .map_err(|_| {
            anyhow::anyhow!(
                "No local name announcement. Check local network permissions and multicast."
            )
        })??;
        Ok(ad)
    }

    pub fn check(&self) -> anyhow::Result<bool> {
        let mut announced = false;
        loop {
            match self.events.try_recv() {
                Ok(DaemonEvent::NameChange(_)) => {
                    anyhow::bail!("Local name already in use. Choose another hostname.")
                }
                Ok(DaemonEvent::Error(e)) => {
                    anyhow::bail!("Could not advertise the local name: {e}")
                }
                Ok(DaemonEvent::Announce(_, _)) => announced = true,
                Ok(_) => (),
                Err(mdns_sd::TryRecvError::Empty) => return Ok(announced),
                Err(_) => anyhow::bail!("Local name service stopped"),
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl Drop for Advertisement {
    fn drop(&mut self) {
        let _ = self.daemon.unregister(&self.service);
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sharing_requires_explicit_opt_in_and_remembers_disable() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = Preferences::load(dir.path()).unwrap();
        assert!(prefs.trusted.is_empty());
        assert!(!prefs.enabled);
        fs::write(
            dir.path().join("networks.json"),
            br#"{"hostname":"studio.local","trusted":["home"]}"#,
        )
        .unwrap();
        prefs = Preferences::load(dir.path()).unwrap();
        assert!(!prefs.enabled);
        prefs.enabled = true;
        prefs.preferred = "home".into();
        prefs.hostname = "studio.local".into();
        prefs.trusted.insert("home".into());
        prefs.save(dir.path()).unwrap();
        let mut saved = Preferences::load(dir.path()).unwrap();
        assert!(saved.enabled);
        assert_eq!(saved.preferred, "home");
        assert_eq!(saved.hostname, "studio.local");
        assert!(saved.trusted.contains("home"));
        saved.enabled = false;
        saved.save(dir.path()).unwrap();
        assert!(!Preferences::load(dir.path()).unwrap().enabled);
        saved.trusted.clear();
        saved.save(dir.path()).unwrap();
        assert!(Preferences::load(dir.path()).unwrap().trusted.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires multicast support on loopback"]
    async fn local_announcement_resolves() {
        let name = format!("tt-test-{}.local", std::process::id());
        let ip = Ipv4Addr::LOCALHOST;
        let index = netdev::get_interfaces()
            .into_iter()
            .find(|nic| nic.ipv4.iter().any(|a| a.addr() == ip))
            .unwrap()
            .index;
        let ad = Advertisement::publish(&name, ip, index).await.unwrap();
        #[cfg(target_os = "macos")]
        {
            use std::net::ToSocketAddrs;
            assert!((name.as_str(), 8743)
                .to_socket_addrs()
                .unwrap()
                .any(|a| a.ip() == ip));
        }
        #[cfg(not(target_os = "macos"))]
        {
            let resolver = ServiceDaemon::new().unwrap();
            resolver.disable_interface(IfKind::All).unwrap();
            resolver.enable_interface(IfKind::Addr(ip.into())).unwrap();
            let events = resolver
                .resolve_hostname(&format!("{name}."), Some(3000))
                .unwrap();
            let mut resolved = false;
            while let Ok(event) = events.recv_timeout(std::time::Duration::from_secs(4)) {
                if let mdns_sd::HostnameResolutionEvent::AddressesFound(_, addresses) = event {
                    resolved = addresses.iter().any(|a| a.to_ip_addr() == ip);
                    break;
                }
            }
            let _ = resolver.shutdown();
            assert!(resolved);
        }
        drop(ad);
    }

    #[test]
    fn trust_follows_router_not_dhcp_or_subnet() {
        let gateway = Ipv4Addr::new(192, 168, 1, 1);
        let mut home = Lan {
            interface: "Wi-Fi".into(),
            index: 1,
            ip: Ipv4Addr::new(192, 168, 1, 4),
            mask: Ipv4Addr::new(255, 255, 255, 0),
            gateway,
            id: network_id(gateway, [2; 6]).unwrap(),
        };
        let mut work = home.clone();
        work.id = network_id(gateway, [4; 6]).unwrap();
        let mut trusted = BTreeSet::from([home.id.clone()]);
        assert!(select(std::slice::from_ref(&work), &trusted, &home.id).is_none());
        assert!(select(&[home.clone(), work.clone()], &trusted, &work.id).is_none());
        home.ip = Ipv4Addr::new(192, 168, 1, 10);
        assert_eq!(
            select(std::slice::from_ref(&home), &trusted, ""),
            Some(&home)
        );
        trusted.insert(work.id.clone());
        assert_eq!(
            select(std::slice::from_ref(&work), &trusted, &home.id),
            Some(&work)
        );
        assert!(select(&[], &trusted, "").is_none());
        assert!(network_id(gateway, [0; 6]).is_none());
        assert!(network_id(gateway, [255; 6]).is_none());
    }
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires an active private network with a known gateway"]
async fn detects_local_gateway() {
    assert!(!available().await.is_empty());
}
