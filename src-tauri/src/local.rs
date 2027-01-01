use super::*;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};

fn dimensions(cols: u32, rows: u32) -> PtySize {
    PtySize {
        cols: cols.clamp(1, 4096) as u16,
        rows: rows.clamp(1, 4096) as u16,
        ..Default::default()
    }
}

#[tauri::command]
pub async fn local_terminal(
    s: State<'_, Sessions>,
    id: String,
    size: (u32, u32),
    serial: Option<(String, u32)>,
    line: Option<Line>,
    x11: Option<desktop::XDisplay>,
    program: Option<String>,
    out: Channel<tauri::ipc::Response>,
) -> Result<()> {
    let (tx, rx) = sync_channel(512);
    s.lock().map_err(err)?.insert(id.clone(), tx);
    let result = tauri::async_runtime::spawn_blocking(move || {
        if let Some((path, baud)) = serial {
            return serial_loop(port(path, baud, line)?, rx, out);
        }
        let (mut cmd, _known) = if let Some(x) = x11 {
            let (cmd, d) = desktop::xterm(x)?;
            (cmd, Some(d))
        } else if let Some(name) = program
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            let path = std::path::Path::new(name);
            if name.contains(['\0', '\r', '\n'])
                || name.starts_with(r"\\")
                || name.starts_with("//")
                || (!path.is_absolute()
                    && !name
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')))
            {
                return Err("请输入本地程序名或绝对路径，不支持命令参数".into());
            }
            (CommandBuilder::new(name), None)
        } else {
            (CommandBuilder::new_default_prog(), None)
        };
        if let Some(home) = std::env::home_dir() {
            cmd.cwd(home)
        }
        run(cmd, size, rx, |data| {
            out.send(tauri::ipc::Response::new(data)).map_err(err)
        })
    })
    .await;
    s.lock().map_err(err)?.remove(&id);
    result.map_err(err)?
}

