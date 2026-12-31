use super::*;
#[derive(Default)]
pub struct Connections(pub(super) Mutex<HashMap<String, SyncSender<Option<Vec<u8>>>>>);
fn bridge(
    host: String,
    port: u16,
    rx: Receiver<Option<Vec<u8>>>,
    mut emit: impl FnMut(Vec<u8>) -> Result<()>,
) -> Result<()> {
    let mut s = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(err)?
        .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(8)).ok())
        .ok_or("无法连接 VNC")?;
    s.set_nodelay(true).map_err(err)?;
    s.set_read_timeout(Some(Duration::from_secs(8)))
        .map_err(err)?;
    s.set_write_timeout(Some(Duration::from_secs(8)))
        .map_err(err)?;
    let mut buf = [0u8; 65536];
    s.read_exact(&mut buf[..12]).map_err(err)?;
    if !buf.starts_with(b"RFB ")
        || buf[7] != b'.'
        || buf[11] != 10
        || !buf[4..7].iter().chain(&buf[8..11]).all(u8::is_ascii_digit)
    {
        return Err("不是有效的 VNC 服务".into());
    }
    emit(buf[..12].to_vec())?;
    let mut pending = 1usize;
    s.set_read_timeout(Some(Duration::from_millis(8)))
        .map_err(err)?;
    loop {
        match rx.try_recv() {
            Ok(Some(data)) => s.write_all(&data).map_err(err)?,
            Ok(None) => pending = pending.saturating_sub(1),
            Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) if pending >= 8 => {
                std::thread::sleep(Duration::from_millis(2))
            }
            Err(TryRecvError::Empty) => match s.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => {
                    emit(buf[..n].to_vec())?;
                    pending += 1
                }
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
                Err(e) => return Err(err(e)),
            },
        }
    }
}
#[tauri::command]
pub async fn vnc_open(
    state: State<'_, Connections>,
    id: String,
    host: String,
    port: u16,
    out: Channel<tauri::ipc::Response>,
) -> Result<()> {
    let (tx, rx) = sync_channel(128);
    state.0.lock().unwrap().insert(id.clone(), tx);
    let res = tauri::async_runtime::spawn_blocking(move || {
        bridge(host, port, rx, |v| {
            out.send(tauri::ipc::Response::new(v)).map_err(err)
        })
    })
    .await;
    state.0.lock().unwrap().remove(&id);
    res.map_err(err)?
}
#[tauri::command]
pub fn vnc_io(
    state: State<'_, Connections>,
    id: String,
    data: Option<Vec<u8>>,
    close: bool,
) -> Result<()> {
    let mut map = state.0.lock().unwrap();
    if close {
        map.remove(&id);
        return Ok(());
    }
    map.get(&id)
        .ok_or("VNC 已关闭")?
        .try_send(data)
        .map_err(|_| "VNC 发送队列已满".into())
}

#[test]
fn rfb_transport() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let hello = b"RFB 003.008\n";
    let peer = std::thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        socket.write_all(hello).unwrap();
        let mut got = [0u8; 12];
        socket.read_exact(&mut got).unwrap();
        assert_eq!(&got, hello);
        socket.write_all(&[1, 1]).unwrap();
    });
    let (tx, rx) = sync_channel(4);
    let mut received = Vec::new();
    bridge("127.0.0.1".into(), port, rx, |bytes| {
        if bytes == hello {
            tx.send(Some(bytes.clone())).unwrap()
        }
        received.extend(bytes);
        tx.send(None).unwrap();
        Ok(())
    })
    .unwrap();
    peer.join().unwrap();
    assert_eq!(received, [&hello[..], &[1, 1]].concat());
}
