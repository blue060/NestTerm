use super::*;
use std::{
    net::{Shutdown, TcpListener},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};
#[derive(Clone, serde::Deserialize)]
pub struct Jump {
    pub profile: Box<Profile>,
    pub stored: bool,
}
type Stop = Arc<AtomicBool>;
pub type Forwards = Mutex<HashMap<String, Stop>>;

// Separate bounded buffers preserve partial writes in both directions.
#[derive(Default)]
struct Pipe {
    data: Vec<u8>,
    pos: usize,
    end: usize,
    eof: bool,
}
impl Pipe {
    fn pump(&mut self, src: &mut impl Read, dst: &mut impl Write) -> std::io::Result<bool> {
        if self.eof {
            return Ok(false);
        }
        if self.pos == self.end {
            if self.data.is_empty() {
                self.data.resize(32768, 0)
            }
            match src.read(&mut self.data) {
                Ok(0) => {
                    self.eof = true;
                    return Ok(true);
                }
                Ok(n) => {
                    self.end = n;
                    self.pos = 0
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        match dst.write(&self.data[self.pos..self.end]) {
            Ok(0) => Err(ErrorKind::WriteZero.into()),
            Ok(n) => {
                self.pos += n;
                Ok(true)
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(false),
            Err(e) => Err(e),
        }
    }
}
fn relay(
    mut tcp: TcpStream,
    s: ssh2::Session,
    mut channel: ssh2::Channel,
    stop: Stop,
) -> Result<()> {
    tcp.set_nonblocking(true).map_err(err)?;
    s.set_blocking(false);
    let (mut up, mut down) = (Pipe::default(), Pipe::default());
    let (mut sent, mut shut) = (false, false);
    let mut idle = 1;
    let mut last = std::time::Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let a = up.pump(&mut tcp, &mut channel).map_err(err)?;
        if up.eof && !sent {
            match channel.send_eof() {
                Ok(()) => sent = true,
                Err(e) if e.code() == ssh2::ErrorCode::Session(-37) => {}
                Err(e) => return Err(err(e)),
            }
        }
        let b = down.pump(&mut channel, &mut tcp).map_err(err)?;
        if down.eof && !shut {
            let _ = tcp.shutdown(Shutdown::Write);
            shut = true
        }
        if sent && shut || ((sent || shut) && last.elapsed() > Duration::from_secs(60)) {
            break;
        }
        if a || b {
            last = std::time::Instant::now();
            idle = 1
        } else {
            thread::sleep(Duration::from_millis(idle));
            idle = (idle * 2).min(16)
        }
    }
    Ok(())
}
pub fn routed(
    host: String,
    port: u16,
    jump: Option<&Jump>,
    proxy: Option<&Proxy>,
) -> Result<(ssh2::Session, String)> {
    if let Some(proxy) = proxy {
        if jump.is_some() {
            return Err("代理与跳板机只能选择一个".into());
        }
        return negotiate(tunnel(proxy, &host, port)?);
    }
    let Some(j) = jump else {
        return handshake(host, port);
    };
    let mut chain = jump;
    let mut seen = std::collections::HashSet::new();
    while let Some(hop) = chain {
        if hop.profile.pin.is_empty() || !seen.insert(hop.profile.id.as_str()) || seen.len() > 5 {
            return Err("跳板机未验证、重复或超过五跳".into());
        }
        chain = hop.profile.jump.as_ref()
    }
    let s = j
        .profile
        .reconnect(j.stored)
        .map_err(|e| format!("跳板机认证失败 {e}"))?;
    let ch = s
        .channel_direct_tcpip(&host, port, None)
        .map_err(|e| format!("跳板机无法连接目标 {e}"))?;
    // libssh2 requires a socket descriptor. Only accept our own locally created peer.
    let l = TcpListener::bind(("127.0.0.1", 0)).map_err(err)?;
    let client = TcpStream::connect(l.local_addr().map_err(err)?).map_err(err)?;
    let (peer, addr) = l.accept().map_err(err)?;
    if addr != client.local_addr().map_err(err)? {
        return Err("本地桥接失败".into());
    }
    drop(l);
    thread::Builder::new()
        .spawn(move || {
            let _ = relay(peer, s, ch, Stop::default());
        })
        .map_err(err)?;
    negotiate(client)
}
fn socks_target(tcp: &mut TcpStream) -> Result<(String, u16)> {
    tcp.set_read_timeout(Some(Duration::from_secs(6)))
        .map_err(err)?;
    tcp.set_write_timeout(Some(Duration::from_secs(6)))
        .map_err(err)?;
    let mut header = [0; 2];
    tcp.read_exact(&mut header).map_err(err)?;
    if header[0] != 5 {
        return Err("仅支持 SOCKS5".into());
    }
    let mut methods = vec![0; header[1] as usize];
    tcp.read_exact(&mut methods).map_err(err)?;
    if !methods.contains(&0) {
        let _ = tcp.write_all(&[5, 255]);
        return Err("不支持此认证方式".into());
    }
    tcp.write_all(&[5, 0]).map_err(err)?;
    let mut request = [0; 4];
    tcp.read_exact(&mut request).map_err(err)?;
    if request[..3] != [5, 1, 0] {
        let _ = tcp.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]);
        return Err("仅支持 TCP CONNECT".into());
    }
    let host = match request[3] {
        1 => {
            let mut a = [0; 4];
            tcp.read_exact(&mut a).map_err(err)?;
            std::net::Ipv4Addr::from(a).to_string()
        }
        4 => {
            let mut a = [0; 16];
            tcp.read_exact(&mut a).map_err(err)?;
            std::net::Ipv6Addr::from(a).to_string()
        }
        3 => {
            let mut n = [0];
            tcp.read_exact(&mut n).map_err(err)?;
            let mut bytes = vec![0; n[0] as usize];
            tcp.read_exact(&mut bytes).map_err(err)?;
            String::from_utf8(bytes).map_err(err)?
        }
        _ => return Err("地址格式无效".into()),
    };
    let mut p = [0; 2];
    tcp.read_exact(&mut p).map_err(err)?;
    if host.is_empty() || host.contains('\0') || p == [0; 2] {
        return Err("地址无效".into());
    }
    Ok((host, u16::from_be_bytes(p)))
}

fn reverse(
    s: ssh2::Session,
    listen: u16,
    dest: u16,
    stop: Stop,
    out: Channel<String>,
) -> Result<u16> {
    let (mut listener, bound) = s
        .channel_forward_listen(listen, Some("127.0.0.1"), Some(12))
        .map_err(err)?;
    s.set_blocking(false);
    thread::Builder::new()
        .spawn(move || {
            let mut workers = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                workers.retain(|t: &thread::JoinHandle<()>| !t.is_finished());
                match listener.accept() {
                    Ok(ch) if workers.len() < 12 => {
                        let (session, done, events) = (s.clone(), stop.clone(), out.clone());
                        if let Ok(t) = thread::Builder::new().spawn(move || {
                            let result = TcpStream::connect_timeout(
                                &([127, 0, 0, 1], dest).into(),
                                Duration::from_secs(5),
                            )
                            .map_err(err)
                            .and_then(|tcp| relay(tcp, session, ch, done));
                            if let Err(e) = result {
                                let _ = events.send(e);
                            }
                        }) {
                            workers.push(t)
                        }
                    }
                    Ok(_) => {}
                    Err(e) if e.code() == ssh2::ErrorCode::Session(-37) => {
                        thread::sleep(Duration::from_millis(40))
                    }
                    Err(e) => {
                        let _ = out.send(err(e));
                        break;
                    }
                }
            }
            stop.store(true, Ordering::Relaxed);
        })
        .map_err(err)?;
    Ok(if bound == 0 { listen } else { bound })
}

