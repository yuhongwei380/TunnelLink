//! Loopback DNS. The session owns the listener and the routes, and joins
//! all outstanding requests before releasing the routing table.
use super::Exit;
use hickory_proto::{
    op::{Message, MessageType, OpCode, ResponseCode},
    rr::RData,
};
use std::{
    io::{self, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(2);
pub trait Resolver: Send {
    fn select(&mut self, name: &str) -> Option<(u64, Exit, Vec<SocketAddr>)>;
    fn apply(&mut self, generation: u64, exit: Exit, ips: &[(IpAddr, u32)]) -> bool;
}
type Shared<T> = Arc<Mutex<T>>;

fn read_frame(s: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut prefix = [0; 2];
    s.read_exact(&mut prefix)?;
    let mut data = vec![0; u16::from_be_bytes(prefix) as usize];
    s.read_exact(&mut data)?;
    Ok(data)
}
fn write_frame(s: &mut TcpStream, data: &[u8]) -> io::Result<()> {
    s.write_all(&(data.len() as u16).to_be_bytes())?;
    s.write_all(data)
}
fn exchange(server: SocketAddr, request: &[u8], tcp: bool) -> io::Result<Vec<u8>> {
    if tcp {
        let mut s = TcpStream::connect_timeout(&server, TIMEOUT)?;
        s.set_read_timeout(Some(TIMEOUT))?;
        s.set_write_timeout(Some(TIMEOUT))?;
        write_frame(&mut s, request)?;
        read_frame(&mut s)
    } else {
        let s = UdpSocket::bind(if server.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        })?;
        s.set_read_timeout(Some(TIMEOUT))?;
        s.connect(server)?;
        s.send(request)?;
        let mut buf = vec![0; 65535];
        let n = s.recv(&mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }
}
fn answer_ips(response: &Message) -> Vec<(IpAddr, u32)> {
    let mut allowed = vec![response.queries()[0].name()];
    for _ in 0..16 {
        let Some(next) = response.answers().iter().find_map(|r| {
            if let RData::CNAME(target) = r.data() {
                if allowed.contains(&r.name()) && !allowed.contains(&&target.0) {
                    return Some(&target.0);
                }
            }
            None
        }) else {
            break;
        };
        allowed.push(next);
    }
    response
        .answers()
        .iter()
        .filter(|r| allowed.contains(&r.name()))
        .filter_map(|r| Some((r.data().ip_addr()?, r.ttl())))
        .collect()
}
fn resolve<T: Resolver>(state: &Shared<T>, mut input: Vec<u8>, tcp: bool) -> Option<Vec<u8>> {
    let query = Message::from_vec(&input).ok()?;
    if query.message_type() != MessageType::Query
        || query.op_code() != OpCode::Query
        || query.queries().len() != 1
        || !query.answers().is_empty()
    {
        return None;
    }
    let question = &query.queries()[0];
    let error = || {
        let mut msg = Message::error_msg(query.id(), query.op_code(), ResponseCode::ServFail);
        msg.add_query(question.clone())
            .set_recursion_available(true)
            .set_recursion_desired(query.recursion_desired());
        msg.to_vec().ok()
    };
    let selected = state.lock().ok()?.select(&question.name().to_ascii());
    let Some((generation, exit, servers)) = selected else {
        return error();
    };
    let nonce = uuid::Uuid::new_v4();
    input[..2].copy_from_slice(&nonce.as_bytes()[..2]);
    for server in servers.iter().take(3) {
        let Ok(mut data) = exchange(*server, &input, tcp) else {
            continue;
        };
        let Ok(response) = Message::from_vec(&data) else {
            continue;
        };
        if response.message_type() != MessageType::Response
            || response.op_code() != OpCode::Query
            || response.queries() != query.queries()
            || data[..2] != input[..2]
            || response.response_code() == ResponseCode::ServFail
        {
            continue;
        }
        let targets = answer_ips(&response);
        if !state.lock().ok()?.apply(generation, exit, &targets) {
            return error();
        }
        data[..2].copy_from_slice(&query.id().to_be_bytes());
        return Some(data);
    }
    error()
}

pub struct Server {
    stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
}
impl Server {
    pub fn bind_loopback<T: Resolver + 'static>(
        state: Shared<T>,
        port: u16,
    ) -> io::Result<(Self, SocketAddr)> {
        // Windows can bind other addresses in 127/8 without adding interface aliases.
        // Only publish a candidate once both UDP and TCP have been acquired.
        let last = if cfg!(windows) { 4 } else { 1 };
        for host in 1..=last {
            let addr = SocketAddr::from(([127, 0, 0, host], port));
            match Self::bind(state.clone(), addr) {
                Ok(server) => return Ok((server, addr)),
                Err(e)
                    if host < last
                        && matches!(
                            e.kind(),
                            io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
                        ) =>
                {
                    continue
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    pub fn bind<T: Resolver + 'static>(state: Shared<T>, addr: SocketAddr) -> io::Result<Self> {
        let udp = Arc::new(UdpSocket::bind(addr)?);
        let tcp = TcpListener::bind(addr)?;
        udp.set_nonblocking(true)?;
        tcp.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let listener = thread::Builder::new()
            .name("split-dns".into())
            .spawn(move || {
                let mut workers: Vec<JoinHandle<()>> = Vec::new();
                let mut buf = [0; 8192];
                while !done.load(Ordering::Relaxed) {
                    workers.retain(|w| !w.is_finished());
                    if workers.len() < 32 {
                        if let Ok((mut s, peer)) = tcp.accept() {
                            if !peer.ip().is_loopback() {
                                continue;
                            }
                            let state = state.clone();
                            workers.push(thread::spawn(move || {
                                let _ = s.set_nonblocking(false);
                                let _ = s.set_read_timeout(Some(TIMEOUT));
                                let _ = s.set_write_timeout(Some(TIMEOUT));
                                if let Ok(request) = read_frame(&mut s) {
                                    if let Some(reply) = resolve(&state, request, true) {
                                        let _ = write_frame(&mut s, &reply);
                                    }
                                }
                            }));
                            continue;
                        }
                        if let Ok((n, peer)) = udp.recv_from(&mut buf) {
                            if !peer.ip().is_loopback() || n == buf.len() {
                                continue;
                            }
                            let state = state.clone();
                            let socket = udp.clone();
                            let input = buf[..n].to_vec();
                            workers.push(thread::spawn(move || {
                                if let Some(reply) = resolve(&state, input, false) {
                                    let _ = socket.send_to(&reply, peer);
                                }
                            }));
                            continue;
                        }
                    }
                    thread::sleep(Duration::from_millis(4));
                }
                for task in workers {
                    let _ = task.join();
                }
            })?;
        Ok(Self {
            stop,
            listener: Some(listener),
        })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.listener.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::{
        op::Query,
        rr::{rdata::A, Name, Record, RecordType},
    };
    struct Mock(SocketAddr, bool);
    impl Resolver for Mock {
        fn select(&mut self, name: &str) -> Option<(u64, Exit, Vec<SocketAddr>)> {
            (name == "corp.test.").then(|| (1, Exit::Vpn, vec![self.0]))
        }
        fn apply(&mut self, g: u64, e: Exit, ips: &[(IpAddr, u32)]) -> bool {
            assert_eq!((g, e), (1, Exit::Vpn));
            assert_eq!(ips, &[("10.1.2.3".parse().unwrap(), 60)]);
            self.1 = true;
            true
        }
    }
    #[cfg(windows)]
    #[test]
    fn loopback_fallback_reserves_both_protocols_and_releases_failed_candidates() {
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let first = tcp.local_addr().unwrap();
        let port = first.port();
        let second = SocketAddr::from(([127, 0, 0, 2], port));
        let _occupied = UdpSocket::bind(second).unwrap();
        let state = Arc::new(Mutex::new(Mock(first, false)));
        let (server, chosen) = Server::bind_loopback(state, port).unwrap();
        assert_eq!(chosen, SocketAddr::from(([127, 0, 0, 3], port)));
        assert!(UdpSocket::bind(first).is_ok());
        assert!(UdpSocket::bind(chosen).is_err());
        assert!(TcpListener::bind(chosen).is_err());
        drop(server);
        assert!(UdpSocket::bind(chosen).is_ok());
        assert!(TcpListener::bind(chosen).is_ok());
    }

    #[test]
    fn loopback_dns_forwards_and_routes_only_related_answers() {
        let upstream = UdpSocket::bind("127.0.0.1:0").unwrap();
        upstream.set_read_timeout(Some(TIMEOUT)).unwrap();
        let state = Arc::new(Mutex::new(Mock(upstream.local_addr().unwrap(), false)));
        let addr = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let _server = Server::bind(state.clone(), addr).unwrap();
        let task = thread::spawn(move || {
            let mut buf = [0; 512];
            let (n, peer) = upstream.recv_from(&mut buf).unwrap();
            let mut answer = Message::from_vec(&buf[..n]).unwrap();
            answer.set_message_type(MessageType::Response);
            for name in ["corp.test.", "unrelated.test."] {
                answer.add_answer(Record::from_rdata(
                    Name::from_ascii(name).unwrap(),
                    60,
                    RData::A(A::new(10, 1, 2, 3)),
                ));
            }
            upstream.send_to(&answer.to_vec().unwrap(), peer).unwrap();
        });
        let mut query = Message::new();
        query.set_id(7).add_query(Query::query(
            Name::from_ascii("corp.test.").unwrap(),
            RecordType::A,
        ));
        let response = exchange(addr, &query.to_vec().unwrap(), false).unwrap();
        assert_eq!(Message::from_vec(&response).unwrap().id(), 7);
        assert!(state.lock().unwrap().1);
        task.join().unwrap();
        query.queries_mut()[0].set_name(Name::from_ascii("unknown.test.").unwrap());
        let response = exchange(addr, &query.to_vec().unwrap(), true).unwrap();
        assert_eq!(
            Message::from_vec(&response).unwrap().response_code(),
            ResponseCode::ServFail
        );
    }
}
