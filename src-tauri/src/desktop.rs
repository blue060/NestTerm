use super::*;
use portable_pty::CommandBuilder;
use std::{fs, process::Command};
use tempfile::TempDir;
#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XDisplay {
    host: String,
    user: String,
    port: u16,
    key_path: String,
    pin: String,
}
pub fn xterm(x: XDisplay) -> Result<(CommandBuilder, TempDir)> {
    if std::env::var("DISPLAY").unwrap_or_default().is_empty() {
        return Err("未检测到 DISPLAY，请先启动 XQuartz 或本地 X Server 后重新打开应用".into());
    }
    if x.host.is_empty()
        || x.host.starts_with('-')
        || !x
            .host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_:".contains(&c))
        || x.user.is_empty()
        || x.user.chars().any(char::is_control)
        || x.pin.is_empty()
    {
        return Err("请先通过普通 SSH 验证直连主机".into());
    }
    let (s, fp) = handshake(x.host.clone(), x.port)?;
    if fp != x.pin {
        return Err("X11 主机指纹已变更".into());
    }
    let (raw, _) = s.host_key().ok_or("缺少密钥")?;
    let key = ssh_key::PublicKey::from_bytes(raw)
        .map_err(err)?
        .to_openssh()
        .map_err(err)?;
    let dir = tempfile::tempdir().map_err(err)?;
    let known = dir.path().join("hosts");
    fs::write(&known, format!("termnest {key}\n")).map_err(err)?;
    #[cfg(unix)]
    let mut cmd = CommandBuilder::new("/usr/bin/ssh");
    #[cfg(windows)]
    let mut cmd = CommandBuilder::new(
        std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("缺少系统目录")?)
            .join("System32/OpenSSH/ssh.exe"),
    );
    cmd.args([
        "-F",
        "none",
        "-X",
        "-o",
        "ForwardX11Trusted=no",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "HostKeyAlias=termnest",
        "-o",
        "GlobalKnownHostsFile=none",
        "-o",
        "UpdateHostKeys=no",
        "-o",
        "IdentityAgent=none",
        "-o",
        "IdentitiesOnly=yes",
        "-o",
        "ConnectTimeout=10",
        "-o",
    ]);
    cmd.arg(format!("UserKnownHostsFile=\"{}\"", known.display()));
    #[cfg(test)]
    if let Ok(path) = std::env::var("TN_FIXTURE_XAUTH") {
        cmd.arg("-o");
        cmd.arg(format!("XAuthLocation={path}"));
    }
    #[cfg(all(not(test), target_os = "macos"))]
    cmd.args(["-o", "XAuthLocation=/opt/X11/bin/xauth"]);
    if x.key_path.is_empty() {
        cmd.args(["-o", "IdentityFile=none"])
    } else {
        cmd.args(["-i", &x.key_path])
    }
    cmd.args(["-l", &x.user, "-p", &x.port.to_string(), "--", &x.host]);
    Ok((cmd, dir))
}
#[derive(Default, Clone)]
pub struct Edits(std::sync::Arc<Mutex<HashMap<String, TempDir>>>);
impl Edits {
    pub fn clear(&self) {
        if let Ok(mut map) = self.0.lock() {
            map.clear()
        }
    }
}
fn read_copy(dir: &TempDir) -> Result<String> {
    let path = dir.path().join("document.txt");
    let info = fs::symlink_metadata(&path).map_err(err)?;
    if !info.is_file() {
        return Err("只允许普通文件".into());
    }
    let mut text = String::new();
    fs::File::open(path)
        .map_err(err)?
        .take(524289)
        .read_to_string(&mut text)
        .map_err(err)?;
    if text.len() > 524288 || text.contains('\0') {
        return Err("仅支持 512 KiB 内的 UTF-8 文本".into());
    }
    Ok(text)
}
#[tauri::command]
pub async fn external_edit(
    state: State<'_, Edits>,
    id: String,
    action: String,
    text: Option<String>,
) -> Result<String> {
    let edits = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut map = edits.0.lock().map_err(err)?;
        match action.as_str() {
            "close" => {
                map.remove(&id);
                Ok(String::new())
            }
            "read" => read_copy(map.get(&id).ok_or("临时副本已关闭")?),
            "open" => {
                let dir = tempfile::tempdir().map_err(err)?;
                let path = dir.path().join("document.txt");
                let text = text.ok_or("缺少文本")?;
                if text.len() > 524288 || text.contains('\0') {
                    return Err("无效文本".into());
                }
                let mut opts = fs::OpenOptions::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    opts.mode(0o600);
                }
                opts.write(true)
                    .create_new(true)
                    .open(&path)
                    .map_err(err)?
                    .write_all(text.as_bytes())
                    .map_err(err)?;
                #[cfg(target_os = "macos")]
                let mut c = {
                    let mut c = Command::new("/usr/bin/open");
                    c.arg("-e");
                    c
                };
                #[cfg(windows)]
                let mut c = Command::new(
                    std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("缺少系统目录")?)
                        .join("System32/notepad.exe"),
                );
                #[cfg(target_os = "linux")]
                let mut c = Command::new("xdg-open");
                let mut child = c.arg(&path).spawn().map_err(err)?;
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                map.insert(id, dir);
                Ok(String::new())
            }
            _ => Err("操作无效".into()),
        }
    })
    .await
    .map_err(err)?
}
#[test]
fn external_copy() -> Result<()> {
    let d = tempfile::tempdir().map_err(err)?;
    let p = d.path().join("document.txt");
    fs::write(&p, "edited 中文").unwrap();
    assert_eq!(read_copy(&d)?, "edited 中文");
    fs::write(&p, vec![65; 524289]).unwrap();
    assert!(read_copy(&d).is_err());
    #[cfg(unix)]
    {
        fs::remove_file(&p).unwrap();
        std::os::unix::fs::symlink("other", &p).unwrap();
        assert!(read_copy(&d).is_err())
    }
    Ok(())
}

#[cfg(all(test, unix))]
#[test]
#[ignore = "run via tests/x11.py"]
fn isolated_display() -> Result<()> {
    let port = std::env::var("TN_X_PORT").unwrap().parse().unwrap();
    let mut x = XDisplay {
        host: "127.0.0.1".into(),
        user: "fixture".into(),
        port,
        key_path: String::new(),
        pin: "wrong".into(),
    };
    assert!(matches!(xterm(x.clone()),Err(s) if s.contains("指纹")));
    x.pin = std::env::var("TN_X_PIN").unwrap();
    let (cmd, _dir) = xterm(x)?;
    let argv = cmd.get_argv();
    let out = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(err)?;
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("display-ok"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}
