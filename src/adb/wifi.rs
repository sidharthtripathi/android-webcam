use crate::adb::{self, ADB};
use crate::process;
use std::net::SocketAddr;
use std::thread;
use std::time::{Duration, Instant};

const CONNECT: &str = "_adb-tls-connect._tcp";
const PAIR: &str = "_adb-tls-pairing._tcp";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Connected(String),
    Address(SocketAddr),
}

#[derive(PartialEq, Eq)]
pub struct Phone {
    pub label: String,
    pub target: Target,
    pub address: Option<SocketAddr>,
}

#[derive(Default)]
pub struct Discovery {
    pub phones: Vec<Phone>,
    pub pairing: Vec<SocketAddr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pair,
    Connect,
}

#[derive(Debug, PartialEq, Eq)]
struct Service {
    name: String,
    kind: Kind,
    address: SocketAddr,
}

impl Service {
    fn serial(&self) -> String {
        format!("{}.{CONNECT}", self.name)
    }
}

pub fn address(value: &str) -> Result<SocketAddr, String> {
    value
        .trim()
        .parse::<SocketAddr>()
        .ok()
        .filter(|address| {
            address.port() != 0
                && !address.ip().is_loopback()
                && !address.ip().is_unspecified()
                && !address.ip().is_multicast()
        })
        .ok_or_else(|| {
            "Enter the IP address and port shown on your phone, such as 192.168.1.20:37123.".into()
        })
}

fn kind(value: &str) -> Option<Kind> {
    match value.trim_end_matches('.') {
        PAIR => Some(Kind::Pair),
        CONNECT => Some(Kind::Connect),
        _ => None,
    }
}

fn adb_services(output: &str) -> impl Iterator<Item = Service> + '_ {
    output.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let name = fields.next()?.to_owned();
        let kind = kind(fields.next()?)?;
        let address = address(fields.next()?).ok()?;
        Some(Service {
            name,
            kind,
            address,
        })
    })
}

fn avahi_services(output: &str) -> impl Iterator<Item = Service> + '_ {
    output.lines().filter_map(|line| {
        let mut fields = line.split(';');
        if fields.next()? != "=" {
            return None;
        }
        let name = fields.nth(2)?.to_owned();
        let kind = kind(fields.next()?)?;
        let ip = fields.nth(2)?.parse().ok()?;
        let port = fields.next()?.parse().ok()?;
        let address = address(&SocketAddr::new(ip, port).to_string()).ok()?;
        Some(Service {
            name,
            kind,
            address,
        })
    })
}

fn services() -> Vec<Service> {
    let mut services = Vec::new();
    if let Ok(output) = process::run(ADB, &["mdns", "services"], 3) {
        if output.code == 0 && !output.truncated {
            services.extend(adb_services(&output.stdout).take(64));
        }
    }
    // Some distributions build ADB without its mDNS backend. Reuse Avahi when
    // installed, and keep the manual addresses available even without either.
    if std::path::Path::new("/usr/bin/avahi-browse").is_file() {
        for (service, kind) in [(CONNECT, Kind::Connect), (PAIR, Kind::Pair)] {
            if !services.iter().any(|entry| entry.kind == kind) {
                if let Ok(output) =
                    process::run("/usr/bin/avahi-browse", &["-t", "-r", "-p", service], 3)
                {
                    if output.code == 0 && !output.truncated {
                        services.extend(avahi_services(&output.stdout).take(32));
                    }
                }
            }
        }
    }
    services.sort_by_key(|service| (service.address.is_ipv6(), service.address));
    services.dedup_by_key(|service| (service.address, service.kind));
    services
}

fn summarize(services: &[Service], mut connected: Vec<(String, Option<String>)>) -> Discovery {
    let mut result = Discovery::default();
    for service in services {
        if service.kind == Kind::Pair {
            result.pairing.push(service.address);
            continue;
        }
        let serial = service.serial();
        let matches_service = |(id, _): &(String, Option<String>)| {
            id == &serial || id.parse::<SocketAddr>().ok() == Some(service.address)
        };
        if let Some(pos) = connected.iter().position(matches_service) {
            let (id, model) = connected.remove(pos);
            // ADB can report this phone twice, once under the advertised
            // service name and once under the address used for a manual connect.
            connected.retain(|entry| !matches_service(entry));
            result.phones.push(Phone {
                label: format!(
                    "{} · {} · connected",
                    model.as_deref().unwrap_or("Android phone"),
                    service.address.ip()
                ),
                target: Target::Connected(id),
                address: Some(service.address),
            });
        } else {
            result.phones.push(Phone {
                label: format!("Android phone · {}", service.address.ip()),
                target: Target::Address(service.address),
                address: Some(service.address),
            });
        }
    }
    for (serial, model) in connected {
        let address = serial.parse::<SocketAddr>().ok();
        if address.is_none() && !serial.ends_with(&format!(".{CONNECT}")) {
            continue;
        }
        let model = model.as_deref().unwrap_or("Android phone");
        let label = match address {
            Some(endpoint) => format!("{model} · {endpoint} · connected"),
            None => format!("{model} · connected"),
        };
        result.phones.push(Phone {
            label,
            target: Target::Connected(serial),
            address,
        });
    }
    result
        .phones
        .sort_by_key(|phone| matches!(phone.target, Target::Address(_)));
    result
}

pub fn discover() -> Discovery {
    let connected = adb::authorized_network_devices().unwrap_or_default();
    summarize(&services(), connected)
}