fn serve(
    l: TcpListener,
    profile: Profile,
    stored: bool,
    host: String,
    port: u16,
    stop: Stop,
    events: impl Fn(String) + Send + Sync + 'static,
) {
    let events = Arc::new(events);
    let mut clients = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        clients.retain(|t: &thread::JoinHandle<()>| !t.is_finished());
        match l.accept() {
            Ok((mut tcp, _)) if clients.len() < 12 => {
                let (p, h, c, notify) =
                    (profile.clone(), host.clone(), stop.clone(), events.clone());
                let worker = thread::Builder::new().spawn(move || {
                    let run = || -> Result<()> {
                        let dynamic = port == 0;
                        let (h, port) = if dynamic {
                            socks_target(&mut tcp)?
                        } else {
                            (h, port)
                        };
                        let s = p.reconnect(stored)?;
                        if c.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                        let channel = s.channel_direct_tcpip(&h, port, None);
                        if dynamic {
                            tcp.write_all(&[
                                5,
                                if channel.is_ok() { 0 } else { 5 },
                                0,
                                1,
                                0,
                                0,
                                0,
                                0,
                                0,
                                0,
                            ])
                            .map_err(err)?;
                        }
                        let ch = channel.map_err(err)?;
                        notify("已建立通道".into());
                        relay(tcp, s, ch, c)
                    };
                    if let Err(e) = run() {
                        notify(e)
                    }
                });
                if let Ok(t) = worker {
                    clients.push(t)
                }
            }
            Ok(_) => events("连接数已达上限".into()),
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(45)),
            Err(e) => {
                events(err(e));
                break;
            }
        }
    }
}
#[tauri::command]
pub async fn start_forward(
    kind: Option<String>,
    state: State<'_, Forwards>,
    id: String,
    profile: Profile,
    stored: bool,
    local: u16,
    host: String,
    port: u16,
    out: Channel<String>,
) -> Result<u16> {
    let kind = kind.as_deref().unwrap_or("local");
    if kind == "remote" {
        if port == 0 || profile.pin.is_empty() {
            return Err("转发端口无效".into());
        }
        let stop = Stop::default();
        {
            let mut map = state.lock().map_err(err)?;
            if map.contains_key(&id) {
                return Err("已有转发".into());
            }
            map.insert(id.clone(), stop.clone());
        }
        let res = tauri::async_runtime::spawn_blocking(move || {
            reverse(profile.reconnect(stored)?, local, port, stop, out)
        })
        .await
        .map_err(err)
        .and_then(|v| v);
        if res.is_err() {
            state.lock().map_err(err)?.remove(&id);
        }
        return res;
    }
    if port == 0 || host.trim().is_empty() || host.contains('\0') || profile.pin.is_empty() {
        return Err("请检查转发配置".into());
    }
    let l = TcpListener::bind(("127.0.0.1", local)).map_err(err)?;
    let effective = if kind == "dynamic" { 0 } else { port };
    let actual = l.local_addr().map_err(err)?.port();
    l.set_nonblocking(true).map_err(err)?;
    let stop = Stop::default();
    let mut map = state.lock().map_err(err)?;
    if map.contains_key(&id) {
        return Err("已有转发".into());
    }
    let c = stop.clone();
    thread::Builder::new()
        .spawn(move || {
            serve(l, profile, stored, host, effective, c, move |msg| {
                let _ = out.send(msg);
            })
        })
        .map_err(err)?;
    map.insert(id, stop);
    Ok(actual)
}
#[tauri::command]
pub fn stop_forward(state: State<Forwards>, id: String) -> Result<()> {
    if let Some(stop) = state.lock().map_err(err)?.remove(&id) {
        stop.store(true, Ordering::Relaxed)
    }
    Ok(())
}
#[test]
#[ignore = "run via tests/route.py"]
fn isolated_route() {
    let env = |key| std::env::var(key).unwrap();
    let mut gateway = Profile {
        id: "fixture".into(),
        host: "127.0.0.1".into(),
        port: env("GATE_PORT").parse().unwrap(),
        pin: env("GATE_PIN"),
        key_path: env("GATE_KEY"),
        user: "fixture".into(),
        proxy: None,
        jump: None,
    };
    let mut target = Profile {
        id: "dest".into(),
        host: "target.test".into(),
        port: 22,
        pin: env("DEST_PIN"),
        jump: Some(Jump {
            profile: Box::new(gateway.clone()),
            stored: false,
        }),
        ..gateway.clone()
    };
    let s = target.reconnect(false).unwrap();
    assert!(s.authenticated());
    drop(s);
    let second = Profile {
        id: "final".into(),
        jump: Some(Jump {
            profile: Box::new(target.clone()),
            stored: false,
        }),
        ..target.clone()
    };
    assert!(second.reconnect(false).unwrap().authenticated());
    target.pin = "invalid".into();
    assert!(target.reconnect(false).err().unwrap().contains("指纹"));
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    l.set_nonblocking(true).unwrap();
    let addr = l.local_addr().unwrap();
    let stop = Stop::default();
    let c = stop.clone();
    let p = gateway.clone();
    let worker = thread::spawn(move || {
        serve(l, p, false, "echo.test".into(), 4321, c, |msg| {
            eprintln!("{msg}")
        })
    });
    let mut client = TcpStream::connect(addr).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let payload = vec![43; 131072];
    client.write_all(&payload).unwrap();
    let mut buf = vec![0; payload.len()];
    client.read_exact(&mut buf).unwrap();
    assert_eq!(buf, payload);
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
    assert!(TcpStream::connect(addr).is_err());
    assert_eq!(client.read(&mut [0; 1]).unwrap(), 0);
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    l.set_nonblocking(true).unwrap();
    let addr = l.local_addr().unwrap();
    let stop = Stop::default();
    let done = stop.clone();
    let p = gateway.clone();
    let worker = thread::spawn(move || serve(l, p, false, String::new(), 0, done, |_| {}));
    let mut client = TcpStream::connect(addr).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(6)))
        .unwrap();
    client.write_all(&[5, 1, 0, 5, 1, 0, 3, 9]).unwrap();
    client.write_all(b"echo.test").unwrap();
    client.write_all(&4321u16.to_be_bytes()).unwrap();
    let mut reply = [0; 12];
    client.read_exact(&mut reply).unwrap();
    assert_eq!(reply[..4], [5, 0, 5, 0]);
    client.write_all(b"ok").unwrap();
    let mut echo = [0; 2];
    client.read_exact(&mut echo).unwrap();
    assert_eq!(&echo, b"ok");
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
    let receiver = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    receiver.set_nonblocking(true).unwrap();
    let stop = Stop::default();
    let actual = reverse(
        gateway.reconnect(false).unwrap(),
        0,
        receiver.local_addr().unwrap().port(),
        stop.clone(),
        Channel::new(|_| Ok(())),
    )
    .unwrap();
    assert_eq!(actual, 42555);
    let start = std::time::Instant::now();
    let mut tcp = loop {
        if let Ok((tcp, _)) = receiver.accept() {
            break tcp;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "remote channel timeout"
        );
        thread::sleep(Duration::from_millis(20))
    };
    tcp.set_nonblocking(false).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let mut buf = [0; 7];
    tcp.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"reverse");
    stop.store(true, Ordering::Relaxed);
    gateway.pin.clear();
    assert!(gateway.reconnect(false).is_err())
}

