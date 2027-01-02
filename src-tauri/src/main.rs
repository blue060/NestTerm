#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod challenge;
mod cloud;
mod migration;
mod desktop;
mod keys;
mod local;
mod picture;
mod responder;
mod route;
mod storage;
mod vnc;
use route::*;
mod auth;
mod metrics;
mod vault;
use metrics::*;
mod files;
mod tree;
use auth::*;
use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use files::*;
use std::{
    collections::HashMap,
    io::{ErrorKind, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::{mpsc::*, Mutex},
    time::Duration,
};
use tauri::{ipc::Channel, Manager, State};
use zeroize::Zeroizing;
type Result<T> = std::result::Result<T, String>;
enum Cmd {
    Input(String),
    Size(u32, u32),
    Ack,
}
type Sessions = Mutex<HashMap<String, SyncSender<Cmd>>>;
fn handshake(host: String, port: u16) -> Result<(ssh2::Session, String)> {
    let tcp = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| "地址解析失败")?
        .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(8)).ok())
        .ok_or("无法连接服务器")?;
    negotiate(tcp)
}
fn negotiate(tcp: TcpStream) -> Result<(ssh2::Session, String)> {
    let keepalive = socket2::TcpKeepalive::new()
        .with_time(Duration::from_secs(45))
        .with_interval(Duration::from_secs(15));
    let _ = socket2::SockRef::from(&tcp).set_tcp_keepalive(&keepalive);
    let mut s = ssh2::Session::new().map_err(err)?;
    s.set_tcp_stream(tcp);
    s.set_timeout(12000);
    s.handshake().map_err(err)?;
    let fp = format!(
        "SHA256:{}",
        STANDARD_NO_PAD.encode(
            s.host_key_hash(ssh2::HashType::Sha256)
                .ok_or("缺少主机指纹")?
        )
    );
    Ok((s, fp))
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
#[tauri::command]
async fn probe(
    host: String,
    port: u16,
    jump: Option<Jump>,
    proxy: Option<Proxy>,
) -> Result<String> {
    tauri::async_runtime::spawn_blocking(move || {
        routed(host, port, jump.as_ref(), proxy.as_ref()).map(|v| v.1)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn control(
    s: State<'_, Sessions>,
    id: String,
    data: Option<String>,
    size: Option<(u32, u32)>,
    close: bool,
) -> Result<()> {
    let tx = {
        let mut map = s.lock().map_err(err)?;
        if close {
            map.remove(&id);
            return Ok(());
        }
        map.get(&id).cloned().ok_or("连接已断开")?
    };
    let command = if let Some(d) = data {
        Cmd::Input(d)
    } else if let Some((x, y)) = size {
        Cmd::Size(x, y)
    } else {
        Cmd::Ack
    };
    match tx.try_send(command) {
        Ok(()) => Ok(()),
        Err(TrySendError::Disconnected(_)) => Err("连接已断开".into()),
        // Never lose an output acknowledgement when the PTY input queue is full.
        Err(TrySendError::Full(cmd)) => {
            tauri::async_runtime::spawn_blocking(move || tx.send(cmd).map_err(err))
                .await
                .map_err(err)?
        }
    }
}
#[tauri::command]
async fn connect(
    preferences: Option<TermPrefs>,
    s: State<'_, Sessions>,
    id: String,
    pending: State<'_, Pending>,
    size: (u32, u32),
    out: Channel<tauri::ipc::Response>,
    retry: Option<Profile>,
    stored: Option<bool>,
) -> Result<()> {
    let session = if retry.is_none() {
        Some(take(pending, &id)?)
    } else {
        None
    };
    let (tx, rx) = sync_channel(512);
    s.lock().map_err(err)?.insert(id.clone(), tx);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let session = match session {
            Some(s) => s,
            None => {
                let profile = retry.ok_or("缺少会话")?;
                profile.reconnect(stored == Some(true))?
            }
        };
        run_session(
            session,
            preferences.unwrap_or_default(),
            size,
            rx,
            |bytes| out.send(tauri::ipc::Response::new(bytes)).map_err(err),
        )
    })
    .await;
    s.lock().map_err(err)?.remove(&id);
    result.map_err(err)?
}
fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .manage(storage::transfer::Jobs::default())
        .manage(vnc::Connections::default())
        .manage(Forwards::default())
        .manage(Files::default())
        .manage(desktop::Edits::default())
        .manage(Watches::default())
        .manage(Pending::default())
        .manage(challenge::Replies::default())
        .manage(Sessions::default())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window.state::<desktop::Edits>().clear()
            }
        })
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                webview.state::<desktop::Edits>().clear();
                webview.state::<storage::transfer::Jobs>().clear();
                webview
                    .state::<vnc::Connections>()
                    .0
                    .lock()
                    .unwrap()
                    .clear();
                if let Ok(mut replies) = webview.state::<challenge::Replies>().lock() {
                    replies.clear()
                }
                if let Ok(mut sessions) = webview.state::<Sessions>().lock() {
                    sessions.clear();
                }
                let forwards = webview.state::<Forwards>();
                if let Ok(mut active) = forwards.lock() {
                    for (_, stop) in active.drain() {
                        stop.store(true, std::sync::atomic::Ordering::Relaxed)
                    }
                };
            }
        })
        .invoke_handler(tauri::generate_handler![
            local::local_terminal,
            desktop::external_edit,
            route::proxy_secret,
            keys::manage_keys,
            keys::sync_keys,
            keys::convert_key,
            deploy_key,
            challenge::interactive,
            challenge::answer,
            cloud::cloud_sync,
            cloud::passwords::sync_passwords,
            migration::import_termora,
            migration::import_passwords,
            migration::export_addresses,
            vault::credential_backend,
            vnc::vnc_open,
            vnc::vnc_io,
            storage::storage,
            storage::transfer::storage_add,
            storage::transfer::storage_restore,
            storage::transfer::storage_run,
            storage::transfer::storage_stop,
            picture::pick_wallpaper,
            cloud::log_archive,
            local::serial_ports,
            local::test_serial,
            edit_remote,
            start_forward,
            stop_forward,
            monitor,
            stop_monitor,
            authenticate,
            test_connection,
            save_credential,
            discard_pending,
            forget,
            probe,
            connect,
            control,
            sftp_login,
            sftp_check,
            sftp_reconnect,
            browse,
            transfer,
            chunk,
            stop_files,
            manage
        ])
        .run(tauri::generate_context!())
        .expect("NestTerm");
}