pub fn pair(endpoint: SocketAddr, code: &str) -> Result<(), String> {
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Enter the six-digit pairing code shown on your phone.".into());
    }
    let mut input = [b'\n'; 7];
    input[..6].copy_from_slice(code.as_bytes());
    let result = process::run_with_input(ADB, &["pair", &endpoint.to_string()], 10, Some(&input))
        .map_err(|_| "Cannot run Android Debug Bridge (ADB).")?;
    input.fill(0);
    if result.code != 0 || result.truncated || !result.stdout.contains("Successfully paired") {
        return Err(
            "Pairing failed. Keep the pairing screen open and try the current six-digit code."
                .into(),
        );
    }
    Ok(())
}

pub fn connect(target: &Target) -> Result<String, String> {
    let endpoint = match target {
        Target::Connected(serial) => {
            adb::selected(serial)
                .map_err(|_| "The phone disconnected. Refresh the Wi-Fi list and try again.")?;
            return Ok(serial.to_owned());
        }
        Target::Address(endpoint) => endpoint,
    };
    let address = endpoint.to_string();
    let result = process::run(ADB, &["connect", &address], 6)
        .map_err(|_| "Cannot run Android Debug Bridge (ADB).")?;
    if result.truncated {
        return Err("ADB returned an incomplete connection reply.".into());
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if adb::selected(&address).is_ok() {
            return Ok(address);
        }
        if result.code != 0 || Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(150));
    }
    Err("Could not connect. Pair the phone first, then use the address on the main Wireless debugging screen.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_tls_discovery_and_keeps_the_two_ports_separate() {
        let output = "List of discovered mdns services\nold _adb._tcp 192.168.1.2:5555\nphone _adb-tls-connect._tcp. 192.168.1.2:37123\nphone _adb-tls-pairing._tcp 192.168.1.2:38124\n";
        let entries = adb_services(output).collect::<Vec<_>>();
        let view = summarize(&entries, Vec::new());
        assert_eq!(view.phones.len(), 1);
        assert_eq!(
            view.phones[0].target,
            Target::Address(address("192.168.1.2:37123").unwrap())
        );
        assert_eq!(view.pairing, vec![address("192.168.1.2:38124").unwrap()]);
    }

    #[test]
    fn resolves_avahi_and_combines_duplicate_authorized_transports() {
        let entries = avahi_services(
            "=;wlan0;IPv4;phone;_adb-tls-connect._tcp;local;phone.local;192.168.1.2;37123;",
        )
        .collect::<Vec<_>>();
        let view = summarize(
            &entries,
            vec![
                ("phone._adb-tls-connect._tcp".into(), Some("Pixel".into())),
                ("192.168.1.2:37123".into(), Some("Pixel".into())),
            ],
        );
        assert_eq!(view.phones.len(), 1);
        assert_eq!(
            view.phones[0].target,
            Target::Connected("phone._adb-tls-connect._tcp".into())
        );
    }

    #[test]
    fn keeps_authorized_manual_transports_without_mdns() {
        let view = summarize(
            &[],
            vec![
                ("192.168.1.20:37123".into(), Some("Pixel 8".into())),
                ("[fd00::22]:39123".into(), None),
            ],
        );
        assert_eq!(view.phones.len(), 2);
        assert_eq!(
            view.phones[0].target,
            Target::Connected("192.168.1.20:37123".into())
        );
        assert_eq!(
            view.phones[0].address,
            Some("192.168.1.20:37123".parse().unwrap())
        );
        assert!(view.phones[0].label.contains("Pixel 8"));
        assert_eq!(
            view.phones[1].target,
            Target::Connected("[fd00::22]:39123".into())
        );
        assert_eq!(
            view.phones[1].address,
            Some("[fd00::22]:39123".parse().unwrap())
        );
        assert!(view.phones[1].label.contains("Android phone"));
    }

    #[test]
    fn pairing_advertisement_keeps_manual_connection_separate() {
        let services = adb_services("phone _adb-tls-pairing._tcp 192.168.1.20:38124")
            .collect::<Vec<_>>();
        let view = summarize(&services, vec![("192.168.1.20:37123".into(), None)]);
        assert_eq!(view.pairing, vec!["192.168.1.20:38124".parse().unwrap()]);
        assert_eq!(view.phones.len(), 1);
        assert_eq!(
            view.phones[0].target,
            Target::Connected("192.168.1.20:37123".into())
        );
    }

    #[test]
    fn keeps_authorized_service_name_without_mdns() {
        let serial = "phone._adb-tls-connect._tcp";
        let view = summarize(&[], vec![(serial.into(), Some("Pixel 8".into()))]);
        assert_eq!(view.phones.len(), 1);
        assert_eq!(view.phones[0].target, Target::Connected(serial.into()));
        assert_eq!(view.phones[0].address, None);
    }

    #[test]
    fn deduplicates_an_authorized_ipv6_endpoint_with_a_different_spelling() {
        let services = adb_services("desk _adb-tls-connect._tcp [fd00::22]:39123")
            .collect::<Vec<_>>();
        let serial = "[fd00:0:0:0:0:0:0:22]:39123";
        let view = summarize(&services, vec![(serial.into(), Some("Pixel 8".into()))]);
        assert_eq!(view.phones.len(), 1);
        assert_eq!(view.phones[0].target, Target::Connected(serial.into()));
        assert_eq!(
            view.phones[0].address,
            Some("[fd00::22]:39123".parse().unwrap())
        );
    }

    #[test]
    fn accepts_numeric_manual_endpoints_with_explicit_ports() {
        assert!(address(" 192.168.1.20:39123 ").is_ok());
        assert!(address("[fd00::22]:39123").is_ok());
        for value in ["192.168.1.20", "127.0.0.1:5555", "192.168.1.20:0", "-s a"] {
            assert!(address(value).is_err());
        }
    }
}