#[derive(Clone, serde::Deserialize)]
pub struct Proxy {
    #[serde(default)]
    socks: bool,
    #[serde(default)]
    user: String,
    host: String,
    port: u16,
}

impl Proxy {
    fn entry(&self) -> Result<crate::vault::Entry> {
        if self.user.is_empty() || self.user.contains(':') || self.host.is_empty() || self.port == 0
        {
            return Err("请检查代理地址与用户名".into());
        }
        use sha2::{Digest, Sha256};
        let hash = Sha256::digest(
            serde_json::to_vec(&(&self.host, self.port, &self.user, self.socks)).map_err(err)?,
        );
        crate::vault::Entry::new("dev.termnest.proxy", &format!("{hash:x}")).map_err(err)
    }
}
#[tauri::command]
pub async fn proxy_secret(proxy: Proxy, password: Option<String>) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let pass = password.map(Zeroizing::new);
        let entry = proxy.entry()?;
        match pass {
            Some(v) if !v.is_empty() => entry.set_password(&v).map_err(err),
            None => entry.delete_credential().map_err(err),
            _ => Err("请输入代理密码".into()),
        }
    })
    .await
    .map_err(err)?
}
fn basic(user: &str, password: &str) -> Zeroizing<String> {
    let encoded = Zeroizing::new(
        base64::engine::general_purpose::STANDARD
            .encode(Zeroizing::new(format!("{user}:{password}")).as_bytes()),
    );
    Zeroizing::new(format!(
        "Proxy-Authorization: Basic {}\r\n",
        encoded.as_str()
    ))
}
fn tunnel(proxy: &Proxy, host: &str, port: u16) -> Result<TcpStream> {
    let authorization = if proxy.user.is_empty() {
        Zeroizing::new(String::new())
    } else {
        let pass = Zeroizing::new(
            proxy
                .entry()?
                .get_password()
                .map_err(|_| "请在代理设置中保存密码")?,
        );
        pass
    };
    tunnel_with(proxy, host, port, authorization)
}
fn tunnel_with(proxy: &Proxy, host: &str, port: u16, pass: Zeroizing<String>) -> Result<TcpStream> {
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_:".contains(&b))
    {
        return Err("代理目标地址无效".into());
    }
    let authority = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let mut tcp = (proxy.host.as_str(), proxy.port)
        .to_socket_addrs()
        .map_err(err)?
        .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(8)).ok())
        .ok_or("代理连接失败")?;
    let timeout = Duration::from_secs(8);
    tcp.set_write_timeout(Some(timeout)).map_err(err)?;
    if proxy.socks {
        tcp.set_read_timeout(Some(timeout)).map_err(err)?;
        socks_connect(&mut tcp, &proxy.user, &pass, host, port)?;
        tcp.set_read_timeout(None).map_err(err)?;
        tcp.set_write_timeout(None).map_err(err)?;
        return Ok(tcp);
    }
    let authorization = if proxy.user.is_empty() {
        Zeroizing::new(String::new())
    } else {
        basic(&proxy.user, &pass)
    };
    write!(
        tcp,
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n{}\r\n",
        authorization.as_str()
    )
    .map_err(err)?;
    let start = std::time::Instant::now();
    let mut header = Vec::new();
    tcp.set_read_timeout(Some(timeout)).map_err(err)?;
    while !header.ends_with(b"\r\n\r\n") {
        if header.len() >= 8192 || start.elapsed() > timeout {
            return Err("代理响应无效".into());
        }
        let mut byte = [0];
        tcp.read_exact(&mut byte).map_err(err)?;
        header.push(byte[0]);
    }
    let status = String::from_utf8_lossy(&header);
    if status.split_whitespace().nth(1) == Some("407") {
        return Err("代理要求认证，请检查钥匙串密码或 Basic 认证支持".into());
    }
    if status.split_whitespace().nth(1) != Some("200") {
        return Err("HTTP 代理拒绝连接".into());
    }
    tcp.set_read_timeout(None).map_err(err)?;
    tcp.set_write_timeout(None).map_err(err)?;
    Ok(tcp)
}
#[test]
fn proxy_connect() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    assert_eq!(
        basic("demo", "test").as_str(),
        "Proxy-Authorization: Basic ZGVtbzp0ZXN0\r\n"
    );
    let proxy = Proxy {
        socks: false,
        user: "demo".into(),
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
    };
    assert!(tunnel_with(&proxy, "a\r\nb", 22, Zeroizing::new(String::new())).is_err());
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut data = [0; 7];
        s.read_exact(&mut data).unwrap();
        assert_eq!(&data, b"CONNECT");
        let mut rest = Vec::new();
        while !rest.ends_with(b"\r\n\r\n") {
            let mut b = [0];
            s.read_exact(&mut b).unwrap();
            rest.push(b[0]);
        }
        assert!(String::from_utf8(rest)
            .unwrap()
            .contains("Proxy-Authorization: Basic ZGVtbzp0ZXN0\r\n"));
        s.write_all(b"HTTP/1.1 200 OK\r\n\r\nSSH").unwrap();
    });
    let mut t = tunnel_with(&proxy, "example.test", 22, Zeroizing::new("test".into())).unwrap();
    let mut data = [0; 3];
    t.read_exact(&mut data).unwrap();
    assert_eq!(&data, b"SSH");
    peer.join().unwrap();
}
fn socks_connect(tcp: &mut TcpStream, user: &str, pass: &str, host: &str, port: u16) -> Result<()> {
    if user.len() > 255 || pass.len() > 255 || host.len() > 255 {
        return Err("SOCKS5 字段超过 255 字节".into());
    }
    let method = if user.is_empty() { 0 } else { 2 };
    tcp.write_all(&[5, 1, method]).map_err(err)?;
    let mut ack = [0; 2];
    tcp.read_exact(&mut ack).map_err(err)?;
    if ack != [5, method] {
        return Err("SOCKS5 认证方式不匹配".into());
    }
    if method == 2 {
        let mut data = Zeroizing::new(vec![1, user.len() as u8]);
        data.extend_from_slice(user.as_bytes());
        data.push(pass.len() as u8);
        data.extend_from_slice(pass.as_bytes());
        tcp.write_all(&data).map_err(err)?;
        tcp.read_exact(&mut ack).map_err(err)?;
        if ack != [1, 0] {
            return Err("SOCKS5 用户名或密码错误".into());
        }
    }
    let mut request = vec![5, 1, 0];
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => {
            request.push(1);
            request.extend(a.octets())
        }
        Ok(std::net::IpAddr::V6(a)) => {
            request.push(4);
            request.extend(a.octets())
        }
        Err(_) => {
            request.extend([3, host.len() as u8]);
            request.extend(host.as_bytes())
        }
    }
    request.extend(port.to_be_bytes());
    tcp.write_all(&request).map_err(err)?;
    let mut head = [0; 4];
    tcp.read_exact(&mut head).map_err(err)?;
    if head[..3] != [5, 0, 0] {
        return Err("SOCKS5 拒绝连接目标".into());
    }
    let n = match head[3] {
        1 => 4,
        4 => 16,
        3 => {
            let mut len = [0];
            tcp.read_exact(&mut len).map_err(err)?;
            len[0] as usize
        }
        _ => return Err("SOCKS5 响应无效".into()),
    };
    tcp.read_exact(&mut vec![0; n + 2]).map_err(err)
}
#[test]
fn socks_auth() -> Result<()> {
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let proxy = Proxy {
        socks: true,
        user: "demo".into(),
        host: "127.0.0.1".into(),
        port: l.local_addr().unwrap().port(),
    };
    let peer = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        for (request, response) in [
            (&[5, 1, 2][..], &[5, 2][..]),
            (b"\x01\x04demo\x04test", &[1, 0]),
            (
                b"\x05\x01\x00\x03\x09echo.test\x00\x16",
                b"\x05\x00\x00\x01\x7f\x00\x00\x01\x12\x34SSH",
            ),
        ] {
            let mut got = vec![0; request.len()];
            s.read_exact(&mut got).unwrap();
            assert_eq!(got, request);
            s.write_all(response).unwrap();
        }
    });
    let mut stream = tunnel_with(&proxy, "echo.test", 22, Zeroizing::new("test".to_string()))?;
    let mut got = [0; 3];
    stream.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"SSH");
    peer.join().unwrap();
    Ok(())
}
