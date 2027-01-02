// Separate authenticated file. Never serialize SSH passwords to the webview.
use super::*;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;
#[derive(Deserialize)]
pub struct Target {
    profile: Profile,
    stored: bool,
    previous: Option<String>,
    choice: Option<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    version: String,
    side: String,
}
#[derive(Serialize, Deserialize)]
struct Record {
    host: String,
    user: String,
    port: u16,
    pin: String,
    version: String,
    password: String,
}
impl Drop for Record {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}
#[derive(Serialize, Default)]
pub struct Report {
    uploaded: usize,
    restored: Vec<String>,
    versions: HashMap<String, String>,
    conflicts: HashMap<String, String>,
}
fn revision() -> Result<String> {
    let mut bytes = [0; 16];
    SystemRandom::new().fill(&mut bytes).map_err(err)?;
    Ok(STANDARD_NO_PAD.encode(bytes))
}

fn read(p: &Profile) -> Result<Zeroizing<String>> {
    let result = if p.pin.is_empty() {
        p.imported_entry()?.get_password()
    } else {
        match p.entry()?.get_password() {
            Err(keyring::Error::NoEntry) => p.imported_entry()?.get_password(),
            other => other,
        }
    };
    result
        .map(Zeroizing::new)
        .map_err(|_| "无法读取系统凭据库，密码未上传".into())
}
fn reconcile(
    targets: &[Target],
    records: &mut Vec<Record>,
    get: impl Fn(&Profile) -> Result<Zeroizing<String>>,
) -> Result<Report> {
    let mut report = Report::default();
    let mut seen = std::collections::HashSet::new();
    for t in targets {
        let p = &t.profile;
        if p.id.is_empty()
            || p.host.is_empty()
            || p.user.is_empty()
            || p.port == 0
            || !p.key_path.is_empty()
            || p.proxy.is_some()
            || p.jump.is_some()
            || !seen.insert((&p.host, p.port, &p.user))
        {
            return Err("密码同步目标重复或无效".into());
        }
        let index = records
            .iter()
            .position(|r| r.host == p.host && r.user == p.user && r.port == p.port);
        if let Some(i) = index {
            let r = &records[i];
            if !r.pin.is_empty() && !p.pin.is_empty() && r.pin != p.pin {
                return Err(format!("{} 的主机指纹不同，已停止密码同步", p.host));
            }
        }
        if !t.stored {
            if let Some(i) = index {
                report.restored.push(p.id.clone());
                report
                    .versions
                    .insert(p.id.clone(), records[i].version.clone());
            }
            continue;
        }
        let password = get(p)?;
        if password.is_empty() {
            return Err("不能同步空密码".into());
        }
        if let Some(i) = index {
            let r = &records[i];
            let side = t
                .choice
                .as_ref()
                .filter(|c| c.version == r.version)
                .map(|c| c.side.as_str());
            if r.password == *password {
                report.versions.insert(p.id.clone(), r.version.clone());
                continue;
            }
            if side == Some("remote") {
                report.restored.push(p.id.clone());
                report.versions.insert(p.id.clone(), r.version.clone());
                continue;
            }
            if side != Some("local") && t.previous.as_ref() != Some(&r.version) {
                report.conflicts.insert(p.id.clone(), r.version.clone());
                continue;
            }
        }
        let version = revision()?;
        report.versions.insert(p.id.clone(), version.clone());
        let item = Record {
            host: p.host.clone(),
            user: p.user.clone(),
            port: p.port,
            pin: p.pin.clone(),
            version,
            password: password.to_string(),
        };
        if let Some(i) = index {
            records[i] = item
        } else {
            records.push(item)
        }
        report.uploaded += 1;
    }
    Ok(report)
}
fn exchange(url: &str, user: &str, token: &str, targets: Vec<Target>) -> Result<Report> {
    exchange_with(targets, |body, tag| {
        dav(url, user, token, body, tag, DavFile::Passwords)
    })
}
fn exchange_with(
    targets: Vec<Target>,
    mut request: impl FnMut(Option<&str>, &str) -> Result<Snapshot>,
) -> Result<Report> {
    let (mut records, etag) = match request(None, "") {
        Ok(snapshot) => {
            let data = Zeroizing::new(snapshot.data.ok_or("密码库为空")?);
            let records: Vec<Record> = serde_json::from_str(&data).map_err(|_| "密码库格式错误")?;
            (records, Some(snapshot.etag))
        }
        Err(e) if e.starts_with("WebDAV 404：") => (vec![], None),
        Err(e) => return Err(e),
    };
    let mut seen = std::collections::HashSet::new();
    for r in &records {
        if r.password.is_empty() || r.version.is_empty() || !seen.insert((&r.host, r.port, &r.user))
        {
            return Err("密码库存在空值或重复目标".into());
        }
    }
    let result = reconcile(&targets, &mut records, read)?;
    if !result.conflicts.is_empty() {
        return Ok(Report {
            conflicts: result.conflicts,
            ..Report::default()
        });
    }
    if result.uploaded > 0 {
        if etag.as_deref() == Some("") {
            return Err("密码库缺少版本标识，已停止写入".into());
        }
        let data = Zeroizing::new(serde_json::to_string(&records).map_err(err)?);
        request(Some(&data), etag.as_deref().unwrap_or(""))?;
    }
    for t in &targets {
        let p = &t.profile;
        if !result.restored.contains(&p.id) {
            continue;
        }
        let r = records
            .iter()
            .find(|r| r.host == p.host && r.user == p.user && r.port == p.port)
            .ok_or("未找到对应密码")?;
        if t.stored {
            let entry = if p.pin.is_empty() {
                p.imported_entry()?
            } else {
                p.entry()?
            };
            entry
                .set_password(&r.password)
                .map_err(|_| "系统凭据库写入失败")?;
        } else {
            p.stage_import(&r.password)?;
        }
    }
    Ok(result)
}
#[tauri::command]
pub async fn sync_passwords(
    url: String,
    user: String,
    token: String,
    targets: Vec<Target>,
) -> Result<Report> {
    let token = Zeroizing::new(token);
    tauri::async_runtime::spawn_blocking(move || exchange(&url, &user, &token, targets))
        .await
        .map_err(err)?
}

