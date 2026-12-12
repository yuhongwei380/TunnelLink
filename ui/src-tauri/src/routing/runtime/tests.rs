//! All route mutations in tests are scoped to a thread-local routing table.
use super::*;
use std::cell::RefCell;

thread_local! {static INSTALLED:RefCell<HashMap<IpNet,bool>>=RefCell::default();}
thread_local! {
    static VPN_TENTATIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DELAYED_DNS: std::cell::Cell<Option<IpAddr>> = const { std::cell::Cell::new(None) };
}
impl Table {
    fn activate(&mut self, network: &str, dns: Vec<SocketAddr>) -> Result<(), String> {
        assert!(self.prepare(network, dns)?);
        self.ready = self.pending_dns()?.is_none();
        Ok(())
    }
}
pub(super) struct Path(bool);
pub(super) struct Route(IpNet);
impl Drop for Route {
    fn drop(&mut self) {
        INSTALLED.with_borrow_mut(|routes| routes.remove(&self.0));
    }
}
impl Path {
    pub(super) fn local(_: bool) -> Option<Self> {
        Some(Self(false))
    }
    pub(super) fn vpn(_: IpAddr, _: Option<IpAddr>) -> Option<Self> {
        (!VPN_TENTATIVE.get()).then_some(Self(true))
    }
    pub(super) fn same(&self, other: &Self) -> bool {
        self.0 == other.0
    }
    pub(super) fn dns(&self) -> Result<Vec<IpAddr>, String> {
        Ok(vec!["192.168.1.1".parse().unwrap()])
    }
    pub(super) fn active(&self, ip: IpAddr) -> bool {
        if DELAYED_DNS.get() == Some(ip) {
            return false;
        }
        INSTALLED.with_borrow(|routes| {
            routes
                .iter()
                .filter(|(net, _)| net.contains(&ip))
                .max_by_key(|(net, _)| net.prefix_len())
                .is_some_and(|(_, vpn)| *vpn)
        }) == self.0
    }
    pub(super) fn add(&self, net: IpNet) -> Result<Option<Route>, String> {
        INSTALLED.with_borrow_mut(|routes| {
            if routes.contains_key(&net) {
                return Err("duplicate route".into());
            }
            routes.insert(net, self.0);
            Ok(Some(Route(net)))
        })
    }
}
fn table(mode: Mode) -> Table {
    let policy = Policy {
        mode,
        force_vpn: vec!["DOMAIN-SUFFIX,corp.cn".into(), "IP-CIDR,10.1.0.0/16".into()],
        ..Default::default()
    };
    Table {
        matcher: policy.matcher(None).unwrap(),
        local: [Path::local(false), Path::local(true)],
        vpn: [None, None],
        dns: [vec![], vec!["192.168.1.1:53".parse().unwrap()]],
        domains: vec![],
        remote: None,
        routes: vec![],
        protected: vec!["198.18.0.0/16".parse().unwrap()],
        hosts: HashMap::new(),
        generation: 0,
        ready: false,
    }
}
const NETWORK: &str = "10.8.0.2,10.8.0.1,,,192.0.2.1,internal.test";
#[test]
fn split_dns_priorities_and_reconnect_cleanup() {
    for mode in [Mode::ChinaDirect, Mode::IncludeOnly] {
        let mut t = table(mode);
        let server = "192.168.7.2:53".parse().unwrap();
        t.activate(NETWORK, vec![server]).unwrap();
        let (generation, exit, servers) = t.select("git.corp.cn.").unwrap();
        assert_eq!(exit, Exit::Vpn);
        assert_eq!(servers, [server]);
        assert_eq!(t.select("test.internal.test.").unwrap().1, Exit::Vpn);
        assert_eq!(t.select("www.baidu.com.").unwrap().1, Exit::Direct);
        assert_eq!(
            t.select("www.example.org.").unwrap().1,
            if mode == Mode::ChinaDirect {
                Exit::Vpn
            } else {
                Exit::Direct
            }
        );
        let protected = [("198.18.1.2".parse().unwrap(), 10)];
        assert!(t.apply(generation, Exit::Direct, &protected));
        assert!(t.vpn[0].as_ref().unwrap().active(protected[0].0));
        let entries = [("198.51.100.2".parse().unwrap(), 10)];
        assert!(t.apply(generation, Exit::Direct, &entries));
        assert!(t.apply(generation, Exit::Vpn, &entries));
        assert!(t.apply(generation, Exit::Direct, &entries));
        assert!(t.vpn[0].as_ref().unwrap().active(entries[0].0));
        t.clear();
        assert!(t.select("git.corp.cn").is_none());
        assert!(!t.apply(generation, exit, &entries));
        INSTALLED.with_borrow(|r| assert!(r.is_empty()));
    }
}
#[test]
fn missing_enterprise_dns_is_not_sent_to_local_servers() {
    let mut t = table(Mode::ChinaDirect);
    assert!(t.activate(NETWORK, vec![]).is_err());
    assert!(t.select("corp.cn").is_none());
    let mut t = table(Mode::IncludeOnly);
    t.matcher = Policy {
        mode: Mode::IncludeOnly,
        ..Default::default()
    }
    .matcher(None)
    .unwrap();
    t.activate("10.9.0.2,10.9.0.1,,,192.0.2.2", vec![]).unwrap();
    assert_eq!(t.select("www.example.org").unwrap().1, Exit::Direct);
}
#[test]
fn overlapping_dns_is_rejected_and_rolls_back_owned_routes() {
    let mut t = table(Mode::IncludeOnly);
    assert!(t
        .activate(NETWORK, vec!["192.168.1.1:53".parse().unwrap()])
        .is_err());
    drop(t);
    INSTALLED.with_borrow(|r| assert!(r.is_empty()));
}
#[test]
fn smart_without_location_cannot_fall_back_to_full_tunnel() {
    let policy = Policy {
        mode: Mode::Smart,
        ..Default::default()
    };
    let mut cmd = std::process::Command::new("never-run");
    let result = Runtime::start(&policy, "mock", tempfile::tempfile().unwrap(), &mut cmd);
    assert!(matches!(result,Err(message) if message.contains("Location detection failed")));
}

