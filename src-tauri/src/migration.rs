use super::*;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyInit};
use ring::pbkdf2;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(default)]
    id: String,
    #[serde(default)]
    parent_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    host: String,
    #[serde(default, alias = "user")]
    username: String,
    #[serde(default)]
    group: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    protocol: String,
    authentication: Option<Authentication>,
}
impl Drop for Entry {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.password.zeroize();
    }
}

#[derive(Deserialize)]
struct Authentication {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    password: String,
}
impl Drop for Authentication {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.password.zeroize();
    }
}

#[derive(Deserialize)]
struct Export {
    hosts: Vec<Entry>,
}

#[derive(Serialize)]
pub struct Imported {
    #[serde(skip)]
    password: Option<Zeroizing<String>>,
    name: String,
    host: String,
    user: String,
    port: u16,
    group: String,
}

fn parse(text: &str, password: &str) -> Result<(Vec<Imported>, usize)> {
    let text = text.trim_start_matches('\u{feff}').trim();
    let mut items = Vec::new();
    let mut skipped = 0;
    let mut add = |name: &str,
                   host: &str,
                   user: &str,
                   port: u16,
                   group: String,
                   protocol: &str,
                   auth: Option<&Authentication>| {
        if !protocol.eq_ignore_ascii_case("ssh")
            || host.trim().is_empty()
            || user.trim().is_empty()
            || port == 0
        {
            skipped += 1;
        } else {
            items.push(Imported {
                password: auth
                    .filter(|a| a.kind.eq_ignore_ascii_case("Password") && !a.password.is_empty())
                    .map(|a| Zeroizing::new(a.password.clone())),
                name: if name.trim().is_empty() {
                    host.trim()
                } else {
                    name.trim()
                }
                .to_owned(),
                host: host.trim().to_owned(),
                user: user.trim().to_owned(),
                port,
                group,
            });
        }
    };
    if text.starts_with('[') || text.starts_with('{') {
        let wrapped;
        let text = if text.starts_with('[') {
            wrapped = Zeroizing::new(format!(r#"{{"hosts":{text}}}"#));
            wrapped.as_str()
        } else {
            text
        };
        #[derive(Deserialize)]
        struct Envelope {
            #[serde(default)]
            encryption: bool,
            data: Option<String>,
        }
        let envelope: Envelope = serde_json::from_str(text).map_err(|_| "无法解析 Termora JSON")?;
        let export: Export = if envelope.encryption {
            if password.is_empty() {
                return Err("请输入 Termora 导出时设置的密码".into());
            }
            let mut key = Zeroizing::new([0u8; 16]);
            pbkdf2::derive(
                pbkdf2::PBKDF2_HMAC_SHA512,
                150000.try_into().unwrap(),
                password.as_bytes(),
                password.as_bytes(),
                &mut *key,
            );
            let mut bytes = Zeroizing::new(
                base64::engine::general_purpose::STANDARD
                    .decode(envelope.data.unwrap_or_default())
                    .map_err(|_| "文件编码无效")?,
            );
            let invalid = "导出密码错误、未导出主机或文件损坏";
            let plain = ecb::Decryptor::<aes::Aes128>::new((&*key).into())
                .decrypt_padded_mut::<Pkcs7>(&mut bytes)
                .map_err(|_| invalid)?;
            serde_json::from_slice(plain).map_err(|_| invalid)?
        } else {
            serde_json::from_str(text).map_err(|_| {
                "未找到 hosts，请选择 Termora 设置 → 同步 → 导出的本地文件，不能使用云端快照"
            })?
        };
        let mut folders = HashMap::new();
        for folder in export.hosts.iter().filter(|row| row.protocol == "Folder") {
            if folders.insert(&folder.id, folder).is_some() {
                return Err("分组编号重复".into());
            }
        }
        for row in export.hosts.iter().filter(|row| row.protocol != "Folder") {
            let mut parent = &row.parent_id;
            let mut path = Vec::new();
            while let Some(folder) = folders.get(parent) {
                if path.len() >= 64 {
                    return Err("分组层级过深或存在循环".into());
                }
                path.push(folder.name.as_str());
                parent = &folder.parent_id;
            }
            path.reverse();
            let plain = Authentication {
                kind: "Password".into(),
                password: row.password.clone(),
            };
            add(
                &row.name,
                &row.host,
                &row.username,
                row.port,
                if path.is_empty() {
                    row.group.clone()
                } else {
                    path.join("/")
                },
                if row.protocol.is_empty() {
                    "SSH"
                } else {
                    &row.protocol
                },
                row.authentication.as_ref().or(Some(&plain)),
            );
        }
    } else {
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_reader(text.as_bytes());
        let invalid = "请选择 Termora JSON 或标准六列 CSV";
        if reader.headers().map_err(|_| invalid)?.iter().ne([
            "Folders", "Label", "Hostname", "Port", "Username", "Protocol",
        ]) {
            return Err(invalid.into());
        }
        for record in reader.records() {
            let record = record.map_err(|_| invalid)?;
            let port = if record[3].is_empty() {
                22
            } else {
                record[3].parse().unwrap_or(0)
            };
            add(
                &record[1],
                &record[2],
                &record[4],
                port,
                record[0].to_owned(),
                &record[5],
                None,
            );
        }
    }
    if items.len() > 1000 {
        return Err("单次最多导入 1000 台主机".into());
    }
    Ok((items, skipped))
}

#[tauri::command]
pub async fn import_passwords(
    text: String,
    password: String,
    targets: Vec<Profile>,
) -> Result<(Vec<String>, usize)> {
    let text = Zeroizing::new(text);
    let password = Zeroizing::new(password);
    if text.len() > 8 * 1024 * 1024 || targets.len() > 1000 {
        return Err("导入内容过大".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (rows, _) = parse(&text, &password)?;
        let mut saved = Vec::new();
        let mut failed = 0;
        for target in targets {
            let Some(secret) = rows
                .iter()
                .find(|row| {
                    row.host == target.host
                        && row.user == target.user
                        && row.port == target.port
                        && row.password.is_some()
                })
                .and_then(|row| row.password.as_ref())
            else {
                continue;
            };
            if target.stage_import(secret).is_ok() {
                saved.push(target.id)
            } else {
                failed += 1
            }
        }
        Ok((saved, failed))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn export_addresses(data: String) -> Result<bool> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_file_name("NestTerm.json")
        .save_file()
        .await
    else {
        return Ok(false);
    };
    file.write(data.as_bytes()).await.map_err(err)?;
    Ok(true)
}

#[tauri::command]
pub async fn import_termora(
    text: String,
    password: String,
) -> Result<(Vec<Imported>, usize, usize)> {
    let text = Zeroizing::new(text);
    let password = Zeroizing::new(password);
    if text.len() > 8 * 1024 * 1024 {
        return Err("文件超过 8 MiB".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (items, skipped) = parse(&text, &password)?;
        let available = items.iter().filter(|row| row.password.is_some()).count();
        Ok((items, skipped, available))
    })
    .await
    .map_err(err)?
}

#[test]
fn encrypted_export() {
    let text = r#"{"encryption":true,"data":"Vzynu5aAMu67VIcOO/KKv7HzPCDh++9n4CX6zP7DqN2hwwl1AbvA4vfIYPACuTERnGmtn7jqRMVSRksF0iqrzwG26QAQNTCIYG3jYEtC0y4="}"#;
    assert!(parse(text, "").is_err());
    assert!(parse(text, "incorrect").is_err());
    assert_eq!(parse(text, "test-import").unwrap().0[0].user, "demo");
}

#[test]
fn groups_and_csv() {
    let raw = r#"[{"user":"demo","host":"localhost","group":"dev","port":22,"password":"fixture-password"}]"#;
    let (items, _) = parse(raw, "").unwrap();
    assert_eq!(
        items[0].password.as_ref().unwrap().as_str(),
        "fixture-password"
    );
    assert_eq!(items[0].group, "dev");
    assert!(!serde_json::to_string(&items)
        .unwrap()
        .contains("fixture-password"));
    let data = r#"{"hosts":[{"name":"子","protocol":"Folder","id":"2","parentId":"1"},{"protocol":"SSH","parentId":"2","host":"localhost","port":22,"username":"demo","authentication":{"type":"Password","password":"test-only"}},{"name":"组","protocol":"Folder","id":"1"},{"protocol":"Local"}]}"#;
    let (hosts, skipped) = parse(data, "").unwrap();
    assert_eq!(hosts[0].password.as_ref().unwrap().as_str(), "test-only");
    assert_eq!(hosts[0].group, "组/子");
    assert_eq!(skipped, 1);
    assert!(!serde_json::to_string(&hosts).unwrap().contains("test-only"));
    let csv = "Folders,Label,Hostname,Port,Username,Protocol\nhome,\"A,B\",localhost,,demo,SSH";
    assert_eq!(parse(csv, "").unwrap().0[0].name, "A,B");
}
