use ipnet::IpNet;
use std::{net::IpAddr, process::Command};
#[derive(Clone)]
pub struct Path {
    interface: String,
    gateway: Option<String>,
}
fn lookup(target: &str, v6: bool) -> Option<Path> {
    let out = Command::new("/sbin/route")
        .args(["-n", "get", if v6 { "-inet6" } else { "-inet" }, target])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let field = |key: &str| {
        text.lines()
            .find_map(|s| s.trim().strip_prefix(key))
            .map(|s| s.trim().to_owned())
    };
    let interface = field("interface:")?;
    if !interface.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let gateway =
        field("gateway:").filter(|v| v.split('%').next().unwrap_or("").parse::<IpAddr>().is_ok());
    Some(Path { interface, gateway })
}
impl Path {
    pub fn local(v6: bool) -> Option<Self> {
        lookup("default", v6)
    }
    pub fn vpn(ip: IpAddr, gw: Option<IpAddr>) -> Option<Self> {
        let out = Command::new("/sbin/ifconfig").arg("-a").output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        let mut current = "";
        for line in text.lines() {
            if !line.starts_with(char::is_whitespace) {
                current = line.split(':').next()?;
            }
            if current.starts_with("utun")
                && current.bytes().all(|b| b.is_ascii_alphanumeric())
                && line
                    .split_whitespace()
                    .nth(1)
                    .and_then(|v| v.parse::<IpAddr>().ok())
                    == Some(ip)
            {
                return Some(Self {
                    interface: current.into(),
                    gateway: gw.map(|v| v.to_string()),
                });
            }
        }
        None
    }
    pub fn same(&self, other: &Self) -> bool {
        self.interface == other.interface
    }
    pub fn dns(&self) -> Result<Vec<IpAddr>, String> {
        let out = Command::new("/usr/sbin/scutil")
            .arg("--dns")
            .output()
            .map_err(|e| e.to_string())?;
        let s = String::from_utf8_lossy(&out.stdout);
        for block in s.split("resolver #").skip(1) {
            if block.contains("if_index") && !block.contains(&format!("({})", self.interface)) {
                continue;
            }
            let ips: Vec<IpAddr> = block
                .lines()
                .filter(|l| l.trim().starts_with("nameserver["))
                .filter_map(|l| l.split_whitespace().last()?.parse().ok())
                .collect();
            if !ips.is_empty() {
                return Ok(ips);
            }
        }
        Err("Cannot read local DNS servers".into())
    }
    pub fn active(&self, ip: IpAddr) -> bool {
        lookup(&ip.to_string(), ip.is_ipv6()).is_some_and(|p| self.same(&p))
    }
    fn change(&self, action: &str, net: IpNet) -> bool {
        let mut cmd = Command::new("/sbin/route");
        cmd.args([
            "-n",
            action,
            if net.addr().is_ipv6() {
                "-inet6"
            } else {
                "-inet"
            },
            "-net",
            &net.to_string(),
        ]);
        if let Some(gateway) = &self.gateway {
            cmd.arg(gateway);
        } else {
            cmd.args(["-interface", &self.interface]);
        }
        cmd.output().is_ok_and(|r| r.status.success())
    }
    pub fn add(&self, net: IpNet) -> Result<Option<Route>, String> {
        if self.change("add", net) {
            Ok(Some(Route(self.clone(), net)))
        } else if self.active(net.network()) {
            Ok(None)
        } else {
            Err(format!("Cannot install {net}"))
        }
    }
}
pub struct Route(Path, IpNet);
impl Drop for Route {
    fn drop(&mut self) {
        self.0.change("delete", self.1);
    }
}
