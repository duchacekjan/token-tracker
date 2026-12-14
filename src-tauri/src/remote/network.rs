use super::digest;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, net::Ipv4Addr, path::Path};

#[derive(Default, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub preferred: String,
    pub trusted: BTreeSet<String>,
}

impl Preferences {
    pub fn load(dir: &Path) -> anyhow::Result<Self> {
        match fs::read(dir.join("networks.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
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
        assert!(prefs.trusted.contains("home"));
        prefs.save(dir.path()).unwrap();
        let mut saved = Preferences::load(dir.path()).unwrap();
        assert!(saved.enabled);
        assert!(serde_json::to_value(&saved)
            .unwrap()
            .get("hostname")
            .is_none());
        assert_eq!(saved.preferred, "home");
        assert!(saved.trusted.contains("home"));
        saved.enabled = false;
        saved.save(dir.path()).unwrap();
        assert!(!Preferences::load(dir.path()).unwrap().enabled);
        saved.trusted.clear();
        saved.save(dir.path()).unwrap();
        assert!(Preferences::load(dir.path()).unwrap().trusted.is_empty());
    }

    #[test]
    fn trust_follows_router_not_dhcp_or_subnet() {
        let gateway = Ipv4Addr::new(192, 168, 1, 1);
        let mut home = Lan {
            interface: "Wi-Fi".into(),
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
