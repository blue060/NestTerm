use super::*;
use serde::Serialize;
use ssh2::{OpenFlags, OpenType, Sftp};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

type Remote = Arc<Mutex<Sftp>>;
#[derive(Default)]
pub struct Files {
    remotes: Mutex<HashMap<String, Remote>>,
    jobs: Mutex<HashMap<String, Arc<Job>>>,
}
struct Job {
    resume: bool,
    pause: AtomicBool,
    cancel: AtomicBool,
    input: SyncSender<Vec<u8>>,
}
impl Job {
    fn check(&self) -> Result<()> {
        if self.pause.load(Ordering::Relaxed) {
            return Err("已暂停".into());
        }
        if self.cancel.load(Ordering::Relaxed) {
            Err("已取消".into())
        } else {
            Ok(())
        }
    }
}
impl Files {
    fn get(&self, id: &str) -> Result<Remote> {
        self.remotes
            .lock()
            .map_err(err)?
            .get(id)
            .cloned()
            .ok_or("SFTP 会话已关闭".into())
    }
}
async fn worker<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}
#[tauri::command]
pub async fn sftp_login(
    state: State<'_, Files>,
    id: String,
    pending: State<'_, Pending>,
) -> Result<()> {
    let session = take(pending, &id)?;
    let remote = worker(move || session.sftp().map_err(err)).await?;
    state
        .remotes
        .lock()
        .map_err(err)?
        .insert(id, Arc::new(Mutex::new(remote)));
    Ok(())
}