fn run(
    mut cmd: CommandBuilder,
    size: (u32, u32),
    rx: Receiver<Cmd>,
    mut send: impl FnMut(Vec<u8>) -> Result<()>,
) -> Result<()> {
    let pair = native_pty_system()
        .openpty(dimensions(size.0, size.1))
        .map_err(err)?;
    cmd.env("TERM", "xterm-256color");
    let mut reader = pair.master.try_clone_reader().map_err(err)?;
    let mut writer = pair.master.take_writer().map_err(err)?;
    let mut child = pair.slave.spawn_command(cmd).map_err(err)?;
    drop(pair.slave);
    let mut master = Some(pair.master);
    let (output, stream) = sync_channel(8);
    std::thread::spawn(move || {
        let mut buf = [0; 16384];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || output.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let result = (|| {
        send(Vec::new())?;
        let mut pending = 1usize;
        loop {
            while pending < 8 {
                match stream.try_recv() {
                    Ok(data) => {
                        send(data)?;
                        pending += 1
                    }
                    Err(TryRecvError::Disconnected) => return Ok(()),
                    Err(TryRecvError::Empty) => break,
                }
            }
            // ConPTY can keep the output pipe open after PowerShell exits.
            // Close it off-thread so we can still drain the last screen update.
            #[cfg(windows)]
            if master.is_some() && child.try_wait().map_err(err)?.is_some() {
                let closing = master.take();
                std::thread::spawn(move || drop(closing));
            }
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(Cmd::Input(text)) => writer.write_all(text.as_bytes()).map_err(err)?,
                Ok(Cmd::Size(x, y)) => {
                    if let Some(pty) = master.as_mut() {
                        pty.resize(dimensions(x, y)).map_err(err)?;
                    }
                }
                Ok(Cmd::Ack) => pending = pending.saturating_sub(1),
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    })();
    drop(stream);
    drop(writer);
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
    }
    let _ = child.wait();
    result
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires PowerShell 7"]
fn windows_local_pwsh() {
    let mut cmd = CommandBuilder::new("pwsh.exe");
    cmd.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "[Console]::WriteLine(('NestTerm-' + (6 * 7)))",
    ]);
    cmd.cwd(std::env::temp_dir());
    let (tx, rx) = sync_channel(32);
    let mut bytes = Vec::new();
    let mut answered = false;
    run(cmd, (80, 24), rx, |data| {
        bytes.extend(data);
        // Mimic xterm.js replying to ConPTY's initial cursor-position request.
        if !answered && bytes.windows(4).any(|w| w == b"\x1b[6n") {
            tx.send(Cmd::Input("\x1b[1;1R".into())).unwrap();
            answered = true;
        }
        tx.send(Cmd::Ack).unwrap();
        Ok(())
    })
    .unwrap();
    let screen = String::from_utf8_lossy(&bytes);
    assert!(screen.contains("NestTerm-42"), "{screen:?}");
}

#[cfg(all(test, unix))]
#[test]
fn local_pty() {
    let mut cmd = CommandBuilder::new("/bin/sh");
    cmd.env_remove("ENV");
    cmd.cwd(std::env::temp_dir());
    let (tx, rx) = sync_channel(32);
    tx.send(Cmd::Size(95, 32)).unwrap();
    tx.send(Cmd::Input("stty size; printf 'tn-%s' 42; exit\n".into()))
        .unwrap();
    let mut all = Vec::new();
    run(cmd, (80, 24), rx, |data| {
        all.extend(data);
        tx.send(Cmd::Ack).unwrap();
        Ok(())
    })
    .unwrap();
    let s = String::from_utf8_lossy(&all);
    assert!(s.contains("32 95") && s.contains("tn-42"));
}

use serial2::SerialPort;
#[tauri::command]
pub async fn serial_ports() -> Result<Vec<std::path::PathBuf>> {
    tauri::async_runtime::spawn_blocking(SerialPort::available_ports)
        .await
        .map_err(err)?
        .map_err(err)
}
#[derive(serde::Deserialize)]
pub struct Line {
    bits: u8,
    stops: u8,
    parity: String,
    flow: String,
}
fn port(path: String, baud: u32, line: Option<Line>) -> Result<SerialPort> {
    if !SerialPort::available_ports()
        .map_err(err)?
        .contains(&std::path::PathBuf::from(&path))
    {
        return Err("串口不可用".into());
    }
    let mut p = SerialPort::open(path, baud).map_err(err)?;
    if let Some(v) = line {
        use serial2::{CharSize, FlowControl, Parity, StopBits};
        let mut conf = p.get_configuration().map_err(err)?;
        conf.set_char_size(match v.bits {
            5 => CharSize::Bits5,
            6 => CharSize::Bits6,
            7 => CharSize::Bits7,
            _ => CharSize::Bits8,
        });
        conf.set_stop_bits(if v.stops == 2 {
            StopBits::Two
        } else {
            StopBits::One
        });
        conf.set_parity(match v.parity.as_str() {
            "odd" => Parity::Odd,
            "even" => Parity::Even,
            _ => Parity::None,
        });
        conf.set_flow_control(match v.flow.as_str() {
            "soft" => FlowControl::XonXoff,
            "hard" => FlowControl::RtsCts,
            _ => FlowControl::None,
        });
        p.set_configuration(&conf).map_err(err)?;
    }
    p.set_read_timeout(Duration::from_millis(15)).map_err(err)?;
    p.set_write_timeout(Duration::from_secs(2)).map_err(err)?;
    Ok(p)
}
#[tauri::command]
pub async fn test_serial(path: String, baud: u32, line: Option<Line>) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || port(path, baud, line).map(drop))
        .await
        .map_err(err)?
}
fn serial_loop(p: SerialPort, rx: Receiver<Cmd>, out: Channel<tauri::ipc::Response>) -> Result<()> {
    let mut buf = [0; 8192];
    let mut pending = 1usize;
    out.send(tauri::ipc::Response::new(Vec::<u8>::new()))
        .map_err(err)?;
    loop {
        match rx.recv_timeout(Duration::from_millis(if pending >= 8 { 25 } else { 1 })) {
            Ok(Cmd::Input(text)) => p.write_all(text.as_bytes()).map_err(err)?,
            Ok(Cmd::Ack) => pending = pending.saturating_sub(1),
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            _ => {}
        }
        if pending < 8 {
            match p.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => {
                    out.send(tauri::ipc::Response::new(buf[..n].to_vec()))
                        .map_err(err)?;
                    pending += 1
                }
                Err(e) if e.kind() == ErrorKind::TimedOut => {}
                Err(e) => return Err(err(e)),
            }
        }
    }
}
