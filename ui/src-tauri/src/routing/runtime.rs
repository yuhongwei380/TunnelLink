#[cfg(not(test))]
use super::platform::{Path, Route};
use super::{
    dns::{Resolver, Server},
    Exit, Location, Matcher, Mode, Policy, CHINA,
};
use ipnet::IpNet;
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
#[cfg(test)]
use tests::{Path, Route};

fn detect(url: &str) -> Option<IpAddr> {
    if url.is_empty() {
        return None;
    }
    // Use the same explicitly enabled ring provider as the profile importer.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(4)))
        .max_redirects(0)
        .build()
        .into();
    let mut res = agent.get(url).call().ok()?;
    if res.status() != 200 {
        return None;
    }
    let text = res
        .body_mut()
        .with_config()
        .limit(128)
        .read_to_string()
        .ok()?;
    let ip: IpAddr = text.trim().parse().ok()?;
    let local = match ip {
        IpAddr::V4(v) => {
            v.is_private() || v.is_link_local() || v.is_broadcast() || v.is_documentation()
        }
        IpAddr::V6(v) => v.is_unique_local() || v.is_unicast_link_local(),
    };
    (!local && !ip.is_loopback() && !ip.is_multicast() && !ip.is_unspecified()).then_some(ip)
}

type Paths = [Option<Path>; 2];
fn family(ip: IpAddr) -> usize {
    usize::from(ip.is_ipv6())
}
struct Lease {
    exit: Exit,
    expires: Instant,
    _owned: Option<Route>,
}
struct Table {
    matcher: Matcher,
    local: Paths,
    vpn: Paths,
    dns: [Vec<SocketAddr>; 2],
    domains: Vec<String>,
    remote: Option<IpAddr>,
    routes: Vec<Route>,
    protected: Vec<IpNet>,
    hosts: HashMap<IpAddr, Lease>,
    generation: u64,
    ready: bool,
}
impl Table {
    fn clear(&mut self) {
        self.generation += 1;
        self.ready = false;
        self.hosts.clear();
        self.routes.clear();
        self.vpn = [None, None];
        self.dns[0].clear();
        self.domains.clear();
    }
    fn path(&self, exit: Exit, ip: IpAddr) -> Result<&Path, String> {
        let interface = if exit == Exit::Vpn {
            &self.vpn
        } else {
            &self.local
        };
        interface[family(ip)]
            .as_ref()
            .ok_or_else(|| format!("No {exit:?} interface for address family"))
    }
    fn install(&mut self, exit: Exit, net: IpNet) -> Result<(), String> {
        let path = self.path(exit, net.network())?;
        if let Some(route) = path.add(net)? {
            self.routes.push(route);
        }
        Ok(())
    }
    fn ensure(&mut self, exit: Exit, ip: IpAddr, ttl: u32) -> Result<(), String> {
        if ip.is_unspecified() || ip.is_multicast() || ip.is_loopback() || Some(ip) == self.remote {
            return Ok(());
        }
        let expires = Instant::now() + Duration::from_secs(ttl.clamp(5, 86400).into());
        if self
            .hosts
            .get(&ip)
            .is_some_and(|v| v.expires <= Instant::now())
        {
            self.hosts.remove(&ip);
        }
        if let Some(lease) = self.hosts.get_mut(&ip) {
            if lease.exit == exit || lease.exit == Exit::Vpn {
                let index = family(ip);
                let paths = if lease.exit == Exit::Vpn {
                    &self.vpn
                } else {
                    &self.local
                };
                if !paths[index].as_ref().is_some_and(|path| path.active(ip)) {
                    return Err("Network path changed during the gateway connection".into());
                }
                lease.expires = lease.expires.max(expires);
                return Ok(());
            }
            self.hosts.remove(&ip);
        }
        if self.hosts.len() >= 16384 {
            return Err("DNS route capacity reached".into());
        }
        let path = self.path(exit, ip)?;
        let route = if path.active(ip) {
            None
        } else {
            path.add(IpNet::from(ip))?
        };
        if !path.active(ip) {
            return Err("Cannot enforce the selected network path".into());
        }
        self.hosts.insert(
            ip,
            Lease {
                exit,
                expires,
                _owned: route,
            },
        );
        Ok(())
    }
    // false means no routes have been installed yet. Only retry while waiting
    // for a tunnel address, never replay route creation during verification.
    fn prepare(&mut self, network: &str, dns: Vec<SocketAddr>) -> Result<bool, String> {
        self.clear();
        let mut fields = network.split(',');
        let mut ip = || {
            fields
                .next()
                .and_then(|v| v.parse::<IpAddr>().ok())
                .filter(|v| !v.is_unspecified())
        };
        for f in 0..2 {
            let addr = ip();
            let gw = ip();
            if let Some(addr) = addr.filter(|v| family(*v) == f) {
                let Some(path) = Path::vpn(addr, gw.filter(|v| family(*v) == f)) else {
                    return Ok(false);
                };
                if self.local[f].as_ref().is_some_and(|p| p.same(&path)) {
                    return Err("Enterprise gateway and local interfaces overlap".into());
                }
                self.vpn[f] = Some(path);
            }
        }
        self.remote = ip();
        self.domains = fields
            .map(|s| s.trim_matches('.').to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if self.vpn.iter().all(Option::is_none) {
            return Err("Missing enterprise gateway address".into());
        }
        self.dns[0] = dns
            .into_iter()
            .filter(|v| !v.ip().is_loopback() && self.vpn[family(v.ip())].is_some())
            .collect();
        if self.dns[0].is_empty()
            && (self.matcher.mode != Mode::IncludeOnly
                || !self.matcher.vpn.exact.is_empty()
                || !self.matcher.vpn.suffix.is_empty()
                || !self.domains.is_empty())
        {
            return Err("Enterprise gateway DNS is required for this routing policy. Configure enterprise gateway DNS or use the original profile.".into());
        }
        if self.matcher.mode != Mode::Global {
            for net in self.matcher.direct.networks.clone() {
                if self
                    .protected
                    .iter()
                    .any(|vpn| net.contains(&vpn.addr()) || vpn.contains(&net.addr()))
                {
                    return Err(format!(
                        "Direct prefix {net} conflicts with an enterprise gateway route"
                    ));
                }
                self.install(Exit::Direct, net)?;
            }
        }
        for net in self.matcher.vpn.networks.clone() {
            self.install(Exit::Vpn, net)?;
        }
        if self.matcher.mode != Mode::Global
            && self.dns[0]
                .iter()
                .any(|v| self.dns[1].iter().any(|d| d.ip() == v.ip()))
        {
            return Err(
                "Local and enterprise gateway DNS addresses overlap. Choose a distinct upstream."
                    .into(),
            );
        }
        for (i, exit) in [(0, Exit::Vpn), (1, Exit::Direct)] {
            if i == 1 && self.matcher.mode == Mode::Global {
                continue;
            }
            for server in self.dns[i].clone() {
                if Some(server.ip()) == self.remote {
                    return Err("DNS server conflicts with enterprise gateway transport".into());
                }
                if !self.path(exit, server.ip())?.active(server.ip()) {
                    self.install(exit, server.ip().into())?;
                }
            }
        }
        Ok(true)
    }

    fn pending_dns(&self) -> Result<Option<(Exit, IpAddr)>, String> {
        for (index, exit) in [(0, Exit::Vpn), (1, Exit::Direct)] {
            if exit == Exit::Direct && self.matcher.mode == Mode::Global {
                continue;
            }
            for server in &self.dns[index] {
                if !self.path(exit, server.ip())?.active(server.ip()) {
                    return Ok(Some((exit, server.ip())));
                }
            }
        }
        Ok(None)
    }
}
impl Resolver for Table {
    fn select(&mut self, name: &str) -> Option<(u64, Exit, Vec<SocketAddr>)> {
        if !self.ready {
            return None;
        }
        let normalized = name.trim_end_matches('.').to_ascii_lowercase();
        let exit = if self
            .domains
            .iter()
            .any(|d| super::suffixes(&normalized).any(|s| s == d))
            || (!normalized.contains('.') && !self.dns[0].is_empty())
        {
            Exit::Vpn
        } else {
            self.matcher.domain(name)?
        };
        let servers = self.dns[usize::from(exit == Exit::Direct)]
            .iter()
            .filter(|s| self.path(exit, s.ip()).is_ok_and(|p| p.active(s.ip())))
            .copied()
            .collect();
        Some((self.generation, exit, servers))
    }
    fn apply(&mut self, generation: u64, exit: Exit, ips: &[(IpAddr, u32)]) -> bool {
        if !self.ready || self.generation != generation {
            return false;
        }
        for &(ip, ttl) in ips {
            if self.dns.iter().flatten().any(|s| s.ip() == ip) {
                continue;
            }
            let reserved = match ip {
                IpAddr::V4(v) => v.is_private() || v.is_link_local() || v.is_broadcast(),
                IpAddr::V6(v) => v.is_unique_local() || v.is_unicast_link_local(),
            };
            let selected = if self.matcher.vpn.contains(ip)
                || self.protected.iter().any(|prefix| prefix.contains(&ip))
            {
                Exit::Vpn
            } else {
                exit
            };
            if selected == Exit::Direct && reserved {
                continue;
            }
            if self.ensure(selected, ip, ttl).is_err() {
                return false;
            }
        }
        true
    }
}

pub struct Runtime {
    _server: Server,
    table: Arc<Mutex<Table>>,
    input: File,
    buffer: Vec<u8>,
    network: Option<String>,
    prefixes: Vec<IpNet>,
    servers: Option<Vec<SocketAddr>>,
    manual: Vec<SocketAddr>,
    session: String,
    last_cleanup: Instant,
    #[cfg(all(windows, not(test)))]
    last_renewal: Instant,
    next_prefix: usize,
    activation_deadline: Option<Instant>,
}
impl Drop for Runtime {
    fn drop(&mut self) {
        // Invalidate outstanding DNS replies before releasing the listeners.
        if let Ok(mut table) = self.table.lock() {
            table.clear();
        }
    }
}
impl Runtime {
    pub fn start(
        policy: &Policy,
        session: &str,
        input: File,
        cmd: &mut std::process::Command,
    ) -> Result<Option<Self>, String> {
        cmd.env_remove("TUNNEL_LINK_ROUTING_V2")
            .env_remove("TUNNEL_LINK_RESOLVER");
        let detected = if policy.mode == Mode::Smart && policy.location == Location::Auto {
            detect(&policy.region_url)
        } else {
            None
        };
        let matcher = policy.matcher(detected)?;
        let mode = match matcher.mode {
            Mode::Original => return Ok(None),
            Mode::IncludeOnly => "include-only",
            Mode::ChinaDirect => "china-direct",
            Mode::Global => "global",
            Mode::Smart => unreachable!(),
        };
        let local = [Path::local(false), Path::local(true)];
        let mut direct = vec![];
        if matcher.mode != Mode::Global {
            for path in local.iter().flatten() {
                for addr in path.dns()? {
                    let server = SocketAddr::new(addr, 53);
                    if !addr.is_loopback()
                        && !addr.is_unspecified()
                        && !addr.is_multicast()
                        && local[family(addr)].is_some()
                        && !direct.contains(&server)
                    {
                        direct.push(server)
                    }
                }
                if !direct.is_empty() {
                    break;
                }
            }
            if direct.is_empty() {
                return Err("No usable local DNS server on the default interface".into());
            }
        }
        let table = Arc::new(Mutex::new(Table {
            matcher,
            local,
            vpn: [None, None],
            dns: [vec![], direct],
            domains: vec![],
            remote: None,
            routes: vec![],
            protected: vec![],
            hosts: HashMap::new(),
            generation: 0,
            ready: false,
        }));
        let (server, address) =
            Server::bind_loopback(table.clone(), if cfg!(test) { 0 } else { 53 }).map_err(|e| {
                format!(
                "Cannot start split DNS. Check local DNS software using UDP or TCP port 53. {e}"
            )
            })?;
        cmd.env("TUNNEL_LINK_RESOLVER", address.ip().to_string());
        cmd.env("TUNNEL_LINK_ROUTING_V2", mode);
        Ok(Some(Self {
            _server: server,
            table,
            input,
            buffer: vec![],
            network: None,
            servers: None,
            prefixes: vec![],
            manual: policy
                .vpn_dns
                .iter()
                .map(|v| SocketAddr::new(*v, 53))
                .collect(),
            session: session.into(),
            last_cleanup: Instant::now(),
            #[cfg(all(windows, not(test)))]
            last_renewal: Instant::now(),
            next_prefix: 0,
            activation_deadline: None,
        }))
    }
    pub fn mode(&self) -> Mode {
        self.table.lock().unwrap().matcher.mode
    }
    pub fn poll(&mut self) -> Result<bool, String> {
        let mut activated = false;
        let mut bytes = [0; 65536];
        let n = self.input.read(&mut bytes).map_err(|e| e.to_string())?;
        self.buffer.extend_from_slice(&bytes[..n]);
        while let Some(end) = self.buffer.iter().position(|&b| b == b'\n') {
            let raw: Vec<u8> = self.buffer.drain(..=end).collect();
            let line = String::from_utf8_lossy(&raw);
            let line = line.trim();
            if let Some(payload) = line.strip_prefix(&format!("TL-DNS/1 {} ", self.session)) {
                self.servers = crate::vpn::dns_endpoints(payload).map(|v| {
                    v.iter()
                        .filter_map(|s| {
                            s.parse()
                                .ok()
                                .or_else(|| Some(SocketAddr::new(s.parse().ok()?, 53)))
                        })
                        .collect()
                });
            } else if let Some(payload) =
                line.strip_prefix(&format!("TL-PREFIX/2 {} ", self.session))
            {
                let prefix = payload
                    .parse::<IpNet>()
                    .map_err(|_| "Invalid enterprise gateway prefix report")?
                    .trunc();
                if !self.prefixes.contains(&prefix) {
                    self.prefixes.push(prefix)
                }
            } else if let Some(payload) = line.strip_prefix(&format!("TL-NET/2 {} ", self.session))
            {
                self.network = Some(payload.into());
            } else if line.contains("EVENT: RECONNECTING") || line.contains("EVENT: DISCONNECTED") {
                self.activation_deadline = None;
                self.table.lock().unwrap().clear();
                self.network = None;
                self.prefixes.clear();
                self.servers = None;
            } else if crate::vpn::connected(line) && self.activation_deadline.is_none() {
                let mut table = self.table.lock().unwrap();
                if table.ready {
                    continue;
                }
                self.activation_deadline = Some(Instant::now() + Duration::from_secs(8));
                self.next_prefix = 0;
                table.protected = std::mem::take(&mut self.prefixes);
                if self.network.is_none() {
                    return Err("Missing split routing engine report".into());
                }
            }
        }
        if self.buffer.len() > 65536 {
            self.buffer.clear()
        }
        let mut table = self.table.lock().unwrap();
        // Poll without sleeping under the resolver lock so cancellation and
        // reconnect events still take effect while Windows converges.
        if let Some(deadline) = self.activation_deadline {
            if let Some(network) = self.network.as_deref() {
                let dns = if self.manual.is_empty() {
                    self.servers
                        .as_ref()
                        .ok_or("Missing enterprise gateway DNS report")?
                } else {
                    &self.manual
                };
                if !table.prepare(network, dns.clone())? {
                    if Instant::now() >= deadline {
                        return Err(
                            "Enterprise gateway adapter did not become ready within 8 seconds."
                                .into(),
                        );
                    }
                    return Ok(false);
                }
                self.network = None;
                self.servers = None;
            }
            if let Some((exit, ip)) = table.pending_dns()? {
                table.ready = false;
                if Instant::now() < deadline {
                    return Ok(false);
                }
                let message = match exit {
                    Exit::Vpn => "Enterprise gateway DNS route is not using the tunnel.",
                    Exit::Direct => "Local DNS route is not using the local network.",
                };
                #[cfg(all(windows, not(test)))]
                return Err(format!(
                    "{message} ({})",
                    table.path(exit, ip)?.diagnostic(ip)
                ));
                #[cfg(any(not(windows), test))]
                {
                    let _ = ip;
                    return Err(message.into());
                }
            }
            table.ready = true;
            self.activation_deadline = None;
            activated = true;
        }
        if self.last_cleanup.elapsed() > Duration::from_secs(1) {
            table
                .hosts
                .retain(|_, lease| lease.expires > Instant::now());
            self.last_cleanup = Instant::now();
        }
        #[cfg(all(windows, not(test)))]
        if table.ready && self.last_renewal.elapsed() >= Duration::from_secs(120) {
            for route in table.routes.iter().chain(
                table
                    .hosts
                    .values()
                    .filter_map(|lease| lease._owned.as_ref()),
            ) {
                route.renew()?;
            }
            self.last_renewal = Instant::now();
        }
        // Install direct-IP prefixes in batches. DNS answers are routed synchronously.
        if table.ready && table.matcher.mode == Mode::ChinaDirect {
            let limit = if cfg!(windows) { 256 } else { 4 };
            for net in CHINA.db.networks.iter().skip(self.next_prefix).take(limit) {
                self.next_prefix += 1;
                if table.local[family(net.addr())].is_none()
                    || table
                        .protected
                        .iter()
                        .any(|v| v.contains(&net.addr()) || net.contains(&v.addr()))
                    || table.dns[0].iter().any(|server| net.contains(&server.ip()))
                    || table
                        .hosts
                        .iter()
                        .any(|(ip, lease)| lease.exit == Exit::Vpn && net.contains(ip))
                    || table
                        .matcher
                        .vpn
                        .networks
                        .iter()
                        .any(|v| v.contains(&net.addr()) || net.contains(&v.addr()))
                {
                    continue;
                }
                if let Some(vpn) = &table.vpn[family(net.addr())] {
                    if vpn.active(net.network()) {
                        table.install(Exit::Direct, *net)?;
                    }
                }
            }
        }
        Ok(activated)
    }
}

#[cfg(test)]
mod tests;