// A failed file operation alone is not evidence of transport loss.
fn alive(s: &Sftp) -> bool {
    match s.realpath(Path::new(".")) {
        Ok(_) => true,
        Err(e) => matches!(e.code(),ssh2::ErrorCode::SFTP(code) if code!=6&&code!=7),
    }
}
#[tauri::command]
pub async fn sftp_check(state: State<'_, Files>, id: String) -> Result<bool> {
    let conn = state.get(&id)?;
    worker(move || match conn.try_lock() {
        Ok(s) => Ok(alive(&s)),
        Err(std::sync::TryLockError::WouldBlock) => Ok(true),
        Err(_) => Err("会话异常".into()),
    })
    .await
}
fn reopen(profile: &Profile, stored: bool) -> Result<Sftp> {
    profile.reconnect(stored)?.sftp().map_err(err)
}
#[tauri::command]
pub async fn sftp_reconnect(
    state: State<'_, Files>,
    id: String,
    profile: Profile,
    stored: bool,
) -> Result<()> {
    let conn = state.get(&id)?;
    worker(move || {
        let fresh = reopen(&profile, stored)?;
        let old = std::mem::replace(&mut *conn.lock().map_err(err)?, fresh);
        drop(old);
        Ok(())
    })
    .await
}
#[derive(Serialize)]
pub struct Listing {
    path: String,
    parent: String,
    items: Vec<(String, bool, u64, Option<u32>)>,
}
fn listing(remote: Option<&Sftp>, dir: &str) -> Result<Listing> {
    let mut items = vec![];
    let path = if let Some(s) = remote {
        let path = s.realpath(Path::new(dir)).map_err(err)?;
        for (p, stat) in s.readdir(&path).map_err(err)? {
            if stat.is_dir() || stat.is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    items.push((
                        name.to_owned(),
                        stat.is_dir(),
                        stat.size.unwrap_or(0),
                        stat.perm.map(|m| m & 0o777),
                    ))
                }
            }
        }
        path
    } else {
        let path = dunce::canonicalize(dir).map_err(err)?;
        for entry in fs::read_dir(&path).map_err(err)?.flatten() {
            if let (Ok(name), Ok(stat)) = (entry.file_name().into_string(), entry.metadata()) {
                if stat.is_dir() || stat.is_file() {
                    items.push((name, stat.is_dir(), stat.len(), None))
                }
            }
        }
        path
    };
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let parent = path
        .parent()
        .unwrap_or(&path)
        .to_string_lossy()
        .into_owned();
    Ok(Listing {
        path: path.to_string_lossy().into_owned(),
        parent,
        items,
    })
}
#[tauri::command]
pub async fn browse(
    state: State<'_, Files>,
    id: String,
    remote: bool,
    dir: String,
) -> Result<Listing> {
    let conn = state.get(&id)?;
    worker(move || {
        if remote {
            let s = conn.lock().map_err(err)?;
            listing(Some(&s), &dir)
        } else {
            let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
            let path = if dir.is_empty() {
                std::env::var(home).map_err(err)?
            } else {
                dir
            };
            listing(None, &path)
        }
    })
    .await
}
#[tauri::command]
pub fn chunk(state: State<Files>, request: tauri::ipc::Request<'_>) -> Result<()> {
    let key = request
        .headers()
        .get("x-job")
        .ok_or("缺少任务号")?
        .to_str()
        .map_err(err)?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("无效数据".into());
    };
    if bytes.len() > 262144 {
        return Err("分块过大".into());
    }
    state
        .jobs
        .lock()
        .map_err(err)?
        .get(key)
        .ok_or("任务已结束")?
        .input
        .try_send(bytes.clone())
        .map_err(err)
}
#[tauri::command]
pub async fn stop_files(
    state: State<'_, Files>,
    id: String,
    key: Option<String>,
    pause: Option<bool>,
) -> Result<()> {
    {
        let jobs = state.jobs.lock().map_err(err)?;
        for (k, j) in jobs.iter() {
            if key
                .as_ref()
                .map_or_else(|| k.starts_with(&format!("{id}:")), |v| v == k)
            {
                if key.is_none() || pause == Some(true) {
                    j.pause.store(true, Ordering::Relaxed)
                } else {
                    j.cancel.store(true, Ordering::Relaxed)
                }
            }
        }
    }
    if key.is_none() {
        let old = state.remotes.lock().map_err(err)?.remove(&id);
        tauri::async_runtime::spawn_blocking(move || drop(old));
    }
    Ok(())
}
fn copy_file(
    s: &Sftp,
    local: &Path,
    remote: &Path,
    upload: bool,
    external: Option<u64>,
    job: &Job,
    rx: &Receiver<Vec<u8>>,
    mut report: impl FnMut((u64, u64, bool)) -> Result<()>,
) -> Result<()> {
    job.check()?;
    let mut source: Option<Box<dyn Read>> = None;
    let total = if let Some(len) = external {
        len
    } else if upload {
        let file = fs::File::open(local).map_err(err)?;
        let stat = file.metadata().map_err(err)?;
        if !stat.is_file() {
            return Err("仅支持普通文件".into());
        }
        source = Some(Box::new(file));
        stat.len()
    } else {
        let mut file = s.open(remote).map_err(err)?;
        let size = file.stat().map_err(err)?.size.ok_or("无法确定大小")?;
        source = Some(Box::new(file));
        size
    };
    use std::io::{Seek, SeekFrom};
    trait Target: Read + Write + Seek {
        fn finish(&mut self) -> std::io::Result<()>;
    }
    impl Target for fs::File {
        fn finish(&mut self) -> std::io::Result<()> {
            self.sync_data()
        }
    }
    impl Target for ssh2::File {
        fn finish(&mut self) -> std::io::Result<()> {
            self.close().map_err(std::io::Error::from)
        }
    }
    let existing = if !job.resume {
        None
    } else if upload {
        match tree::stat(s, remote)? {
            Some(m) if m.is_file() => Some(m.size.ok_or("无法读取目标大小")?),
            Some(_) => return Err("目标不是普通文件".into()),
            None => None,
        }
    } else {
        match fs::symlink_metadata(local) {
            Ok(m) if m.is_file() => Some(m.len()),
            Ok(_) => return Err("目标不是普通文件".into()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(err(e)),
        }
    };
    let offset = existing.unwrap_or(0);
    if offset > total {
        return Err("目标大于源文件，拒绝续传".into());
    }
    let mut target: Box<dyn Target> = if upload {
        let flags = if existing.is_some() {
            OpenFlags::WRITE | OpenFlags::READ
        } else {
            OpenFlags::WRITE | OpenFlags::EXCLUSIVE
        };
        Box::new(
            s.open_mode(remote, flags, 0o600, OpenType::File)
                .map_err(|e| format!("无法写入，默认不覆盖同名文件 {e}"))?,
        )
    } else {
        Box::new(
            fs::OpenOptions::new()
                .read(existing.is_some())
                .write(true)
                .create_new(existing.is_none())
                .open(local)
                .map_err(err)?,
        )
    };
    let result = (|| {
        let mut done = 0;
        let mut compare = vec![0u8; if offset > 0 { 262144 } else { 0 }];
        let mut buf = vec![0; 262144];
        while done < total {
            job.check()?;
            let n = if let Some(reader) = &mut source {
                reader.read(&mut buf).map_err(err)?
            } else {
                report((done, total, true))?;
                let start = std::time::Instant::now();
                loop {
                    job.check()?;
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(data) => {
                            buf = data;
                            break buf.len();
                        }
                        Err(RecvTimeoutError::Timeout)
                            if start.elapsed() < Duration::from_secs(60) =>
                        {
                            continue
                        }
                        _ => return Err("拖放读取超时".into()),
                    }
                }
            };
            if n == 0 || n as u64 > total - done {
                return Err("文件长度已变化".into());
            }
            job.check()?;
            let check = offset.saturating_sub(done).min(n as u64) as usize;
            if check > 0 {
                target.read_exact(&mut compare[..check]).map_err(err)?;
                if compare[..check] != buf[..check] {
                    return Err("已存在内容与源文件不同，拒绝续传".into());
                }
            }
            if check < n {
                if done <= offset && existing.is_some() {
                    if target.seek(SeekFrom::End(0)).map_err(err)? != offset {
                        return Err("目标文件大小发生变化".into());
                    }
                }
                target.write_all(&buf[check..n]).map_err(err)?;
            }
            done += n as u64;
            if external.is_none() || done == total {
                report((done, total, false))?
            }
        }
        target.flush().map_err(err)?;
        target.finish().map_err(err)?;
        job.check()
    })();
    drop(target);
    if let Err(e) = result {
        if existing.is_some() || e != "已取消" {
            return Err(e);
        }
        let removed = if upload {
            s.unlink(remote).map_err(err)
        } else {
            fs::remove_file(local).map_err(err)
        };
        removed.map_err(|msg| format!("{e}，残留文件清理失败 {msg}"))?;
        return Err(e);
    }
    Ok(())
}
#[tauri::command]
pub async fn manage(
    state: State<'_, Files>,
    id: String,
    dir: String,
    name: String,
    op: String,
    value: String,
) -> Result<()> {
    let conn = state.get(&id)?;
    worker(move || {
        let s = conn.lock().map_err(err)?;
        tree::change(&s, Path::new(&dir), &name, &op, &value)
    })
    .await
}
fn copy_tree(
    s: &Sftp,
    local: PathBuf,
    remote: PathBuf,
    upload: bool,
    external: Option<u64>,
    job: &Job,
    rx: &Receiver<Vec<u8>>,
    mut report: impl FnMut((u64, u64, bool)) -> Result<()>,
) -> Result<()> {
    let mut stack = vec![(local, remote)];
    while let Some((l, r)) = stack.pop() {
        job.check()?;
        let directory = if external.is_some() {
            false
        } else if upload {
            let m = fs::symlink_metadata(&l).map_err(err)?;
            if !m.is_dir() && !m.is_file() {
                return Err(format!("不跟随链接或特殊文件 {}", l.display()));
            }
            m.is_dir()
        } else {
            let m = s.lstat(&r).map_err(err)?;
            if !m.is_dir() && !m.is_file() {
                return Err(format!("不跟随链接或特殊文件 {}", r.display()));
            }
            m.is_dir()
        };
        if !directory {
            copy_file(s, &l, &r, upload, external, job, rx, &mut report)?;
            continue;
        }
        if upload {
            tree::ensure_dir(s, &r, job.resume)?;
            for entry in fs::read_dir(&l).map_err(err)? {
                job.check()?;
                let n = entry
                    .map_err(err)?
                    .file_name()
                    .into_string()
                    .map_err(|_| "非 UTF-8 名称")?;
                tree::valid(&n)?;
                stack.push((l.join(&n), r.join(n)));
            }
        } else {
            if !job.resume || !fs::symlink_metadata(&l).is_ok_and(|m| m.is_dir()) {
                fs::create_dir(&l).map_err(err)?
            }
            for n in tree::children(s, &r)? {
                stack.push((l.join(&n), r.join(n)))
            }
        }
    }
    Ok(())
}
#[tauri::command]
pub async fn transfer(
    state: State<'_, Files>,
    id: String,
    key: String,
    local: String,
    remote: String,
    name: String,
    upload: bool,
    external: Option<u64>,
    resume: bool,
    progress: Channel<(u64, u64, bool)>,
) -> Result<()> {
    tree::valid(&name)?;
    if !key.starts_with(&format!("{id}:")) || (!upload && external.is_some()) {
        return Err("无效文件名或任务".into());
    }
    let conn = state.get(&id)?;
    let (input, rx) = sync_channel(1);
    let job = Arc::new(Job {
        resume,
        pause: AtomicBool::new(false),
        cancel: AtomicBool::new(false),
        input,
    });
    state
        .jobs
        .lock()
        .map_err(err)?
        .insert(key.clone(), job.clone());
    let result = worker(move || {
        let s = conn.lock().map_err(err)?;
        let mut last = None;
        let mut sent = None;
        copy_tree(
            &s,
            PathBuf::from(local).join(&name),
            PathBuf::from(remote).join(name),
            upload,
            external,
            &job,
            &rx,
            |v| {
                last = Some(v);
                // Dropped files use requests for flow control. Never coalesce those.
                if v.2
                    || sent.is_none_or(|at: std::time::Instant| {
                        at.elapsed() >= Duration::from_millis(80)
                    })
                {
                    progress.send(v).map_err(err)?;
                    sent = Some(std::time::Instant::now());
                    last = None;
                }
                Ok(())
            },
        )?;
        if let Some(v) = last {
            progress.send(v).map_err(err)?;
        }
        Ok(())
    })
    .await;
    state.jobs.lock().map_err(err)?.remove(&key);
    result
}