#[cfg(test)]
fn target(profile: Profile, stored: bool) -> Target {
    Target {
        profile,
        stored,
        previous: None,
        choice: None,
    }
}

#[cfg(test)]
pub(crate) fn isolated_roundtrip(p: Profile) {
    let port = std::env::var("TN_DAV_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let url = format!("https://127.0.0.1:{port}/test/");
    let call = |profile, stored| {
        exchange(&url, "demo", "fixture-only", vec![target(profile, stored)]).unwrap()
    };
    let upload = call(p.clone(), true);
    assert_eq!(upload.uploaded, 1);
    assert!(!serde_json::to_string(&upload)
        .unwrap()
        .contains("test-only-389"));
    let mut second = p.clone();
    second.id.push_str("-other");
    let result = call(
        Profile {
            pin: String::new(),
            ..second.clone()
        },
        false,
    );
    assert_eq!(result.restored, vec![second.id.clone()]);
    let login = second.login(Source::Stored, Zeroizing::new(String::new()));
    let _ = second.entry().unwrap().delete_credential();
    let _ = second.imported_entry().unwrap().delete_credential();
    assert!(login.unwrap().authenticated());
}
#[test]
fn password_conflicts_and_scope() {
    let blob = encrypt("fixture-only", "example", b"NP01").unwrap();
    assert!(unseal("fixture-only", &mut blob.clone()).is_err());
    assert!(decrypt("other-pass", &mut blob.clone(), b"NP01").is_err());
    let p = Profile {
        host: "example.invalid".into(),
        port: 22,
        user: "demo".into(),
        id: "fixture".into(),
        pin: "test-pin".into(),
        key_path: String::new(),
        proxy: None,
        jump: None,
    };
    let mut records = vec![];
    let mut t = target(p, true);
    let first = reconcile(std::slice::from_ref(&t), &mut records, |_| {
        Ok(Zeroizing::new("first".into()))
    })
    .unwrap();
    let next = |_: &Profile| Ok(Zeroizing::new("second".to_string()));
    let conflict = reconcile(std::slice::from_ref(&t), &mut records, next).unwrap();
    assert_eq!(conflict.conflicts.len(), 1);
    assert_eq!(conflict.uploaded, 0);
    t.choice = Some(Choice {
        version: records[0].version.clone(),
        side: "remote".into(),
    });
    assert_eq!(
        reconcile(std::slice::from_ref(&t), &mut records, next)
            .unwrap()
            .restored
            .len(),
        1
    );
    t.choice = None;
    t.previous = Some(first.versions["fixture"].clone());
    assert_eq!(
        reconcile(std::slice::from_ref(&t), &mut records, next)
            .unwrap()
            .uploaded,
        1
    );
    assert_eq!(records[0].password, "second");
    t.profile.pin = "different".into();
    assert!(reconcile(std::slice::from_ref(&t), &mut records, |_| panic!()).is_err());
    t.profile.key_path = "/fixture".into();
    assert!(reconcile(&[t], &mut records, |_| panic!()).is_err());
    assert!(
        exchange("http://example.invalid/", "demo", "app-password", vec![])
            .err()
            .unwrap()
            .contains("HTTPS")
    );
}