#[test]
fn baidu_uses_local_dns_and_direct_route_with_mainland_smart_routing() {
    let mut t = table(Mode::ChinaDirect);
    let policy = Policy {
        mode: Mode::Smart,
        location: Location::China,
        ..Default::default()
    };
    t.matcher = policy.matcher(None).unwrap();
    let vpn = "192.168.7.2:53".parse().unwrap();
    // Model OpenVPN's redirect-gateway def1 before the split resolver installs routes.
    let tunnel = Path(true);
    let _low = tunnel.add("0.0.0.0/1".parse().unwrap()).unwrap();
    let _high = tunnel.add("128.0.0.0/1".parse().unwrap()).unwrap();
    t.activate(NETWORK, vec![vpn]).unwrap();
    let (generation, exit, servers) = t.select("baidu.com.").unwrap();
    assert_eq!(servers, ["192.168.1.1:53".parse::<SocketAddr>().unwrap()]);
    assert_eq!(exit, Exit::Direct);
    let ip = "111.63.65.247".parse().unwrap();
    assert!(tunnel.active(ip));
    assert_eq!(t.matcher.address(ip), Some(Exit::Direct));
    assert!(t.apply(generation, exit, &[(ip, 60)]));
    assert!(t.local[0].as_ref().unwrap().active(ip));
    assert_eq!(t.select("example.org.").unwrap().2, [vpn]);
    t.clear();
    assert!(tunnel.active(ip));
}

#[test]
fn original_profile_does_not_start_a_resolver() {
    let mut cmd = std::process::Command::new("never-run");
    let rt = Runtime::start(
        &Policy::default(),
        "mock",
        tempfile::tempfile().unwrap(),
        &mut cmd,
    )
    .unwrap();
    assert!(rt.is_none());
}