#[test]
#[ignore = "run via tests/sftp.py"]
fn isolated_sftp() {
    let port = std::env::var("SFTP_FIXTURE_PORT").unwrap().parse().unwrap();
    let (session, pin) = handshake("127.0.0.1".into(), port).unwrap();
    session.userauth_password("fixture", "temporary").unwrap();
    let s = session.sftp().unwrap();
    let root = PathBuf::from(std::env::var("SFTP_FIXTURE_LOCAL").unwrap());
    let data: Vec<u8> = (0..650123).map(|i| i as u8).collect();
    let file = root.join("源.bin");
    fs::write(&file, &data).unwrap();
    let (input, rx) = sync_channel(1);
    let job = Job {
        resume: false,
        pause: AtomicBool::new(false),
        input,
        cancel: AtomicBool::new(false),
    };
    let remote = Path::new("/测试.bin");
    let download = root.join("out");
    assert!(listing(Some(&s), ".").unwrap().items.is_empty());
    copy_file(&s, &file, remote, true, None, &job, &rx, |_| Ok(())).unwrap();
    assert_eq!(listing(Some(&s), "/").unwrap().items[0].0, "测试.bin");
    assert!(copy_file(&s, &file, remote, true, None, &job, &rx, |_| Ok(())).is_err());
    copy_file(&s, &download, remote, false, None, &job, &rx, |_| Ok(())).unwrap();
    assert_eq!(fs::read(&download).unwrap(), data);
    assert!(copy_file(&s, &download, remote, false, None, &job, &rx, |_| Ok(())).is_err());
    let dropped = Path::new("/drop");
    copy_file(
        &s,
        &file,
        dropped,
        true,
        Some(data.len() as u64),
        &job,
        &rx,
        |(offset, _, next)| {
            if next {
                job.input
                    .send(
                        data[offset as usize..]
                            .iter()
                            .take(262144)
                            .copied()
                            .collect(),
                    )
                    .unwrap()
            }
            Ok(())
        },
    )
    .unwrap();
    let mut result = vec![];
    s.open(dropped).unwrap().read_to_end(&mut result).unwrap();
    assert_eq!(result, data);
    for upload in [true, false] {
        job.cancel.store(false, Ordering::Relaxed);
        let partial = root.join("partial");
        let temp = Path::new("/partial");
        let error = copy_file(
            &s,
            if upload { &file } else { &partial },
            if upload { temp } else { remote },
            upload,
            None,
            &job,
            &rx,
            |_| {
                job.cancel.store(true, Ordering::Relaxed);
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(error, "已取消");
        assert!(!partial.exists());
        assert!(s.stat(temp).is_err());
    }

    let mut job = job;
    job.cancel.store(false, Ordering::Relaxed);
    let src = root.join("source");
    let dest = root.join("dest");
    let r = PathBuf::from("/tree");
    fs::create_dir_all(src.join("nested/empty")).unwrap();
    fs::write(src.join("nested/data"), &data).unwrap();
    for upload in [true, false] {
        let local = if upload { src.clone() } else { dest.clone() };
        job.resume = false;
        let paused = copy_tree(
            &s,
            local.clone(),
            r.clone(),
            upload,
            None,
            &job,
            &rx,
            |_| {
                job.pause.store(true, Ordering::Relaxed);
                Ok(())
            },
        );
        assert_eq!(paused.unwrap_err(), "已暂停");
        job.pause.store(false, Ordering::Relaxed);
        job.resume = true;
        copy_tree(&s, local, r.clone(), upload, None, &job, &rx, |_| Ok(())).unwrap();
    }
    assert!(dest.join("nested/empty").is_dir());
    assert_eq!(fs::read(dest.join("nested/data")).unwrap(), data);
    fs::write(&download, b"mismatch").unwrap();
    assert!(
        copy_file(&s, &download, remote, false, None, &job, &rx, |_| Ok(()))
            .unwrap_err()
            .contains("拒绝续传")
    );
    assert_eq!(fs::read(&download).unwrap(), b"mismatch");
    let base = Path::new("/");
    tree::change(&s, base, "tree", "rename", "moved").unwrap();
    tree::change(&s, base, "moved", "chmod", "750").unwrap();
    assert_eq!(
        s.stat(Path::new("/moved")).unwrap().perm.unwrap() & 0o777,
        0o750
    );
    assert!(tree::change(&s, base, "moved", "delete", "").is_err());
    assert!(tree::change(&s, base, "moved", "rename", "../outside").is_err());
    tree::change(&s, base, "moved", "delete", "moved").unwrap();
    assert!(s.stat(Path::new("/moved")).is_err());

    let txt = Path::new("/sample.txt");
    s.create(txt)
        .unwrap()
        .write_all("原文\r\n".as_bytes())
        .unwrap();
    let old = edit(&s, "/", "sample.txt", None, None).unwrap();
    let next = "新内容\r\n".to_string();
    edit(&s, "/", "sample.txt", Some(old.clone()), Some(next.clone())).unwrap();
    assert!(edit(&s, "/", "sample.txt", Some(old), Some("conflict".into())).is_err());
    assert_eq!(read_text(&s, txt).unwrap().0, next);
    assert!(read_text(&s, remote).is_err());
    let profile = Profile {
        proxy: None,
        jump: None,
        id: "isolated".into(),
        host: "127.0.0.1".into(),
        port,
        user: "fixture".into(),
        key_path: root.join("temporary-key").to_string_lossy().into_owned(),
        pin,
    };
    let key =
        ssh_key::PrivateKey::random(&mut ssh_key::rand_core::OsRng, ssh_key::Algorithm::Ed25519)
            .unwrap()
            .public_key()
            .to_openssh()
            .unwrap();
    assert!(install_public(&s, &key).unwrap());
    assert!(!install_public(&s, &key).unwrap());
    let auth = Path::new("/.ssh/authorized_keys");
    s.create(auth).unwrap().write_all(b"# existing").unwrap();
    assert!(install_public(&s, &key).unwrap());
    assert!(read_text(&s, auth)
        .unwrap()
        .0
        .starts_with("# existing\nssh-ed25519 "));
    let fault = Path::new("/fault.bin");
    job.resume = false;
    assert!(copy_file(&s, &file, fault, true, None, &job, &rx, |_| Ok(())).is_err());
    assert!(!alive(&s));
    let fresh = reopen(&profile, false).unwrap();
    assert!(alive(&fresh));
    let size = fresh.stat(fault).unwrap().size.unwrap();
    assert!(size > 0 && size < data.len() as u64);
    job.resume = true;
    copy_file(&fresh, &file, fault, true, None, &job, &rx, |_| Ok(())).unwrap();
    let mut verified = Vec::new();
    fresh
        .open(fault)
        .unwrap()
        .read_to_end(&mut verified)
        .unwrap();
    assert_eq!(verified, data);
    println!(
        "SFTP resumed {size} of {} bytes after forced socket shutdown",
        data.len()
    );
}

const EDIT_MAX: u64 = 512 * 1024;
fn read_text(s: &Sftp, path: &Path) -> Result<(String, u32)> {
    let meta = s.lstat(path).map_err(err)?;
    if !meta.is_file() || meta.size.unwrap_or(u64::MAX) > EDIT_MAX {
        return Err("仅可编辑 512 KiB 以内的普通文件".into());
    }
    let mut buf = Vec::new();
    s.open(path)
        .map_err(err)?
        .take(EDIT_MAX + 1)
        .read_to_end(&mut buf)
        .map_err(err)?;
    if buf.len() as u64 > EDIT_MAX || buf.contains(&0) {
        return Err("不支持二进制或超限文件".into());
    }
    Ok((
        String::from_utf8(buf).map_err(|_| "仅支持 UTF-8 文本")?,
        meta.perm.ok_or("缺少文件权限")? & 0o777,
    ))
}
fn edit(
    s: &Sftp,
    dir: &str,
    name: &str,
    original: Option<String>,
    content: Option<String>,
) -> Result<String> {
    tree::valid(name)?;
    let path = Path::new(dir).join(name);
    let (current, mode) = read_text(s, &path)?;
    let Some(next) = content else {
        return Ok(current);
    };
    if original.as_ref() != Some(&current) {
        return Err("远端内容已变更，已拒绝覆盖，请复制草稿后重新打开".into());
    }
    if next.len() as u64 > EDIT_MAX || next.contains('\0') {
        return Err("非文本或超过 512 KiB".into());
    }
    if next == current {
        return Ok(next);
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(err)?
        .as_nanos();
    let temp = path.with_file_name(format!(".termnest-{stamp}.tmp"));
    let backup = temp.with_extension("bak");
    let mut file = s
        .open_mode(
            &temp,
            OpenFlags::CREATE | OpenFlags::EXCLUSIVE | OpenFlags::WRITE,
            0o600,
            OpenType::File,
        )
        .map_err(err)?;
    let save = || -> Result<()> {
        file.write_all(next.as_bytes()).map_err(err)?;
        file.close().map_err(err)?;
        if read_text(s, &temp)?.0 != next {
            return Err("临时文件写入校验失败".into());
        }
        s.setstat(
            &temp,
            ssh2::FileStat {
                perm: Some(mode),
                uid: None,
                gid: None,
                size: None,
                atime: None,
                mtime: None,
            },
        )
        .map_err(err)?;
        if read_text(s, &path)? != (current, mode) {
            return Err("远端内容或权限已变化，已取消保存".into());
        }
        // SFTP v3 servers may refuse overwrite. Keep the original until replacement succeeds.
        let rename = |a: &Path, b: &Path| {
            s.rename(a, b, Some(ssh2::RenameFlags::empty()))
                .map_err(err)
        };
        if tree::stat(s, &backup)?.is_some() {
            return Err("备份名称冲突".into());
        }
        rename(&path, &backup).map_err(|e| format!("{e}，请检查 {}", backup.display()))?;
        if let Err(e) = rename(&temp, &path) {
            if matches!(tree::stat(s, &path), Ok(None)) && rename(&backup, &path).is_ok() {
                return Err(format!("已还原原文件 {e}"));
            }
            return Err(format!("请检查目标和原文件备份 {} {e}", backup.display()));
        }
        s.unlink(&backup)
            .map_err(|e| format!("已保存，备份未删除 {} {e}", backup.display()))
    };
    if let Err(e) = save() {
        let _ = s.unlink(&temp);
        return Err(e);
    }
    Ok(next)
}
#[tauri::command]
pub async fn edit_remote(
    state: State<'_, Files>,
    id: String,
    dir: String,
    name: String,
    original: Option<String>,
    content: Option<String>,
) -> Result<String> {
    let conn = state.get(&id)?;
    worker(move || {
        let s = conn.lock().map_err(err)?;
        edit(&s, &dir, &name, original, content)
    })
    .await
}

// Operate only on the authenticated SFTP user's home, never on shell input.
fn install_public(s: &Sftp, key: &str) -> Result<bool> {
    use std::io::{Seek, SeekFrom};
    let public = ssh_key::PublicKey::from_openssh(key).map_err(err)?;
    let line = ssh_key::PublicKey::new(public.key_data().clone(), "")
        .to_openssh()
        .map_err(err)?;
    let blob = line.split_whitespace().nth(1).ok_or("无效公钥")?;
    let dir = s.realpath(Path::new(".")).map_err(err)?.join(".ssh");
    let missing = ssh2::ErrorCode::SFTP(2);
    if let Err(e) = s.lstat(&dir) {
        if e.code() != missing {
            return Err(err(e));
        }
        s.mkdir(&dir, 0o700).map_err(err)?;
    }
    let stat = s.lstat(&dir).map_err(err)?;
    if !stat.is_dir() || stat.perm.unwrap_or(0o777) & 0o022 != 0 {
        return Err("远程 .ssh 目录类型或权限不安全".into());
    }
    let path = dir.join("authorized_keys");
    let (mut file, before) = match s.lstat(&path) {
        Ok(_) => {
            let (old, perm) = read_text(s, &path)?;
            if perm & 0o022 != 0 {
                return Err("authorized_keys 允许其他用户写入，已停止".into());
            }
            if old.lines().any(|l| {
                !l.trim_start().starts_with('#') && l.split_whitespace().any(|v| v == blob)
            }) {
                return Ok(false);
            }
            let f = s
                .open_mode(
                    &path,
                    OpenFlags::WRITE | OpenFlags::APPEND,
                    0,
                    OpenType::File,
                )
                .map_err(err)?;
            (f, old)
        }
        Err(e) if e.code() == missing => (
            s.open_mode(
                &path,
                OpenFlags::CREATE | OpenFlags::EXCLUSIVE | OpenFlags::WRITE,
                0o600,
                OpenType::File,
            )
            .map_err(err)?,
            String::new(),
        ),
        Err(e) => return Err(err(e)),
    };
    if file.stat().map_err(err)?.size != Some(before.len() as u64) {
        return Err("远端文件已变化".into());
    }
    let newline = if before.is_empty() || before.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let add = format!("{newline}{line}\n");
    if before.len() + add.len() > EDIT_MAX as usize {
        return Err("远端公钥列表过大".into());
    }
    file.seek(SeekFrom::Start(before.len() as u64))
        .map_err(err)?;
    file.write_all(add.as_bytes()).map_err(err)?;
    file.close().map_err(err)?;
    if read_text(s, &path)?.0 != before + &add {
        return Err("写入后校验失败，请检查远端公钥列表".into());
    }
    Ok(true)
}
#[tauri::command]
pub async fn deploy_key(state: State<'_, Files>, id: String, key: String) -> Result<bool> {
    let remote = state.get(&id)?;
    worker(move || {
        let s = remote.lock().map_err(err)?;
        install_public(&s, &key)
    })
    .await
}