#[derive(Default, serde::Deserialize)]
struct TermPrefs {
    heartbeat: Option<u32>,
    env: String,
    startup: String,
    #[serde(default)]
    steps: Vec<responder::Step>,
}
fn run_session(
    session: ssh2::Session,
    prefs: TermPrefs,
    size: (u32, u32),
    rx: Receiver<Cmd>,
    mut output: impl FnMut(Vec<u8>) -> Result<()>,
) -> Result<()> {
    let mut script = responder::Script::new(prefs.steps)?;
    let interval = if cfg!(test) {
        2
    } else {
        prefs.heartbeat.unwrap_or(25).clamp(5, 600)
    };
    session.set_keepalive(true, interval);
    let mut heartbeat = std::time::Instant::now();
    let mut delay = 2;
    let mut ch = session.channel_session().map_err(err)?;
    if prefs.env.len() > 4096
        || prefs.startup.len() > 4096
        || prefs.startup.contains(['\r', '\n', '\0'])
    {
        return Err("终端参数无效".into());
    }
    for line in prefs.env.lines().filter(|l| !l.is_empty()) {
        let (key, val) = line.split_once('=').ok_or("环境变量格式无效")?;
        ch.setenv(key, val)
            .map_err(|_| format!("服务端拒绝环境变量 {key}"))?;
    }
    ch.request_pty("xterm-256color", None, Some((size.0, size.1, 0, 0)))
        .map_err(err)?;
    ch.shell().map_err(err)?;
    if !prefs.startup.is_empty() {
        ch.write_all(format!("{}\r", prefs.startup).as_bytes())
            .map_err(err)?
    }
    output(vec![0u8]).map_err(err)?;
    let mut buf = [0; 16384];
    let mut pending = 1usize;
    loop {
        session.set_blocking(false);
        let mut idle = true;
        let mut reply = None;
        if pending < 8 {
            match ch.read(&mut buf) {
                Ok(0) if ch.eof() => break,
                Ok(0) => (),
                Ok(n) => {
                    reply = script.feed(&buf[..n]);
                    output(buf[..n].to_vec()).map_err(err)?;
                    pending += 1;
                    idle = false
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => (),
                Err(e) => return Err(err(e)),
            }
        }
        session.set_blocking(true);
        if let Some(reply) = reply {
            ch.write_all(reply.as_bytes()).map_err(err)?
        }
        if heartbeat.elapsed() >= Duration::from_secs(interval.into()) {
            session.keepalive_send().map_err(err)?;
            heartbeat = std::time::Instant::now();
        }
        delay = if idle { (delay * 2).min(32) } else { 1 };
        match rx.recv_timeout(Duration::from_millis(if idle { delay } else { 0 })) {
            Ok(Cmd::Input(d)) => {
                script.cancel();
                delay = 1;
                ch.write_all(d.as_bytes()).map_err(err)?
            }
            Ok(Cmd::Size(x, y)) => ch.request_pty_size(x, y, None, None).map_err(err)?,
            Ok(Cmd::Ack) => pending = pending.saturating_sub(1),
            Err(RecvTimeoutError::Disconnected) => break,
            _ => (),
        }
    }
    Ok(())
}
#[test]
#[ignore = "run via tests/ssh.py"]
fn isolated_shell() {
    let port = std::env::var("FIXTURE_PORT").unwrap().parse().unwrap();
    let host = String::from("127.0.0.1");
    let pin = handshake(host.clone(), port).unwrap().1;
    for mismatch in [true, false] {
        let (tx, rx) = sync_channel(10);
        let mut received = vec![];
        let profile = Profile {
            proxy: None,
            jump: None,
            id: "fixture".into(),
            host: host.clone(),
            port,
            user: "fixture".into(),
            pin: if mismatch {
                "invalid".into()
            } else {
                pin.clone()
            },
            key_path: String::new(),
        };
        let result = profile
            .login(Source::Once, Zeroizing::new("temporary".into()))
            .and_then(|session| {
                run_session(session, TermPrefs::default(), (80, 24), rx, |bytes| {
                    if received.is_empty() {
                        tx.send(Cmd::Input("\x1b[Z".into())).unwrap();
                    }
                    received.extend(bytes);
                    Ok(())
                })
            });
        if mismatch {
            assert!(result.unwrap_err().contains("指纹"))
        } else {
            result.unwrap();
            assert_eq!(received, b"\0\x1b[Z")
        }
    }

    let (session, actual) = handshake(host.clone(), port).unwrap();
    assert_eq!(actual, pin);
    session.userauth_password("fixture", "temporary").unwrap();
    let (tx, rx) = sync_channel(16);
    let mut transcript = vec![];
    let prefs=TermPrefs{ startup:"script".into(),steps:serde_json::from_str(r#"[{"expect":"Menu:","send":"two","regex":false,"sensitive":true},{"expect":"Ready[0-9]","send":"done","regex":true,"sensitive":false}]"#).unwrap(),..Default::default()};
    run_session(session, prefs, (80, 24), rx, |bytes| {
        transcript.extend(bytes);
        tx.send(Cmd::Ack).unwrap();
        Ok(())
    })
    .unwrap();
    assert!(transcript.ends_with(b"script-ok"));

    for command in ["drop", "stream"] {
        let profile = Profile {
            proxy: None,
            jump: None,
            id: "fixture".into(),
            host: host.clone(),
            port,
            user: "fixture".into(),
            pin: pin.clone(),
            key_path: String::new(),
        };
        let session = profile
            .login(Source::Once, Zeroizing::new("temporary".into()))
            .unwrap();
        let (tx, rx) = sync_channel(16);
        let mut count = 0;
        let mut blocks = 0;
        let result = run_session(session, TermPrefs::default(), (100, 40), rx, |bytes| {
            blocks += 1;
            if blocks == 1 {
                tx.send(Cmd::Input(command.into())).unwrap()
            } else {
                assert!(bytes.iter().all(|v| *v == b'x'));
                count += bytes.len();
            }
            if blocks == 8 {
                let ack = tx.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(120));
                    for _ in 0..8 {
                        let _ = ack.send(Cmd::Ack);
                    }
                });
            } else if blocks > 8 {
                tx.send(Cmd::Ack).unwrap()
            }
            Ok(())
        });
        if command == "drop" {
            assert!(result.is_err(), "abrupt transport loss must be retryable")
        } else {
            result.unwrap();
            assert_eq!(count, 2 * 1024 * 1024);
        }
    }
}
