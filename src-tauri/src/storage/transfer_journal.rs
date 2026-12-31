use super::*;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use sha2::{Digest, Sha256};

pub(super) struct Journal {
    pub path: PathBuf,
    key: LessSafeKey,
}
fn entry(id: &str) -> Result<crate::vault::Entry> {
    let account = format!("{:x}", Sha256::digest(format!("storage-resume-v1/{id}")));
    crate::vault::Entry::new("dev.termnest.client", &account).map_err(err)
}
impl Journal {
    pub fn new(path: PathBuf, key: &[u8]) -> Result<Self> {
        Ok(Self {
            path,
            key: LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(err)?),
        })
    }
    pub fn create(dir: &Path, job: &Job) -> Result<Self> {
        fs::create_dir_all(dir).map_err(err)?;
        let mut bytes = Zeroizing::new([0; 32]);
        SystemRandom::new().fill(&mut *bytes).map_err(err)?;
        let j = Self::new(dir.join(format!("{}.tnq", job.id)), &*bytes)?;
        let item = entry(&job.id)?;
        item.set_password(&Zeroizing::new(STANDARD_NO_PAD.encode(*bytes)))
            .map_err(err)?;
        if let Err(e) = j.write(job, &job.part) {
            let _ = item.delete_credential();
            return Err(e);
        }
        Ok(j)
    }
    pub fn write(&self, j: &Job, p: &Partial) -> Result<()> {
        let mut data = Zeroizing::new(
            serde_json::to_vec(&(&j.r, j.up, &j.root, &j.queue, p, j.done, &j.id)).map_err(err)?,
        );
        let mut nonce = [0; 12];
        SystemRandom::new().fill(&mut nonce).map_err(err)?;
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(j.id.as_bytes()),
                &mut *data,
            )
            .map_err(err)?;
        let mut file = NamedTempFile::new_in(self.path.parent().unwrap()).map_err(err)?;
        file.write_all(&nonce)
            .and_then(|_| file.write_all(&data))
            .and_then(|_| file.as_file().sync_all())
            .map_err(err)?;
        file.persist(&self.path).map_err(err)?;
        Ok(())
    }
    pub fn read(self, id: &str) -> Result<Job> {
        let mut data = Zeroizing::new(fs::read(&self.path).map_err(err)?);
        if data.len() < 28 {
            return Err("队列文件不完整".into());
        }
        let (nonce, body) = data.split_at_mut(12);
        let plain = self
            .key
            .open_in_place(
                Nonce::try_assume_unique_for_key(nonce).map_err(err)?,
                Aad::from(id.as_bytes()),
                body,
            )
            .map_err(|_| "队列校验失败")?;
        let (r, up, root, queue, part, done, id) = serde_json::from_slice(plain).map_err(err)?;
        Ok(Job {
            r,
            up,
            root,
            queue,
            part,
            done,
            id,
            journal: Some(self),
        })
    }
    pub fn remove(&self, id: &str) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.path.with_extension("pause"));
        #[cfg(not(test))]
        if let Ok(e) = entry(id) {
            let _ = e.delete_credential();
        }
        #[cfg(test)]
        let _ = id;
    }
}
pub(super) fn load(dir: &Path) -> Result<(Vec<(Job, bool)>, usize)> {
    if !dir.try_exists().map_err(err)? {
        return Ok((vec![], 0));
    }
    let mut paths = fs::read_dir(dir)
        .map_err(err)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "tnq") && !p.is_symlink())
        .collect::<Vec<_>>();
    paths.sort();
    let mut result = vec![];
    let mut failed = 0;
    for path in paths {
        let paused = path.with_extension("pause").exists();
        let Ok(job) = load_one(path) else {
            failed += 1;
            continue;
        };
        if job.queue.is_empty() {
            job.forget()
        } else {
            result.push((job, paused))
        }
    }
    Ok((result, failed))
}
fn load_one(path: PathBuf) -> Result<Job> {
    let id = path.file_stem().unwrap().to_string_lossy().to_string();
    let key = Zeroizing::new(
        entry(&id)?
            .get_password()
            .map_err(|_| "未能读取传输密钥，请解锁钥匙串后重新启动")?,
    );

    let job = Journal::new(
        path,
        &Zeroizing::new(STANDARD_NO_PAD.decode(key.as_bytes()).map_err(err)?),
    )?
    .read(&id)?;
    Ok(job)
}
