use super::*;
#[path = "transfer_journal.rs"]
mod journal;
use journal::Journal;
use ring::rand::{SecureRandom, SystemRandom};
use rusty_s3::actions::{CompleteMultipartUploadResponse, CreateMultipartUpload};
use std::path::Path;
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{Seek, SeekFrom},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};
use tempfile::NamedTempFile;

#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, Arc<Handle>>>);
struct Handle {
    marker: Option<PathBuf>,
    pause: AtomicBool,
    job: Mutex<Job>,
}
impl Jobs {
    pub fn clear(&self) {
        for (_, v) in self.0.lock().unwrap().drain() {
            v.pause.store(true, Ordering::Release);
            tauri::async_runtime::spawn_blocking(move || {
                if let Ok(j) = v.job.lock() {
                    if j.journal.is_none() {
                        j.abort()
                    }
                }
            });
        }
    }
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Node {
    local: PathBuf,
    parent: String,
    name: String,
    folder: bool,
    size: u64,
}
impl Node {
    fn key(&self) -> String {
        if self.parent.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.parent, self.name)
        }
    }
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Partial {
    file: Option<PathBuf>,
    #[serde(skip)]
    tmp: Option<NamedTempFile>,
    upload: String,
    tags: Vec<String>,
    offset: u64,
    version: Option<String>,
    checked: bool,
}
struct Job {
    journal: Option<Journal>,
    r: Request,
    up: bool,
    root: PathBuf,
    queue: VecDeque<Node>,
    part: Partial,
    done: usize,
    id: String,
}
#[derive(serde::Serialize, Clone)]
pub struct Tick {
    name: String,
    done: usize,
    offset: u64,
    size: u64,
}
struct Monitor<'a> {
    pause: &'a AtomicBool,
    out: &'a dyn Fn(Tick) -> Result<()>,
    last: Instant,
    done: usize,
}
impl Monitor<'_> {
    fn check(&self) -> Result<()> {
        if self.pause.load(Ordering::Acquire) {
            return Err("已暂停".into());
        }
        Ok(())
    }
    fn report(&mut self, n: &Node, offset: u64) -> Result<()> {
        self.check()?;
        if self.last.elapsed().as_millis() >= 100 || offset == n.size || (cfg!(test) && offset > 0)
        {
            self.last = Instant::now();
            (self.out)(Tick {
                name: n.name.clone(),
                offset,
                size: n.size,
                done: self.done,
            })?;
        }
        Ok(())
    }
    fn copy(
        &mut self,
        n: &Node,
        mut src: impl Read,
        mut dst: impl Write,
        mut pos: u64,
    ) -> Result<()> {
        let mut buf = vec![0; 128 * 1024];
        loop {
            self.check()?;
            let len = src.read(&mut buf).map_err(|_| "传输读取中断")?;
            if len == 0 {
                break;
            }
            pos += len as u64;
            if pos > n.size {
                return Err("源文件长度发生变化".into());
            }
            dst.write_all(&buf[..len]).map_err(err)?;
            self.report(n, pos)?;
        }
        if pos != n.size {
            return Err("文件未传完，请继续".into());
        }
        Ok(())
    }
}
fn http() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(err)
}
fn send(req: reqwest::blocking::RequestBuilder) -> Result<reqwest::blocking::Response> {
    let res = req.send().map_err(|_| "S3 传输中断")?;
    if !res.status().is_success() {
        return Err(format!("S3 {}", res.status()));
    }
    Ok(res)
}
const TTL: Duration = Duration::from_secs(600);
fn version(p: &mut Partial, v: String) -> Result<()> {
    if p.version.as_ref().is_some_and(|old| old != &v) {
        return Err("源文件已更改，请取消并重新传输".into());
    }
    p.version = Some(v);
    Ok(())
}
fn local_name(path: &Path) -> Result<String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("文件名需要 UTF-8")?;
    tree::valid(name)?;
    if name.chars().any(char::is_control) {
        return Err("文件名包含控制字符".into());
    }
    Ok(name.into())
}
fn safe(root: &Path, path: &Path) -> Result<()> {
    let mut at = root.to_owned();
    for part in path.strip_prefix(root).map_err(err)?.components() {
        at.push(part);
        if at.is_symlink() {
            return Err("不跟随符号链接".into());
        }
    }
    Ok(())
}
impl Job {
    fn new(
        r: Request,
        up: bool,
        local: PathBuf,
        folder: bool,
        size: u64,
        id: String,
    ) -> Result<Self> {
        validate(&r)?;
        if !matches!(r.kind.as_str(), "FTP" | "FTPS" | "S3") {
            return Err("协议不支持".into());
        }
        let name = if up {
            local_name(&local)?
        } else {
            tree::valid(&r.name)?;
            r.name.clone()
        };
        let root = local.parent().ok_or("无效本地路径")?.to_owned();
        let parent = r.path.clone();
        Ok(Self {
            journal: None,
            up,
            root,
            r,
            id,
            queue: VecDeque::from([Node {
                local,
                name,
                parent,
                folder,
                size,
            }]),
            part: Partial::default(),
            done: 0,
        })
    }
    fn request(&self, n: &Node, op: &str) -> Request {
        let mut r = self.r.clone();
        r.op = op.into();
        r.path = n.parent.clone();
        r.name = n.name.clone();
        r
    }
    fn forget(&self) {
        if let Some(j) = &self.journal {
            j.remove(&self.id)
        }
    }
    fn save(&self, p: &Partial) -> Result<()> {
        if let Some(j) = &self.journal {
            j.write(self, p)?
        }
        Ok(())
    }
    fn abort(&self) {
        self.forget();
        if let Some(path) = &self.part.file {
            let _ = fs::remove_file(path);
        }
        if !self.up {
            return;
        }
        if let Some(n) = self.queue.front() {
            if self.r.kind != "S3" && self.part.checked && !n.folder {
                if let Ok(mut f) = ftp(&self.request(n, "delete")) {
                    let _ = f.rm(format!(".termnest-{}.part", self.id));
                }
            } else if !self.part.upload.is_empty() {
                if let (Ok((b, c)), Ok(client)) = (s3(&self.r), http()) {
                    let _ = send(
                        client.delete(
                            b.abort_multipart_upload(Some(&c), &n.key(), &self.part.upload)
                                .sign(TTL),
                        ),
                    );
                }
            }
        }
    }
    fn expand(&self, n: &Node, m: &Monitor) -> Result<Vec<Node>> {
        let parent = n.key();
        if parent.split('/').count() > 96 {
            return Err("目录层数超过 96".into());
        }
        let mut children = vec![];
        if self.up {
            for entry in fs::read_dir(&n.local).map_err(err)? {
                m.check()?;
                let e = entry.map_err(err)?;
                let t = e.file_type().map_err(err)?;
                if !t.is_file() && !t.is_dir() {
                    continue;
                }
                let local = e.path();
                children.push(Node {
                    name: local_name(&local)?,
                    local,
                    folder: t.is_dir(),
                    size: e.metadata().map_err(err)?.len(),
                    parent: parent.clone(),
                });
            }
            let r = self.request(n, "list");
            if let Some(existing) = run(r)?.iter().find(|v| v.name == n.name) {
                if !existing.dir {
                    return Err("目录与远端文件重名".into());
                }
            } else {
                run(self.request(n, "mkdir"))?;
            }
        } else {
            let mut r = self.request(n, "list");
            r.path = parent.clone();
            for e in run(r)? {
                m.check()?;
                tree::valid(&e.name)?;
                children.push(Node {
                    local: n.local.join(&e.name),
                    name: e.name,
                    parent: parent.clone(),
                    size: e.size,
                    folder: e.dir,
                })
            }
            if !n.local.is_dir() {
                fs::create_dir(&n.local).map_err(err)?
            }
        }
        Ok(children)
    }
    fn execute(&mut self, pause: &AtomicBool, out: &dyn Fn(Tick) -> Result<()>) -> Result<()> {
        let mut m = Monitor {
            pause,
            out,
            last: Instant::now() - Duration::from_secs(1),
            done: self.done,
        };
        while let Some(n) = self.queue.front().cloned() {
            m.check()?;
            safe(&self.root, &n.local)?;
            if n.folder {
                let children = self.expand(&n, &m)?;
                self.queue.extend(children);
            } else {
                let r = self.request(&n, "list");
                validate(&r)?;
                if self.up {
                    let info = fs::metadata(&n.local).map_err(err)?;
                    if !info.is_file() || info.len() != n.size {
                        return Err("本机文件已变化".into());
                    }
                    version(
                        &mut self.part,
                        format!("{:?}", info.modified().map_err(err)?),
                    )?;
                    if !self.part.checked {
                        if run(r.clone())?.iter().any(|e| e.name == n.name) {
                            return Err(format!("远端已存在 {}", n.name));
                        }
                        self.part.checked = true;
                    }
                } else {
                    if n.local.try_exists().map_err(err)? {
                        return Err(format!("本机已存在 {}", n.name));
                    }
                    if self.part.tmp.is_none() {
                        let mut tmp = if let Some(path) = &self.part.file {
                            safe(&self.root, path)?;
                            let file = fs::OpenOptions::new()
                                .read(true)
                                .write(true)
                                .open(path)
                                .map_err(err)?;
                            if !file.metadata().map_err(err)?.is_file() {
                                return Err("下载临时文件无效".into());
                            }
                            NamedTempFile::from_parts(
                                file,
                                tempfile::TempPath::try_from_path(path).map_err(err)?,
                            )
                        } else {
                            NamedTempFile::new_in(n.local.parent().unwrap()).map_err(err)?
                        };
                        if self.journal.is_some() {
                            tmp.disable_cleanup(true);
                            self.part.file = Some(tmp.path().to_owned())
                        }
                        self.part.tmp = Some(tmp);
                    }
                    self.part.offset = self
                        .part
                        .tmp
                        .as_mut()
                        .unwrap()
                        .seek(SeekFrom::End(0))
                        .map_err(err)?;
                }
                m.report(&n, self.part.offset)?;
                self.save(&self.part)?;
                let mut part = std::mem::take(&mut self.part);
                let checkpoint = |p: &Partial| self.save(p);
                let result = if r.kind != "S3" {
                    ftp_file(&r, &n, &mut part, &mut m, self.up, &self.id, &checkpoint)
                } else {
                    s3_file(&r, &n, &mut part, &mut m, self.up, &checkpoint)
                };
                self.part = part;
                result?;
                if let Some(f) = self.part.tmp.take() {
                    f.persist_noclobber(&n.local).map_err(|e| err(e.error))?;
                }
                self.done += 1;
                m.done = self.done;
            }
            self.queue.pop_front();
            self.part = Partial::default();
            self.save(&self.part)?;
        }
        Ok(())
    }
}
fn ftp_file(
    r: &Request,
    n: &Node,
    p: &mut Partial,
    m: &mut Monitor,
    up: bool,
    id: &str,
    checkpoint: &dyn Fn(&Partial) -> Result<()>,
) -> Result<()> {
    let mut f = ftp(r)?;
    if up {
        let tmp = format!(".termnest-{id}.part");
        let mut file = File::open(&n.local).map_err(err)?;
        let offset = f.size(&tmp).unwrap_or(0) as u64;
        if offset > 0 {
            m.report(n, offset)?;
        }
        if offset > n.size {
            return Err("远端临时文件长度异常".into());
        }
        if offset > 0 {
            file.seek(SeekFrom::Start(offset)).map_err(err)?;
        }
        if offset < n.size || n.size == 0 {
            if offset > 0 {
                f.resume_transfer(offset as usize).map_err(err)?
            }
            let mut stream = f.put_with_stream(&tmp).map_err(err)?;
            m.copy(n, file, &mut stream, offset)?;
            stream.finish().map_err(err)?;
        }
        if f.size(&n.name).is_ok() {
            return Err("远端已有同名文件".into());
        }
        f.rename(&tmp, &n.name).map_err(err)?;
    } else {
        if let Ok(time) = f.mdtm(&n.name) {
            version(p, time.to_string())?
        }
        if let Ok(size) = f.size(&n.name) {
            if size as u64 != n.size {
                return Err("远端文件大小已变化".into());
            }
        }
        if p.offset > 0 {
            if p.offset == n.size {
                return Ok(());
            }
            f.resume_transfer(p.offset as usize).map_err(err)?;
        }
        checkpoint(p)?;
        let mut stream = f.retr_as_stream(&n.name).map_err(err)?;
        m.copy(n, &mut stream, p.tmp.as_mut().unwrap(), p.offset)?;
        stream.finish().map_err(err)?;
    }
    Ok(())
}
fn s3_file(
    r: &Request,
    n: &Node,
    p: &mut Partial,
    m: &mut Monitor,
    up: bool,
    checkpoint: &dyn Fn(&Partial) -> Result<()>,
) -> Result<()> {
    let (b, c) = s3(r)?;
    let creds = Some(&c);
    let key = n.key();
    let client = http()?;
    if !up {
        let mut get = client.get(b.get_object(creds, &key).sign(TTL));
        if p.offset > 0 {
            if p.offset == n.size {
                return Ok(());
            }
            get = get.header("Range", format!("bytes={}-", p.offset));
            if let Some(tag) = &p.version {
                get = get.header("If-Match", tag)
            }
        }
        let res = send(get)?;
        if p.offset > 0
            && (res.status().as_u16() != 206
                || !res
                    .headers()
                    .get("content-range")
                    .and_then(|h| h.to_str().ok())
                    .is_some_and(|v| v.starts_with(&format!("bytes {}-", p.offset))))
        {
            return Err("服务端未正确响应 Range".into());
        }
        if let Some(tag) = res.headers().get("etag") {
            version(p, tag.to_str().map_err(err)?.into())?
        }
        checkpoint(p)?;
        return m.copy(n, res, p.tmp.as_mut().unwrap(), p.offset);
    }
    let mut file = File::open(&n.local).map_err(err)?;
    const CHUNK: u64 = 8 * 1024 * 1024;
    if n.size <= CHUNK {
        send(
            client
                .put(b.put_object(creds, &key).sign(TTL))
                .header("If-None-Match", "*")
                .body(file),
        )?;
        return Ok(());
    }
    if p.upload.is_empty() {
        let xml = send(client.post(b.create_multipart_upload(creds, &key).sign(TTL)))?
            .text()
            .map_err(|_| "分片初始化失败")?;
        p.upload = CreateMultipartUpload::parse_response(&xml)
            .map_err(err)?
            .upload_id()
            .into();
        checkpoint(p)?;
    }

    let chunk = CHUNK.max(n.size.div_ceil(10000));
    while p.offset < n.size {
        m.check()?;
        let len = chunk.min(n.size - p.offset);
        let action = b.upload_part(creds, &key, (p.tags.len() + 1) as u16, &p.upload);
        file.seek(SeekFrom::Start(p.offset)).map_err(err)?;
        let data = reqwest::blocking::Body::sized(file.try_clone().map_err(err)?.take(len), len);
        let res = send(client.put(action.sign(TTL)).body(data))?;
        p.tags.push(
            res.headers()
                .get("etag")
                .ok_or("缺少分片 ETag")?
                .to_str()
                .map_err(err)?
                .to_owned(),
        );
        p.offset += len;
        checkpoint(p)?;
        m.report(n, p.offset)?;
    }
    m.check()?;
    let action =
        b.complete_multipart_upload(creds, &key, &p.upload, p.tags.iter().map(String::as_str));
    let url = action.sign(TTL);
    let xml = send(
        client
            .post(url)
            .header("If-None-Match", "*")
            .body(action.body()),
    )?
    .text()
    .map_err(|_| "分片合并失败")?;
    CompleteMultipartUploadResponse::parse(&xml).map_err(err)?;
    Ok(())
}
#[tauri::command]
pub async fn storage_add(
    app: tauri::AppHandle,
    state: State<'_, Jobs>,
    request: Request,
    persist: bool,
    up: bool,
    folder: bool,
    size: u64,
) -> Result<Vec<(String, String)>> {
    let paths = if up {
        let picker = rfd::AsyncFileDialog::new();
        if folder {
            picker
                .pick_folder()
                .await
                .into_iter()
                .map(|v| v.path().to_owned())
                .collect::<Vec<_>>()
        } else {
            picker
                .pick_files()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|v| v.path().to_owned())
                .collect()
        }
    } else {
        tree::valid(&request.name)?;
        vec![app.path().download_dir().map_err(err)?.join(&request.name)]
    };
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(err)?
        .join("queue18");
    let jobs = tauri::async_runtime::spawn_blocking(move || {
        let mut items = Vec::new();
        for path in paths {
            let mut id = [0; 16];
            SystemRandom::new()
                .fill(&mut id)
                .map_err(|_| "任务初始化失败")?;
            let id = format!(
                "{}-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(err)?
                    .as_nanos(),
                STANDARD_NO_PAD.encode(id).replace('/', "_")
            );
            let len = if up {
                fs::symlink_metadata(&path).map_err(err)?.len()
            } else {
                size
            };
            let job = Job::new(request.clone(), up, path, folder, len, id)?;
            items.push(job)
        }
        if persist {
            for idx in 0..items.len() {
                match Journal::create(&dir, &items[idx]) {
                    Ok(j) => items[idx].journal = Some(j),
                    Err(e) => {
                        for item in &items {
                            item.forget()
                        }
                        return Err(e);
                    }
                }
            }
        }
        Ok::<_, String>(items)
    })
    .await
    .map_err(err)??;
    let mut map = state.0.lock().unwrap();
    Ok(jobs
        .into_iter()
        .map(|job| {
            let pair = (job.id.clone(), job.queue[0].name.clone());
            map.insert(
                job.id.clone(),
                Arc::new(Handle {
                    marker: job.journal.as_ref().map(|j| j.path.with_extension("pause")),
                    pause: AtomicBool::new(false),
                    job: Mutex::new(job),
                }),
            );
            pair
        })
        .collect())
}
#[tauri::command]
pub async fn storage_run(state: State<'_, Jobs>, id: String, out: Channel<Tick>) -> Result<usize> {
    let h = state
        .0
        .lock()
        .unwrap()
        .get(&id)
        .cloned()
        .ok_or("找不到任务")?;
    h.pause.store(false, Ordering::Release);
    let count = tauri::async_runtime::spawn_blocking(move || {
        let mut job = h.job.try_lock().map_err(|_| "正在传输")?;
        if let Some(path) = &h.marker {
            let _ = fs::remove_file(path);
        }
        job.execute(&h.pause, &|tick| out.send(tick).map_err(err))?;
        job.forget();
        Ok::<_, String>(job.done)
    })
    .await
    .map_err(err)??;
    state.0.lock().unwrap().remove(&id);
    Ok(count)
}
#[tauri::command]
pub async fn storage_stop(state: State<'_, Jobs>, id: String, cancel: bool) -> Result<()> {
    let h = {
        let mut map = state.0.lock().unwrap();
        if cancel {
            map.remove(&id)
        } else {
            map.get(&id).cloned()
        }
    };
    if let Some(h) = h {
        h.pause.store(true, Ordering::Release);
        tauri::async_runtime::spawn_blocking(move || {
            if cancel {
                h.job.lock().map_err(err)?.abort()
            } else if let Some(path) = &h.marker {
                fs::write(path, []).map_err(err)?
            }
            Ok::<_, String>(())
        })
        .await
        .map_err(err)??;
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn roundtrip(mut r: Request) {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let base = from.path().join("tree");
    fs::create_dir_all(base.join("nested")).unwrap();
    fs::create_dir(base.join("empty")).unwrap();
    let content = (0..(18 * 1024 * 1024 + 73))
        .map(|i| (i % 251) as u8)
        .collect::<Vec<_>>();
    fs::write(base.join("nested/data.bin"), &content).unwrap();
    fs::write(base.join("note"), "ok").unwrap();
    r.name = "tree".into();
    for up in [true, false] {
        let mut j = Job::new(
            r.clone(),
            up,
            if up {
                base.clone()
            } else {
                to.path().join("tree")
            },
            true,
            0,
            "isolated16".into(),
        )
        .unwrap();
        let path = from.path().join("fixture.tnq");
        j.journal = Some(Journal::new(path.clone(), &[42; 32]).unwrap());
        let pause = AtomicBool::new(false);
        let interrupted = j.execute(&pause, &|t| {
            if t.name == "data.bin" && t.offset > 0 && t.offset < t.size {
                pause.store(true, Ordering::Release);
            }
            Ok(())
        });
        assert_eq!(interrupted.unwrap_err(), "已暂停");
        pause.store(false, Ordering::Release);
        if !up {
            assert!(
                j.part.offset > 0
                    || j.part
                        .tmp
                        .as_ref()
                        .unwrap()
                        .as_file()
                        .metadata()
                        .unwrap()
                        .len()
                        > 0
            )
        }
        if up && r.kind == "S3" {
            assert_eq!(j.part.tags.len(), 1)
        }
        drop(j);
        assert!(!String::from_utf8_lossy(&fs::read(&path).unwrap()).contains("fixturepass"));
        assert!(Journal::new(path.clone(), &[41; 32])
            .unwrap()
            .read("isolated16")
            .is_err());
        // A fresh process must not depend on open file handles or in-memory offsets.
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "storage::transfer::resume_fixture"])
            .env("TN_RESUME_FIXTURE", &path)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(!path.exists());
    }
    assert!(to.path().join("tree/empty").is_dir());
    assert!(fs::read(to.path().join("tree/nested/data.bin")).unwrap() == content);
}