#[test]
fn engine_frames_are_session_bound_and_reconnect_discards_old_dns() {
    use std::io::Write;
    let mut stream = tempfile::NamedTempFile::new().unwrap();
    let mut cmd = std::process::Command::new("never-run");
    let policy = Policy {
        mode: Mode::IncludeOnly,
        ..Default::default()
    };
    let mut rt = Runtime::start(&policy, "test", stream.reopen().unwrap(), &mut cmd)
        .unwrap()
        .unwrap();
    writeln!(stream,"TL-PREFIX/2 test 192.168.16.0/24\nTL-DNS/1 test [\"192.168.7.2\"]\nTL-DNS/1 wrong [\"192.168.1.1\"]\nTL-NET/2 test {NETWORK}").unwrap();
    assert!(!rt.poll().unwrap());
    assert!(!rt.table.lock().unwrap().ready);
    writeln!(stream, "EVENT: CONNECTED demo").unwrap();
    assert!(rt.poll().unwrap());
    {
        let t = rt.table.lock().unwrap();
        assert_eq!(t.dns[0], ["192.168.7.2:53".parse::<SocketAddr>().unwrap()]);
        assert!(t.protected[0].contains(&"192.168.16.8".parse::<IpAddr>().unwrap()));
    }
    writeln!(stream,"EVENT: RECONNECTING\nTL-DNS/1 test []\nTL-NET/2 test 10.8.0.3,10.8.0.1,,,192.0.2.2\nEVENT: CONNECTED demo").unwrap();
    assert!(rt.poll().unwrap());
    let t = rt.table.lock().unwrap();
    assert!(t.dns[0].is_empty());
    assert!(t.protected.is_empty());
}

fn pending_session() -> (tempfile::NamedTempFile, Runtime) {
    use std::io::Write;
    let mut stream = tempfile::NamedTempFile::new().unwrap();
    let policy = Policy {
        mode: Mode::IncludeOnly,
        ..Default::default()
    };
    let rt = Runtime::start(
        &policy,
        "test",
        stream.reopen().unwrap(),
        &mut std::process::Command::new("never-run"),
    )
    .unwrap()
    .unwrap();
    writeln!(
        stream,
        "TL-DNS/1 test [\"192.168.7.2\"]\nTL-NET/2 test {NETWORK}\nEVENT: CONNECTED demo"
    )
    .unwrap();
    (stream, rt)
}

#[test]
fn waits_for_address_and_dns_before_signalling_once() {
    use std::io::Write;
    let (mut stream, mut rt) = pending_session();
    VPN_TENTATIVE.set(true);
    assert!(!rt.poll().unwrap());
    INSTALLED.with_borrow(|r| assert!(r.is_empty()));
    VPN_TENTATIVE.set(false);
    DELAYED_DNS.set(Some("192.168.7.2".parse().unwrap()));
    assert!(!rt.poll().unwrap());
    assert!(rt.table.lock().unwrap().select("baidu.com").is_none());
    assert!(!rt.poll().unwrap());
    DELAYED_DNS.set(None);
    assert!(rt.poll().unwrap());
    assert!(rt.table.lock().unwrap().ready);
    writeln!(stream, "EVENT: CONNECTED demo").unwrap();
    assert!(!rt.poll().unwrap());
}

#[test]
fn dns_timeout_identifies_exit_and_rolls_back() {
    for (ip, reason) in [
        ("192.168.7.2", "Enterprise gateway DNS route"),
        ("192.168.1.1", "Local DNS route"),
    ] {
        let (_stream, mut rt) = pending_session();
        DELAYED_DNS.set(Some(ip.parse().unwrap()));
        assert!(!rt.poll().unwrap());
        rt.activation_deadline = Some(Instant::now());
        assert!(rt.poll().unwrap_err().contains(reason));
        assert!(!rt.table.lock().unwrap().ready);
        DELAYED_DNS.set(None);
        drop(rt);
        INSTALLED.with_borrow(|r| assert!(r.is_empty()));
    }
}

#[test]
fn reconnect_cancels_pending_activation() {
    use std::io::Write;
    let (mut stream, mut rt) = pending_session();
    DELAYED_DNS.set(Some("192.168.7.2".parse().unwrap()));
    assert!(!rt.poll().unwrap());
    writeln!(stream, "EVENT: RECONNECTING").unwrap();
    DELAYED_DNS.set(None);
    assert!(!rt.poll().unwrap());
    assert!(rt.activation_deadline.is_none());
    INSTALLED.with_borrow(|r| assert!(r.is_empty()));
    assert!(!rt.table.lock().unwrap().ready);
}
