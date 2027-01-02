use super::*;
use crate::vault::Entry;
use sha2::{Digest, Sha256};
#[derive(serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub key_path: String,
    pub pin: String,
    pub proxy: Option<Proxy>,
    pub jump: Option<Jump>,
}
#[derive(serde::Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Once,
    Save,
    Stored,
}
pub type Pending = Mutex<HashMap<String, ssh2::Session>>;
impl Profile {
    pub fn reconnect(&self, stored: bool) -> Result<ssh2::Session> {
        let source = if stored {
            Source::Stored
        } else if !self.key_path.is_empty() {
            Source::Once
        } else {
            return Err("停止重连 请手动认证".into());
        };
        let connection = routed(
            self.host.clone(),
            self.port,
            self.jump.as_ref(),
            self.proxy.as_ref(),
        )?;
        self.verify_and_auth(connection, source, Zeroizing::new(String::new()))
            .map_err(|e| format!("停止重连 {e}"))
    }
    pub(crate) fn entry(&self) -> Result<Entry> {
        let mut hash = Sha256::new();
        for field in [
            &self.id,
            &self.host,
            &self.port.to_string(),
            &self.user,
            &self.key_path,
            &self.pin,
        ] {
            hash.update((field.len() as u64).to_be_bytes());
            hash.update(field);
        }
        Entry::new("dev.termnest.client", &format!("{:x}", hash.finalize())).map_err(err)
    }
    pub(crate) fn imported_entry(&self) -> Result<Entry> {
        let mut target = self.clone();
        target.pin = "pending-import".into();
        target.entry()
    }
    pub fn stage_import(&self, password: &str) -> Result<()> {
        if password.is_empty() {
            return Err("不能保存空凭据".into());
        }
        let entry = if self.pin.is_empty() {
            self.imported_entry()?
        } else {
            self.entry()?
        };
        match entry.get_password() {
            Err(keyring::Error::NoEntry) => entry.set_password(password).map_err(err),
            Ok(existing) => {
                if Zeroizing::new(existing).as_str() == password {
                    Ok(())
                } else {
                    Err("已有凭据，未覆盖".into())
                }
            }
            _ => Err("凭据已存在或系统拒绝访问".into()),
        }
    }
    fn forget(&self) -> Result<()> {
        for entry in [self.entry()?, self.imported_entry()?] {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => (),
                Err(e) => return Err(format!("钥匙串删除失败 {e}")),
            }
        }
        Ok(())
    }
    pub fn login(&self, source: Source, password: Zeroizing<String>) -> Result<ssh2::Session> {
        let connection = routed(
            self.host.clone(),
            self.port,
            self.jump.as_ref(),
            self.proxy.as_ref(),
        )?;
        self.verify_and_auth(connection, source, password)
    }
    pub fn verify_and_auth(
        &self,
        (session, fp): (ssh2::Session, String),
        source: Source,
        mut password: Zeroizing<String>,
    ) -> Result<ssh2::Session> {
        if fp != self.pin {
            return Err("主机指纹已改变，已阻止认证".into());
        }
        let mut promote = false;
        if matches!(source, Source::Stored) {
            let saved = match self.entry()?.get_password() {
                Err(keyring::Error::NoEntry) if !self.pin.is_empty() => {
                    promote = true;
                    self.imported_entry()?.get_password()
                }
                result => result,
            };
            password = Zeroizing::new(
                saved.map_err(|e| format!("无法读取系统钥匙串，请重新输入凭据 {e}"))?,
            );
        }
        if self.key_path.is_empty() {
            if password.is_empty() {
                return Err("请输入密码".into());
            }
            session
                .userauth_password(&self.user, &password)
                .map_err(err)?;
        } else {
            let path = std::path::Path::new(&self.key_path);
            if !path.is_absolute() || !path.is_file() {
                return Err("请提供有效的私钥文件绝对路径".into());
            }
            session
                .userauth_pubkey_file(
                    &self.user,
                    None,
                    path,
                    (!password.is_empty()).then_some(password.as_str()),
                )
                .map_err(|e| format!("私钥认证失败，请检查格式和口令 {e}"))?;
        }
        if !session.authenticated() {
            return Err("认证失败".into());
        }
        if matches!(source, Source::Save) || promote {
            if password.is_empty() {
                return Err("无口令私钥无需保存口令".into());
            }
            self.entry()?
                .set_password(&password)
                .map_err(|e| format!("系统钥匙串保存失败，可改为仅本次使用 {e}"))?;
            if promote {
                self.imported_entry()?.delete_credential().map_err(err)?;
            }
        }
        Ok(session)
    }
}
#[tauri::command]
pub async fn authenticate(
    state: State<'_, Pending>,
    id: String,
    profile: Profile,
    source: Source,
    password: String,
) -> Result<()> {
    let secret = Zeroizing::new(password);
    let session = tauri::async_runtime::spawn_blocking(move || profile.login(source, secret))
        .await
        .map_err(err)??;
    state.lock().map_err(err)?.insert(id, session);
    Ok(())
}
#[cfg(test)]
#[test]
#[ignore = "requires isolated credential store and random TN_TEST_ID"]
fn windows_key_import() {
    let mut p = Profile {
        proxy: None,
        jump: None,
        id: std::env::var("TN_TEST_ID").unwrap(),
        host: "127.0.0.1".into(),
        port: 2222,
        user: "fixture".into(),
        key_path: String::new(),
        pin: String::new(),
    };
    let root = tempfile::tempdir().unwrap();
    let key =
        ssh_key::PrivateKey::random(&mut ssh_key::rand_core::OsRng, ssh_key::Algorithm::Ed25519)
            .unwrap();
    let der = keys::to_der(&key).unwrap();
    let text = serde_json::json!({
        "hosts":[{"host":p.host,"username":p.user,"port":"2222",
            "authentication":{"type":"PublicKey","password":"fixture-key"}}],
        "keyPairs":[{"id":"fixture-key","privateKey":base64::engine::general_purpose::STANDARD.encode(der.as_bytes())}]
    });
    let (ids, failed, paths) = tauri::async_runtime::block_on(crate::migration::stage_credentials(
        root.path().join("密钥"),
        text.to_string(),
        String::new(),
        vec![p.clone()],
    ))
    .unwrap();
    assert_eq!(failed, 0);
    assert_eq!(ids, vec![p.id.clone()]);
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0].0, p.id);
    p.key_path = paths[0].1.clone();
    let entry = p.imported_entry().unwrap();
    let pass = entry.get_password().map(Zeroizing::new);
    entry.delete_credential().unwrap();
    let file = ssh_key::PrivateKey::read_openssh_file(std::path::Path::new(&p.key_path)).unwrap();
    assert!(file.is_encrypted());
    assert_eq!(
        file.decrypt(pass.unwrap().as_bytes()).unwrap().public_key(),
        key.public_key()
    );
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires isolated Windows credential store"]
fn windows_password_import() {
    let p = Profile {
        proxy: None,
        jump: None,
        id: std::env::var("TN_TEST_ID").unwrap(),
        host: "127.0.0.1".into(),
        port: 22,
        user: "fixture".into(),
        key_path: String::new(),
        pin: String::new(),
    };
    let secret = std::env::var("TN_TEST_SECRET").unwrap();
    let text = serde_json::json!({"hosts":[{"protocol":"SSH","host":"127.0.0.1",
        "username":"fixture","port":22,"authentication":{"type":"Password","password":secret}}]});
    let entry = p.imported_entry().unwrap();
    assert!(matches!(entry.get_password(), Err(keyring::Error::NoEntry)));
    let result = tauri::async_runtime::block_on(crate::migration::stage_credentials(
        std::env::temp_dir(),
        text.to_string(),
        String::new(),
        vec![p.clone()],
    ));
    let read = entry.get_password();
    entry.delete_credential().unwrap();
    assert_eq!(result.unwrap(), (vec![p.id], 0, vec![]));
    assert!(read.unwrap() == secret);
}

