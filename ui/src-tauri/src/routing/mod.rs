mod dns;
#[cfg(all(windows, test))]
#[allow(dead_code)]
#[path = "macos.rs"]
mod macos_compile;
#[cfg_attr(test, allow(dead_code))]
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg_attr(test, allow(dead_code))]
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
mod runtime;
use ipnet::IpNet;
use regex::RegexSet;
pub use runtime::Runtime;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, net::IpAddr, sync::LazyLock};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Original,
    Smart,
    ChinaDirect,
    IncludeOnly,
    Global,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Location {
    #[default]
    Auto,
    China,
    Overseas,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Policy {
    pub mode: Mode,
    pub location: Location,
    pub force_vpn: Vec<String>,
    pub force_direct: Vec<String>,
    pub vpn_dns: Vec<IpAddr>,
    pub region_url: String,
}

#[derive(Deserialize)]
struct Database {
    domain: HashSet<String>,
    full: HashSet<String>,
    regexp: Vec<String>,
    networks: Vec<IpNet>,
}
struct Rules {
    db: Database,
    regex: RegexSet,
}
static CHINA: LazyLock<Rules> = LazyLock::new(|| {
    let db: Database = serde_json::from_str(include_str!("../../../../resources/routing/cn.json"))
        .expect("Invalid packaged China rules");
    let regex = RegexSet::new(&db.regexp).expect("Invalid packaged domain pattern");
    Rules { db, regex }
});
fn suffixes(mut domain: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if domain.is_empty() {
            return None;
        }
        let current = domain;
        domain = current.split_once('.').map_or("", |(_, parent)| parent);
        Some(current)
    })
}
pub fn mainland(ip: IpAddr) -> bool {
    CHINA
        .db
        .networks
        .iter()
        .any(|network| network.contains(&ip))
}
fn mainland_domain(domain: &str) -> bool {
    CHINA.db.full.contains(domain)
        || suffixes(domain).any(|part| CHINA.db.domain.contains(part))
        || CHINA.regex.is_match(domain)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Exit {
    Vpn,
    Direct,
}
#[derive(Default)]
struct Targets {
    exact: HashSet<String>,
    suffix: HashSet<String>,
    networks: Vec<IpNet>,
}
impl Targets {
    fn parse(items: &[String]) -> Result<Self, String> {
        let mut result = Self::default();
        for item in items {
            let (kind, value) = item
                .split_once(',')
                .ok_or_else(|| format!("Invalid rule: {item}"))?;
            let value = value.trim().trim_end_matches('.').to_ascii_lowercase();
            if kind == "IP-CIDR" {
                let net: IpNet = value
                    .parse()
                    .map_err(|_| format!("Invalid network: {item}"))?;
                if net.addr() != net.network() || net.prefix_len() == 0 {
                    return Err(format!("Expected a network prefix: {item}"));
                }
                result.networks.push(net);
                continue;
            }
            if value.len() > 253
                || value.parse::<IpAddr>().is_ok()
                || value.split('.').any(|s| {
                    s.is_empty()
                        || s.len() > 63
                        || !s
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                })
            {
                return Err(format!("Invalid domain: {item}"));
            }
            match kind {
                "DOMAIN" => result.exact.insert(value),
                "DOMAIN-SUFFIX" => result.suffix.insert(value),
                _ => return Err(format!("Unknown rule: {item}")),
            };
        }
        Ok(result)
    }
    fn matches(&self, name: &str) -> bool {
        self.exact.contains(name) || suffixes(name).any(|d| self.suffix.contains(d))
    }
    fn contains(&self, ip: IpAddr) -> bool {
        self.networks.iter().any(|n| n.contains(&ip))
    }
}

pub struct Matcher {
    pub mode: Mode,
    vpn: Targets,
    direct: Targets,
}
impl Policy {
    pub fn validate(&self) -> Result<(), String> {
        if self.force_vpn.len() + self.force_direct.len() > 512
            || serde_json::to_vec(self).unwrap().len() > 32768
        {
            return Err("Routing policy exceeds 512 rules or 32 KiB".into());
        }
        if self.vpn_dns.len() > 8
            || self
                .vpn_dns
                .iter()
                .any(|v| v.is_unspecified() || v.is_loopback() || v.is_multicast())
        {
            return Err("Invalid enterprise gateway DNS address list".into());
        }
        if !self.region_url.is_empty()
            && (!self.region_url.starts_with("https://")
                || self.region_url.len() > 512
                || self.region_url.contains(['@', '#', ' ']))
        {
            return Err("Expected an HTTPS location service URL".into());
        }
        let vpn = Targets::parse(&self.force_vpn)?;
        let direct = Targets::parse(&self.force_direct)?;
        if vpn.networks.iter().any(|a| {
            direct
                .networks
                .iter()
                .any(|b| a.contains(&b.addr()) || b.contains(&a.addr()))
        }) {
            return Err("Conflicting enterprise gateway and direct network prefixes".into());
        }
        Ok(())
    }
    fn resolve(&self, detected: Option<IpAddr>) -> Result<Mode, String> {
        if self.mode != Mode::Smart {
            return Ok(self.mode);
        }
        Ok(match self.location {
            Location::China => Mode::ChinaDirect,
            Location::Overseas => Mode::IncludeOnly,
            Location::Auto => {
                match detected {
                    Some(ip) if mainland(ip) => Mode::ChinaDirect,
                    Some(_) => Mode::IncludeOnly,
                    None => return Err(
                        "Location detection failed. Select your location in Routing and try again."
                            .into(),
                    ),
                }
            }
        })
    }
    pub fn matcher(&self, detected: Option<IpAddr>) -> Result<Matcher, String> {
        self.validate()?;
        Ok(Matcher {
            mode: self.resolve(detected)?,
            vpn: Targets::parse(&self.force_vpn)?,
            direct: Targets::parse(&self.force_direct)?,
        })
    }
}
impl Matcher {
    pub fn domain(&self, name: &str) -> Option<Exit> {
        let name = name.trim_end_matches('.').to_ascii_lowercase();
        if self.mode == Mode::Original {
            return None;
        }
        if self.mode == Mode::Global || self.vpn.matches(&name) {
            return Some(Exit::Vpn);
        }
        if self.direct.matches(&name) || self.mode == Mode::IncludeOnly || mainland_domain(&name) {
            return Some(Exit::Direct);
        }
        Some(Exit::Vpn)
    }
    pub fn address(&self, ip: IpAddr) -> Option<Exit> {
        if self.mode == Mode::Original {
            return None;
        }
        if self.mode == Mode::Global || self.vpn.contains(ip) {
            return Some(Exit::Vpn);
        }
        if self.direct.contains(ip) || self.mode == Mode::IncludeOnly || mainland(ip) {
            return Some(Exit::Direct);
        }
        Some(Exit::Vpn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> Policy {
        Policy {
            mode: Mode::Smart,
            force_vpn: vec![
                "DOMAIN-SUFFIX,corp.cn".into(),
                "DOMAIN,api.example.com".into(),
                "IP-CIDR,10.0.0.0/8".into(),
            ],
            force_direct: vec!["DOMAIN-SUFFIX,example.com".into()],
            ..Default::default()
        }
    }
    #[test]
    fn region_and_priorities() {
        let p = policy();
        let cn = p.matcher(Some("1.2.4.1".parse().unwrap())).unwrap();
        assert_eq!(cn.mode, Mode::ChinaDirect);
        assert_eq!(cn.domain("a.BaiDu.COM."), Some(Exit::Direct));
        assert_eq!(cn.domain("example.cn"), Some(Exit::Direct));
        assert_eq!(cn.domain("x.corp.cn"), Some(Exit::Vpn));
        assert_eq!(cn.domain("api.example.com"), Some(Exit::Vpn));
        assert_eq!(cn.domain("notexample.com"), Some(Exit::Vpn));
        assert_eq!(cn.domain("sub.api.example.com"), Some(Exit::Direct));
        assert_eq!(
            cn.address("2001:250::1".parse().unwrap()),
            Some(Exit::Direct)
        );
        let abroad = p.matcher(Some("8.8.8.8".parse().unwrap())).unwrap();
        assert_eq!(abroad.domain("example.org"), Some(Exit::Direct));
        assert_eq!(abroad.domain("corp.cn"), Some(Exit::Vpn));
        assert_eq!(abroad.address("10.1.1.1".parse().unwrap()), Some(Exit::Vpn));
        assert!(p.matcher(None).is_err());
    }
    #[test]
    fn rejects_bad_rules() {
        for value in [
            "DOMAIN-SUFFIX,",
            "DOMAIN,*.cn",
            "IP-CIDR,0.0.0.0/0",
            "DOMAIN,foo\nbar",
            "IP-CIDR,192.168.0.1/24",
        ] {
            let mut p = policy();
            p.force_direct.push(value.into());
            assert!(p.validate().is_err());
        }
    }
}
