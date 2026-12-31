use super::*;
use ssh2::{FileStat, RenameFlags, Sftp};
use std::path::{Path, PathBuf};

pub fn valid(name: &str) -> Result<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\', ':', '\0'])
        || name.ends_with(['.', ' '])
    {
        return Err(format!("不安全或不可移植的文件名 {name:?}"));
    }
    #[cfg(windows)]
    {
        let base = name.split('.').next().unwrap().trim().to_ascii_uppercase();
        if matches!(base.as_str(), "CON" | "NUL" | "PRN" | "AUX")
            || base.starts_with("COM")
            || base.starts_with("LPT")
        {
            if base.len() == 3 || base[3..].chars().all(char::is_numeric) {
                return Err("Windows 保留文件名".into());
            }
        }
    }
    Ok(())
}
pub fn stat(s: &Sftp, p: &Path) -> Result<Option<FileStat>> {
    match s.lstat(p) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.code() == ssh2::ErrorCode::SFTP(2) => Ok(None),
        Err(e) => Err(err(e)),
    }
}
pub fn children(s: &Sftp, path: &Path) -> Result<Vec<String>> {
    s.readdir(path)
        .map_err(err)?
        .into_iter()
        .map(|(p, _)| {
            let n = p
                .strip_prefix(path)
                .map_err(err)?
                .to_str()
                .ok_or("非 UTF-8 名称")?;
            valid(n)?;
            Ok(n.to_string())
        })
        .collect()
}
pub fn ensure_dir(s: &Sftp, p: &Path, resume: bool) -> Result<()> {
    if resume && stat(s, p)?.is_some_and(|m| m.is_dir()) {
        return Ok(());
    }
    s.mkdir(p, 0o700).map_err(err)
}
fn remove(s: &Sftp, path: PathBuf) -> Result<()> {
    let mut stack = vec![(path, false)];
    while let Some((p, visited)) = stack.pop() {
        if visited {
            s.rmdir(&p).map_err(err)?;
            continue;
        }
        let meta = s.lstat(&p).map_err(err)?;
        if meta.is_dir() {
            let names = children(s, &p)?;
            stack.push((p.clone(), true));
            for n in names {
                stack.push((p.join(n), false))
            }
        } else {
            s.unlink(&p).map_err(err)?
        }
    }
    Ok(())
}
pub fn change(s: &Sftp, dir: &Path, name: &str, op: &str, value: &str) -> Result<()> {
    valid(name)?;
    let path = dir.join(name);
    match op {
        "mkdir" => ensure_dir(s, &path, false),
        "merge" => ensure_dir(s, &path, true),
        "rename" => {
            valid(value)?;
            let dest = dir.join(value);
            if stat(s, &dest)?.is_some() {
                return Err("目标已存在".into());
            }
            s.rename(&path, &dest, Some(RenameFlags::empty()))
                .map_err(err)
        }
        "delete" if name == value => remove(s, path),
        "chmod" => {
            let meta = s.lstat(&path).map_err(err)?;
            if !(meta.is_dir() || meta.is_file())
                || value.len() != 3
                || !value.bytes().all(|b| matches!(b, b'0'..=b'7'))
            {
                return Err("仅支持普通文件或目录的三位八进制权限".into());
            }
            s.setstat(
                &path,
                FileStat {
                    perm: Some(u32::from_str_radix(value, 8).map_err(err)?),
                    uid: None,
                    gid: None,
                    size: None,
                    atime: None,
                    mtime: None,
                },
            )
            .map_err(err)
        }
        _ => Err("操作无效或删除确认名称不一致".into()),
    }
}