#[tauri::command]
pub async fn forget(profile: Profile) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || profile.forget())
        .await
        .map_err(err)?
}
#[tauri::command]
pub async fn discard_pending(state: State<'_, Pending>, id: String) -> Result<()> {
    let session = state.lock().map_err(err)?.remove(&id);
    tauri::async_runtime::spawn_blocking(move || drop(session));
    Ok(())
}
pub fn take(state: State<Pending>, id: &str) -> Result<ssh2::Session> {
    state
        .lock()
        .map_err(err)?
        .remove(id)
        .ok_or("请重新认证".into())
}

#[test]
#[ignore = "run via tests/auth.py"]
fn isolated_credentials() {
    let host = String::from("127.0.0.1");
    let port = std::env::var("TN_AUTH_PORT").unwrap().parse().unwrap();
    let pin = handshake(host.clone(), port).unwrap().1;
    let profile = Profile {
        proxy: None,
        jump: None,
        id: std::env::var("TN_TEST_ID").unwrap(),
        host,
        port,
        user: "fixture".into(),
        key_path: String::new(),
        pin,
    };
    crate::challenge::fixture(profile.clone());
    for path in [
        String::new(),
        std::env::var("TN_KEY").unwrap(),
        std::env::var("TN_GENERATED").unwrap(),
    ] {
        let p = Profile {
            key_path: path,
            ..profile.clone()
        };
        let secret = || Zeroizing::new("test-only-389".to_string());
        for files in [false, true] {
            tauri::async_runtime::block_on(test_connection(
                p.clone(),
                Source::Once,
                "test-only-389".into(),
                files,
            ))
            .unwrap();
        }
        let empty = || Zeroizing::new(String::new());
        assert!(matches!(
            p.entry().unwrap().get_password(),
            Err(keyring::Error::NoEntry)
        ));
        assert!(p
            .login(Source::Save, Zeroizing::new("incorrect".into()))
            .is_err());
        assert!(matches!(
            p.entry().unwrap().get_password(),
            Err(keyring::Error::NoEntry)
        ));
        struct Cleanup<'a>(&'a Profile);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                let _ = self.0.forget();
            }
        }
        let cleanup = Cleanup(&p);
        if p.key_path.is_empty() {
            let pending = Profile {
                pin: String::new(),
                ..p.clone()
            };
            let root = tempfile::tempdir().unwrap();
            let key = ssh_key::PrivateKey::read_openssh_file(std::path::Path::new(
                &std::env::var("TN_GENERATED").unwrap(),
            ))
            .unwrap()
            .decrypt("test-only-389")
            .unwrap();
            let der = keys::to_der(&key).unwrap();
            let encoded = base64::engine::general_purpose::STANDARD.encode(der.as_bytes());
            let json = serde_json::json!({
                "hosts":[{"host":p.host,"username":p.user,"port":p.port,
                    "authentication":{"type":"PublicKey","password":"test-ref"}}],
                "keyPairs":[{"id":"test-ref","privateKey":encoded}]
            });
            let (_, failures, paths) =
                tauri::async_runtime::block_on(crate::migration::stage_credentials(
                    root.path().to_owned(),
                    json.to_string(),
                    String::new(),
                    vec![pending.clone()],
                ))
                .unwrap();
            assert_eq!(failures, 0);
            let imported = Profile {
                key_path: paths[0].1.clone(),
                ..p.clone()
            };
            let _guard = Cleanup(&imported);
            assert!(imported
                .login(Source::Stored, empty())
                .unwrap()
                .authenticated());
            imported
                .login(Source::Stored, empty())
                .unwrap()
                .sftp()
                .unwrap()
                .readdir(std::path::Path::new("."))
                .unwrap();
            pending.stage_import(&secret()).unwrap();
            assert!(pending.stage_import("wrong").is_err());
            p.login(Source::Stored, empty()).unwrap();
            assert!(matches!(
                p.imported_entry().unwrap().get_password(),
                Err(keyring::Error::NoEntry)
            ));
            p.forget().unwrap();
        }
        let changed = Profile {
            pin: "unexpected".into(),
            ..p.clone()
        };
        assert!(changed
            .login(Source::Stored, empty())
            .err()
            .unwrap()
            .contains("指纹"));
        tauri::async_runtime::block_on(save_credential(p.clone(), secret().to_string(), true))
            .unwrap();
        assert!(p.login(Source::Stored, empty()).unwrap().authenticated());
        if p.key_path.is_empty() {
            crate::cloud::passwords::isolated_roundtrip(p.clone());
        }
        p.forget().unwrap();
        {
            let s = p.login(Source::Save, secret()).unwrap();
            let mut shell = s.channel_session().unwrap();
            shell.shell().unwrap();
            let mut reply = [0; 2];
            shell.read_exact(&mut reply).unwrap();
            assert_eq!(&reply, b"ok");
        }
        let other = Profile {
            user: "another".into(),
            ..p.clone()
        };
        assert!(matches!(
            other.entry().unwrap().get_password(),
            Err(keyring::Error::NoEntry)
        ));
        {
            let s = p.login(Source::Stored, empty()).unwrap();
            assert!(s
                .sftp()
                .unwrap()
                .readdir(std::path::Path::new("/"))
                .unwrap()
                .is_empty());
        }
        drop(cleanup);
        assert!(matches!(
            p.entry().unwrap().get_password(),
            Err(keyring::Error::NoEntry)
        ));
    }
}

#[tauri::command]
pub async fn test_connection(
    profile: Profile,
    source: Source,
    password: String,
    files: bool,
) -> Result<()> {
    let secret = Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move || {
        if matches!(source, Source::Save) {
            return Err("测试不能写入钥匙串".to_string());
        }
        let session = profile.login(source, secret)?;
        if files {
            session.sftp().map_err(err)?;
        }
        Ok(())
    })
    .await
    .map_err(err)?
}

/// Editor action. Never expose a general keychain write command to the webview.
#[tauri::command]
pub async fn save_credential(profile: Profile, password: String, files: bool) -> Result<()> {
    let secret = Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move || {
        if profile.id.is_empty() || profile.pin.is_empty() || secret.is_empty() {
            return Err("请先核对主机指纹并填写凭据".into());
        }
        let session = profile.login(Source::Once, secret.clone())?;
        if files {
            session.sftp().map_err(err)?;
        }
        profile
            .entry()?
            .set_password(&secret)
            .map_err(|e| format!("钥匙串保存失败 {e}"))
    })
    .await
    .map_err(err)?
}
