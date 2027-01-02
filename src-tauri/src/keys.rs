use super::*;
use ssh_key::{rand_core::OsRng, Algorithm, HashAlg, LineEnding, PrivateKey};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    name: String,
    path: PathBuf,
    public_key: String,
    fingerprint: String,
}
fn location(root: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || name.len() > 80
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || "-_".contains(c))
    {
        return Err("名称仅支持文字、数字、横线和下划线".into());
    }
    Ok(root.join(format!("tn-{name}.key")))
}
fn inspect(path: &Path, name: String) -> Result<KeyInfo> {
    if !path.symlink_metadata().map_err(err)?.is_file() {
        return Err("密钥文件无效".into());
    }
    let text = Zeroizing::new(fs::read(path).map_err(err)?);
    let key = PrivateKey::from_openssh(&*text).map_err(err)?;
    Ok(KeyInfo {
        name,
        path: path.to_owned(),
        public_key: key.public_key().to_openssh().map_err(err)?,
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
    })
}
fn manage(root: &Path, action: &str, name: String, pass: &str) -> Result<Vec<KeyInfo>> {
    #[cfg(unix)]
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    dir.mode(0o700);
    dir.recursive(true).create(root).map_err(err)?;
    if root.symlink_metadata().map_err(err)?.is_symlink() {
        return Err("拒绝使用符号链接目录".into());
    }
    if action != "list" {
        let path = location(root, &name)?;
        if action == "remove" {
            fs::remove_file(path).map_err(err)?
        } else {
            if pass.chars().count() < 10 {
                return Err("密钥口令至少 10 位".into());
            }
            let alg = match action {
                "ed25519" => Algorithm::Ed25519,
                "p256" => Algorithm::Ecdsa {
                    curve: ssh_key::EcdsaCurve::NistP256,
                },
                "p384" => Algorithm::Ecdsa {
                    curve: ssh_key::EcdsaCurve::NistP384,
                },
                "p521" => Algorithm::Ecdsa {
                    curve: ssh_key::EcdsaCurve::NistP521,
                },
                "rsa" => Algorithm::Rsa { hash: None },
                _ => return Err("密钥类型不支持".into()),
            };
            if path.exists() {
                return Err("同名密钥已存在".into());
            }
            let mut key = PrivateKey::random(&mut OsRng, alg).map_err(err)?;
            key.set_comment(name);
            let data = key
                .encrypt(&mut OsRng, pass)
                .map_err(err)?
                .to_openssh(LineEnding::LF)
                .map_err(err)?;
            let mut opts = fs::OpenOptions::new();
            #[cfg(unix)]
            opts.mode(0o600);
            let mut file = opts.write(true).create_new(true).open(&path).map_err(err)?;
            if let Err(e) = file
                .write_all(data.as_bytes())
                .and_then(|_| file.sync_all())
            {
                drop(file);
                let _ = fs::remove_file(path);
                return Err(err(e));
            }
        }
    }
    let mut entries = Vec::new();
    for f in fs::read_dir(root).map_err(err)? {
        let path = f.map_err(err)?.path();
        if let Some(id) = path
            .file_name()
            .and_then(|v| v.to_str())
            .and_then(|v| v.strip_prefix("tn-"))
            .and_then(|v| v.strip_suffix(".key"))
        {
            if location(root, id).ok().as_ref() == Some(&path) {
                entries.push(inspect(&path, id.into())?)
            }
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}
#[tauri::command]
pub async fn manage_keys(
    app: tauri::AppHandle,
    action: String,
    name: String,
    pass: String,
) -> Result<Vec<KeyInfo>> {
    let pass = Zeroizing::new(pass);
    let root = app.path().app_data_dir().map_err(err)?.join("keys");
    tauri::async_runtime::spawn_blocking(move || manage(&root, &action, name, &pass))
        .await
        .map_err(err)?
}
#[test]
fn managed_key() {
    let root = std::env::temp_dir().join(format!(
        "tn-key-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(location(&root, "../bad").is_err());
    let pass = "test-only-pass";
    let list = manage(&root, "ed25519", "demo".into(), pass).unwrap();
    let k = &list[0];
    assert!(k.public_key.starts_with("ssh-ed25519 "));
    assert!(manage(&root, "ed25519", "demo".into(), pass).is_err());
    let key = PrivateKey::read_openssh_file(&k.path).unwrap();
    assert!(key.is_encrypted());
    assert!(key.decrypt(pass).is_ok());
    assert!(manage(&root, "remove", "demo".into(), "")
        .unwrap()
        .is_empty());
    fs::remove_dir(root).unwrap();
}
#[test]
#[ignore = "called from tests/auth.py with a temporary directory"]
fn generate_fixture() {
    let dir = std::env::var("TN_FIXTURE_DIR").unwrap();
    manage(
        Path::new(&dir),
        "ed25519",
        "fixture".into(),
        "test-only-389",
    )
    .unwrap();
}

use pkcs8::{DecodePrivateKey, EncodePrivateKey};
use ssh_key::private::{EcdsaKeypair as Ec, KeypairData as Pair};
pub(super) fn to_der(k: &PrivateKey) -> Result<pkcs8::SecretDocument> {
    match k.key_data() {
        Pair::Ed25519(p) => ed25519_dalek::SigningKey::try_from(p)
            .map_err(err)?
            .to_pkcs8_der(),
        Pair::Rsa(p) => {
            let rsa = rsa::RsaPrivateKey::from_components(
                (&p.public.n).try_into().map_err(err)?,
                (&p.public.e).try_into().map_err(err)?,
                (&p.private.d).try_into().map_err(err)?,
                vec![
                    (&p.private.p).try_into().map_err(err)?,
                    (&p.private.q).try_into().map_err(err)?,
                ],
            )
            .map_err(err)?;
            rsa.validate().map_err(err)?;
            rsa.to_pkcs8_der()
        }
        Pair::Ecdsa(Ec::NistP256 { private, .. }) => {
            p256::SecretKey::from_slice(private.as_slice())
                .map_err(err)?
                .to_pkcs8_der()
        }
        Pair::Ecdsa(Ec::NistP384 { private, .. }) => {
            p384::SecretKey::from_slice(private.as_slice())
                .map_err(err)?
                .to_pkcs8_der()
        }
        Pair::Ecdsa(Ec::NistP521 { private, .. }) => {
            p521::SecretKey::from_slice(private.as_slice())
                .map_err(err)?
                .to_pkcs8_der()
        }
        _ => return Err("不支持此密钥算法".into()),
    }
    .map_err(err)
}
pub(super) fn import_pair(root: &Path, encoded: &str, mut profile: Profile) -> Result<String> {
    use ssh_key::rand_core::RngCore;
    let mut random = Zeroizing::new([0u8; 32]);
    OsRng.try_fill_bytes(&mut *random).map_err(err)?;
    let pass = Zeroizing::new(STANDARD_NO_PAD.encode(&*random));
    let path = write_pair(root, encoded, &pass)?;
    profile.key_path = path.to_string_lossy().into_owned();
    if let Err(e) = profile.stage_import(&pass) {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(profile.key_path)
}

fn write_pair(root: &Path, encoded: &str, pass: &str) -> Result<PathBuf> {
    if encoded.len() > 32768 {
        return Err("密钥过大".into());
    }
    let der = Zeroizing::new(
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(err)?,
    );
    let key = from_der(&der)?;
    let data = key
        .encrypt(&mut OsRng, pass)
        .map_err(err)?
        .to_openssh(LineEnding::LF)
        .map_err(err)?;
    fs::create_dir_all(root).map_err(err)?;
    if root.symlink_metadata().map_err(err)?.is_symlink() {
        return Err("拒绝使用符号链接目录".into());
    }
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(err)?;
    let path = location(
        root,
        &format!(
            "import-{}",
            file.path()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .trim_start_matches('.')
        ),
    )?;
    file.write_all(data.as_bytes()).map_err(err)?;
    file.as_file().sync_all().map_err(err)?;
    file.persist_noclobber(&path).map_err(|e| err(e.error))?;
    Ok(path)
}

fn from_der(bytes: &[u8]) -> Result<PrivateKey> {
    let pair = if let Ok(k) = ed25519_dalek::SigningKey::from_pkcs8_der(bytes) {
        Pair::Ed25519(k.into())
    } else if let Ok(k) = rsa::RsaPrivateKey::from_pkcs8_der(bytes) {
        k.validate().map_err(err)?;
        Pair::Rsa(k.try_into().map_err(err)?)
    } else if let Ok(k) = p256::SecretKey::from_pkcs8_der(bytes) {
        Pair::Ecdsa(Ec::NistP256 {
            public: k.public_key().into(),
            private: k.into(),
        })
    } else if let Ok(k) = p384::SecretKey::from_pkcs8_der(bytes) {
        Pair::Ecdsa(Ec::NistP384 {
            public: k.public_key().into(),
            private: k.into(),
        })
    } else if let Ok(k) = p521::SecretKey::from_pkcs8_der(bytes) {
        Pair::Ecdsa(Ec::NistP521 {
            public: k.public_key().into(),
            private: k.into(),
        })
    } else {
        return Err("PKCS#8 算法不支持或文件损坏".into());
    };
    PrivateKey::new(pair, "").map_err(err)
}
fn convert(root: &Path, src: &Path, name: &str, pass: &str, new_pass: &str) -> Result<String> {
    use pkcs8::der::Decode;
    if new_pass.chars().count() < 10 {
        return Err("新口令至少 10 位".into());
    }
    let mut dest = location(root, name)?;
    let meta = src.symlink_metadata().map_err(err)?;
    if !src.is_absolute() || !meta.is_file() || meta.len() > 131072 {
        return Err("请选择普通私钥文件的绝对路径".into());
    }
    let raw = Zeroizing::new(fs::read_to_string(src).map_err(err)?);
    let encoded = if raw.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----") {
        let mut k = PrivateKey::from_openssh(raw.as_bytes()).map_err(err)?;
        if k.is_encrypted() {
            k = k.decrypt(pass).map_err(|_| "原口令错误或文件损坏")?
        }
        let der = to_der(&k)?;
        if from_der(der.as_bytes())?.fingerprint(HashAlg::Sha256) != k.fingerprint(HashAlg::Sha256)
        {
            return Err("转换后指纹不一致".into());
        }
        dest.set_extension("p8.pem");
        pkcs8::PrivateKeyInfo::from_der(der.as_bytes())
            .map_err(err)?
            .encrypt(&mut OsRng, new_pass)
            .map_err(err)?
            .to_pem("ENCRYPTED PRIVATE KEY", LineEnding::LF)
            .map_err(err)?
    } else {
        let (label, doc) = pkcs8::SecretDocument::from_pem(&raw).map_err(err)?;
        let plain = match label {
            "ENCRYPTED PRIVATE KEY" => pkcs8::EncryptedPrivateKeyInfo::from_der(doc.as_bytes())
                .map_err(err)?
                .decrypt(pass)
                .map_err(|_| "口令错误或不支持该加密方式")?,
            "PRIVATE KEY" => doc,
            _ => return Err("仅接受 OpenSSH 或 PKCS#8 PEM 私钥".into()),
        };
        let mut k = from_der(plain.as_bytes())?;
        k.set_comment(name);
        k.encrypt(&mut OsRng, new_pass)
            .map_err(err)?
            .to_openssh(LineEnding::LF)
            .map_err(err)?
    };
    let mut f = tempfile::NamedTempFile::new_in(root).map_err(err)?;
    f.write_all(encoded.as_bytes()).map_err(err)?;
    f.as_file().sync_all().map_err(err)?;
    f.persist_noclobber(&dest).map_err(|e| err(e.error))?;
    Ok(dest.to_string_lossy().into_owned())
}
#[tauri::command]
pub async fn convert_key(
    app: tauri::AppHandle,
    src: PathBuf,
    name: String,
    pass: String,
    new_pass: String,
) -> Result<String> {
    let (old, new) = (Zeroizing::new(pass), Zeroizing::new(new_pass));
    let root = app.path().app_data_dir().map_err(err)?.join("keys");
    tauri::async_runtime::spawn_blocking(move || convert(&root, &src, &name, &old, &new))
        .await
        .map_err(err)?
}
#[test]
fn conversion_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let pass = "fake-password-14";
    let list = manage(root, "ed25519", "sample".into(), pass).unwrap();
    let src = &list[0].path;
    let new = convert(root, src, "export", pass, pass).unwrap();
    assert!(fs::read_to_string(&new)
        .unwrap()
        .starts_with("-----BEGIN ENCRYPTED PRIVATE KEY-----"));
    let dest = convert(root, Path::new(&new), "restored", pass, pass).unwrap();
    assert_eq!(
        inspect(Path::new(&dest), "test".into())
            .unwrap()
            .fingerprint,
        list[0].fingerprint
    );
    assert!(convert(root, src, "bad", "incorrect", pass).is_err());
    for curve in [
        ssh_key::EcdsaCurve::NistP256,
        ssh_key::EcdsaCurve::NistP384,
        ssh_key::EcdsaCurve::NistP521,
    ] {
        let k = PrivateKey::random(&mut OsRng, Algorithm::Ecdsa { curve }).unwrap();
        assert_eq!(
            from_der(to_der(&k).unwrap().as_bytes())
                .unwrap()
                .public_key(),
            k.public_key()
        )
    }
}

#[test]
fn rsa_der_roundtrip() {
    let key = rsa::RsaPrivateKey::new(&mut OsRng, 2048).unwrap();
    let k = from_der(key.to_pkcs8_der().unwrap().as_bytes()).unwrap();
    assert_eq!(
        from_der(to_der(&k).unwrap().as_bytes())
            .unwrap()
            .public_key(),
        k.public_key()
    );
}

// Only portable, passphrase-protected managed keys participate. Imported keys
// use a random device-local passphrase and cannot be used on another device.
#[derive(serde::Serialize, serde::Deserialize)]
struct PortableKey {
    name: String,
    openssh: String,
}
fn validate_portable(root: &Path, item: &PortableKey) -> Result<PathBuf> {
    let path = location(root, &item.name)?;
    if item.name.starts_with("import-")
        || item.openssh.len() > 65536
        || !PrivateKey::from_openssh(&item.openssh)
            .map_err(|_| "云端密钥格式无效")?
            .is_encrypted()
    {
        return Err("只能同步由用户设置口令的加密 OpenSSH 密钥".into());
    }
    Ok(path)
}
fn exchange_keys(
    root: &Path,
    mut request: impl FnMut(Option<&str>, &str) -> Result<cloud::Snapshot>,
) -> Result<(usize, usize)> {
    let (mut items, tag) = match request(None, "") {
        Ok(snapshot) => (
            serde_json::from_str::<Vec<PortableKey>>(&snapshot.data.ok_or("密钥文件为空")?)
                .map_err(|_| "密钥文件格式无效")?,
            Some(snapshot.etag),
        ),
        Err(e) if e.starts_with("WebDAV 404：") => (vec![], None),
        Err(e) => return Err(e),
    };
    let mut index = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        validate_portable(root, item)?;
        if index.insert(item.name.to_lowercase(), i).is_some() {
            return Err("云端存在同名密钥，请检查名称".into());
        }
    }
    let mut restore = vec![true; items.len()];
    let before = items.len();
    for entry in manage(root, "list", String::new(), "")? {
        if entry.name.starts_with("import-") {
            continue;
        }
        let item = PortableKey {
            name: entry.name,
            openssh: fs::read_to_string(entry.path).map_err(err)?,
        };
        validate_portable(root, &item)?;
        if let Some(&i) = index.get(&item.name.to_lowercase()) {
            if i >= before || items[i].openssh != item.openssh {
                return Err(format!(
                    "密钥 {} 同名但内容不同，未覆盖，请先更名",
                    item.name
                ));
            }
            restore[i] = false;
        } else {
            index.insert(item.name.to_lowercase(), items.len());
            items.push(item);
        }
    }
    if items.len() > before {
        if tag.as_deref() == Some("") {
            return Err("密钥文件缺少版本标识，未覆盖".into());
        }
        request(
            Some(&serde_json::to_string(&items).map_err(err)?),
            tag.as_deref().unwrap_or(""),
        )?;
    }
    let mut received = 0;
    for (item, needed) in items.iter().zip(restore) {
        if !needed {
            continue;
        }
        let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(err)?;
        tmp.write_all(item.openssh.as_bytes()).map_err(err)?;
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist_noclobber(location(root, &item.name)?)
            .map_err(|e| err(e.error))?;
        received += 1;
    }
    Ok((items.len() - before, received))
}
#[tauri::command]
pub async fn sync_keys(
    app: tauri::AppHandle,
    url: String,
    user: String,
    token: String,
) -> Result<(usize, usize)> {
    let token = Zeroizing::new(token);
    let root = app.path().app_data_dir().map_err(err)?.join("keys");
    tauri::async_runtime::spawn_blocking(move || {
        exchange_keys(&root, |body, tag| {
            cloud::dav(&url, &user, &token, body, tag, cloud::DavFile::Keys)
        })
    })
    .await
    .map_err(err)?
}
#[test]
fn sync_portable_keys() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let pass = "fixture-passphrase";
    let list = manage(a.path(), "ed25519", "demo".into(), pass).unwrap();
    fs::copy(&list[0].path, location(a.path(), "import-device").unwrap()).unwrap();
    let snapshot = |data: Option<String>| {
        Ok(cloud::Snapshot {
            data,
            etag: "\"1\"".into(),
        })
    };
    let mut data = String::new();
    assert_eq!(
        exchange_keys(a.path(), |body, tag| {
            assert_eq!(tag, "");
            let Some(body) = body else {
                return Err("WebDAV 404：fixture".into());
            };
            data = body.to_owned();
            snapshot(None)
        })
        .unwrap(),
        (1, 0)
    );
    assert!(!data.contains(pass) && !data.contains("import-device"));
    let fetch = |body: Option<&str>, _: &str| {
        assert!(body.is_none());
        snapshot(Some(data.clone()))
    };
    assert_eq!(exchange_keys(b.path(), fetch).unwrap(), (0, 1));
    assert_eq!(exchange_keys(b.path(), fetch).unwrap(), (0, 0));
    let path = location(b.path(), "demo").unwrap();
    let restored = PrivateKey::read_openssh_file(&path).unwrap();
    assert!(restored.is_encrypted() && restored.decrypt(pass).is_ok());
    let mut other = serde_json::from_str::<Vec<PortableKey>>(&data)
        .unwrap()
        .remove(0);
    other.name = "../test".into();
    assert!(validate_portable(b.path(), &other).is_err());
    other.name = "demo".into();
    other.openssh = restored
        .decrypt(pass)
        .unwrap()
        .to_openssh(LineEnding::LF)
        .unwrap()
        .to_string();
    assert!(validate_portable(b.path(), &other).is_err());
    assert!(cloud::dav(
        "http://example.invalid",
        "demo",
        "fixture",
        None,
        "",
        cloud::DavFile::Keys
    )
    .is_err());
}