#[cfg(test)]
pub(super) fn single(r: Request, dir: &Path, up: bool) -> Result<()> {
    tree::valid(&r.name)?;
    let work = tempfile::tempdir().map_err(err)?;
    let local = if up { work.path() } else { dir }.join(&r.name);
    if up {
        fs::write(&local, b"abc").map_err(err)?
    }
    Job::new(r, up, local, false, 3, "fixture".into())?
        .execute(&AtomicBool::new(false), &|_| Ok(()))
}

#[derive(serde::Serialize)]
pub struct Restored {
    id: String,
    label: String,
    up: bool,
    paused: bool,
}
#[tauri::command]
pub async fn storage_restore(
    app: tauri::AppHandle,
    state: State<'_, Jobs>,
) -> Result<(Vec<Restored>, usize)> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(err)?
        .join("queue18");
    let (items, failed) = tauri::async_runtime::spawn_blocking(move || journal::load(&dir))
        .await
        .map_err(err)??;
    let mut map = state.0.lock().unwrap();
    let mut rows = vec![];
    for (job, paused) in items {
        if map.contains_key(&job.id) {
            continue;
        }
        rows.push(Restored {
            id: job.id.clone(),
            up: job.up,
            paused,
            label: format!("{} · {} · {}", job.r.kind, job.r.host, job.queue[0].name),
        });
        map.insert(
            job.id.clone(),
            Arc::new(Handle {
                marker: job.journal.as_ref().map(|j| j.path.with_extension("pause")),
                pause: AtomicBool::new(paused),
                job: Mutex::new(job),
            }),
        );
    }
    Ok((rows, failed))
}

#[test]
#[ignore = "child process of isolated_storage"]
fn resume_fixture() {
    let path = PathBuf::from(std::env::var_os("TN_RESUME_FIXTURE").unwrap());
    let pause = AtomicBool::new(false);
    let mut j = Journal::new(path, &[42; 32])
        .unwrap()
        .read("isolated16")
        .unwrap();
    j.execute(&pause, &|_| Ok(())).unwrap();
    assert_eq!(j.done, 2);
    j.forget();
}
