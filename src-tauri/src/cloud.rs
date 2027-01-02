use super::*;
use reqwest::{
    blocking::Client,
    header::{ETAG, IF_MATCH, IF_NONE_MATCH},
    redirect::Policy,
    Url,
};
use ring::{
    aead::*,
    pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use std::num::NonZeroU32;

const MAGIC: &[u8; 4] = b"TN01";
const LIMIT: usize = 2 * 1024 * 1024;
fn key(secret: &str, salt: &[u8]) -> Result<LessSafeKey> {
    let mut raw = Zeroizing::new([0u8; 32]);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(600_000).unwrap(),
        salt,
        secret.as_bytes(),
        &mut *raw,
    );
    Ok(LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &*raw).map_err(err)?,
    ))
}
fn seal(secret: &str, data: &str) -> Result<Vec<u8>> {
    encrypt(secret, data, MAGIC)
}
fn encrypt(secret: &str, data: &str, magic: &[u8; 4]) -> Result<Vec<u8>> {
    if data.len() > LIMIT {
        return Err("同步数据超过 2 MiB".into());
    }
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 12];
    let rng = SystemRandom::new();
    rng.fill(&mut salt).map_err(err)?;
    rng.fill(&mut nonce).map_err(err)?;
    let mut content = data.as_bytes().to_vec();
    key(secret, &salt)?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(magic),
            &mut content,
        )
        .map_err(err)?;
    Ok([magic.as_slice(), &salt, &nonce, &content].concat())
}
fn unseal(secret: &str, data: &mut [u8]) -> Result<String> {
    decrypt(secret, data, MAGIC)
}
fn decrypt(secret: &str, data: &mut [u8], magic: &[u8; 4]) -> Result<String> {
    if data.len() < 48 || data.len() > LIMIT + 48 || !data.starts_with(magic) {
        return Err("云端文件格式或大小不正确".into());
    }
    let (header, body) = data.split_at_mut(32);
    let text = key(secret, &header[4..20])?
        .open_in_place(
            Nonce::try_assume_unique_for_key(&header[20..]).map_err(err)?,
            Aad::from(magic),
            body,
        )
        .map_err(|_| "同步口令错误或文件已损坏")?;
    String::from_utf8(text.to_vec()).map_err(err)
}
#[derive(serde::Serialize)]
pub struct Snapshot {
    pub(crate) data: Option<String>,
    pub(crate) etag: String,
}
fn sync(
    url: &str,
    user: &str,
    token: &str,
    upload: Option<String>,
    etag: &str,
) -> Result<Snapshot> {
    dav(
        url,
        user,
        token,
        upload.as_deref(),
        etag,
        DavFile::AddressBook,
    )
}
#[derive(Clone, Copy)]
pub(crate) enum DavFile {
    AddressBook,
    Passwords,
    Keys,
}
pub(crate) fn dav(
    url: &str,
    user: &str,
    token: &str,
    upload: Option<&str>,
    etag: &str,
    file: DavFile,
) -> Result<Snapshot> {
    if token.is_empty() || user.trim().is_empty() {
        return Err("请填写 WebDAV 用户名和应用密码".into());
    }
    let endpoint = url;
    let mut url = Url::parse(endpoint.trim()).map_err(|_| "请输入 HTTP(S) 文件或目录地址")?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("请使用不带凭据、参数和片段的 HTTP(S) 文件地址".into());
    }
    if url.path().ends_with('/') {
        url = url.join("NestTerm.bin").map_err(err)?;
    }
    let (suffix, magic) = match file {
        DavFile::AddressBook => ("", MAGIC),
        DavFile::Passwords => (".passwords", b"NP01"),
        DavFile::Keys => (".keys", b"NK01"),
    };
    if !suffix.is_empty() {
        if url.scheme() != "https" {
            return Err("同步 SSH 密码或密钥需要 HTTPS".into());
        }
        url = Url::parse(&format!("{url}{suffix}")).map_err(err)?;
    }
    let client = Client::builder();
    #[cfg(test)]
    let client = if url.host_str() == Some("127.0.0.1") && url.scheme() == "https" {
        let ca = std::fs::read(std::env::var("TN_DAV_CA").map_err(err)?).map_err(err)?;
        client
            .no_proxy()
            .tls_certs_merge([reqwest::Certificate::from_pem(&ca).map_err(err)?])
    } else {
        client
    };
    let client = client
        .redirect(Policy::none())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(err)?;
    let request = if let Some(data) = upload.as_ref() {
        let put = client
            .put(url.clone())
            .body(encrypt(token, data, magic)?)
            .header("Content-Type", "application/octet-stream");
        if etag.is_empty() {
            put.header(IF_NONE_MATCH, "*")
        } else if etag.starts_with('"') && etag.ends_with('"') && !etag.contains(',') {
            put.header(IF_MATCH, etag)
        } else {
            return Err("服务端未返回强 ETag，无法安全覆盖".into());
        }
    } else {
        client.get(url.clone())
    };
    let response = request
        .basic_auth(user, Some(token))
        .send()
        .map_err(|_| "WebDAV 连接失败，请检查网络、地址和 TLS 证书")?;
    let status = response.status();
    match status.as_u16() {
        301 | 302 | 307 | 308 => {
            return Err("WebDAV 地址发生跳转，请使用最终文件地址或以 / 结尾的目录".into())
        }
        401 | 403 => return Err(format!("WebDAV {status}，请检查用户名、应用密码和目录权限")),
        404 if upload.is_none() => {
            return Err("WebDAV 404：未找到快照，请检查地址。首次同步请先上传快照".into())
        }
        404 | 409 => return Err("请先在 WebDAV 上创建目标目录并检查路径".into()),
        405 => return Err("服务器不允许当前操作，请检查 WebDAV 路径和目录末尾的 /".into()),
        _ => {}
    }
    if status.as_u16() == 412 {
        return Err("远端已有内容或版本已更新，请重新下载并合并".into());
    }
    if !status.is_success() {
        return Err(format!("WebDAV 返回 {status}"));
    }
    let etag = response
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let data = if let Some(sent) = upload {
        if !etag.starts_with('"') {
            drop(response);
            let verified = dav(endpoint, user, token, None, "", file)?;
            if verified.data.as_deref() != Some(sent) {
                return Err("写入后远端内容已改变，请重新下载合并".into());
            }
            return Ok(Snapshot {
                etag: verified.etag,
                data: None,
            });
        }
        None
    } else {
        let mut buf = Zeroizing::new(Vec::new());
        response
            .take((LIMIT + 49) as u64)
            .read_to_end(&mut buf)
            .map_err(err)?;
        if buf.starts_with(b"{") {
            return Err(
                "该地址包含 JSON，请为 NestTerm 使用独立文件，Termora 本地导出请用导入功能".into(),
            );
        }
        Some(
            decrypt(token, &mut buf, magic)
                .map_err(|_| "无法解密，请核对各设备的 WebDAV 应用密码和云端文件")?,
        )
    };
    Ok(Snapshot { etag, data })
}
#[path = "sync_passwords.rs"]
pub mod passwords;
#[tauri::command]
pub async fn cloud_sync(
    service: Option<String>,
    url: String,
    user: String,
    token: String,
    secret: String,
    upload: Option<String>,
    etag: String,
) -> Result<Snapshot> {
    let token = Zeroizing::new(token);
    let secret = Zeroizing::new(secret);
    tauri::async_runtime::spawn_blocking(move || match service.as_deref() {
        None | Some("webdav") => sync(&url, &user, &token, upload, &etag),
        Some(name) => snippet(name, &url, &token, &secret, upload, &etag),
    })
    .await
    .map_err(err)?
}
#[test]
fn webdav_roundtrip() {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/test/", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut blob = vec![];
        for i in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0)
            }
            let head = head.to_lowercase();
            assert!(head.contains("authorization: basic "));
            assert!(head.contains(" /test/nestterm.bin http"));
            if i == 1 || i == 2 {
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: {}\r\n\r\n",
                    blob.len()
                )
                .unwrap();
                stream.write_all(&blob).unwrap()
            } else {
                let size: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                blob.resize(size, 0);
                reader.read_exact(&mut blob).unwrap();
                assert!(!String::from_utf8_lossy(&blob).contains("fixture"));
                assert!(head.contains(if i == 0 {
                    "if-none-match: *"
                } else {
                    "if-match: \"old\""
                }));
                let status = if i == 0 {
                    "201 Created"
                } else {
                    "412 Precondition Failed"
                };
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n").unwrap()
            }
        }
    });
    let secret = "123456";
    assert!(sync(&url, "demo", "", None, "").is_err());
    let call = |data, tag: &str| sync(&url, "demo", "test", data, tag);
    assert_eq!(call(Some("fixture".into()), "").unwrap().etag, "\"v1\"");
    let result = call(None, "").unwrap();
    assert_eq!(result.etag, "\"v1\"");
    assert_eq!(result.data.unwrap(), "fixture");
    assert!(call(Some("fixture".into()), "\"old\"")
        .err()
        .unwrap()
        .contains("版本"));
    server.join().unwrap();
    let mut b = seal(secret, "abc").unwrap();
    b[33] ^= 1;
    assert!(unseal(secret, &mut b).is_err());
}
const OBJECT: &str = "termnest.enc";
fn snippet_base(service: &str, id: &str) -> Result<String> {
    if id.is_empty() || id.len() > 80 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("请填写已有私密片段的 ID".into());
    }
    let base = match service {
        "github" => "https://api.github.com/gists",
        "gitee" => "https://gitee.com/api/v5/gists",
        "gitlab" => "https://gitlab.com/api/v4/snippets",
        _ => return Err("不支持此同步服务".into()),
    };
    Ok(format!("{base}/{id}"))
}
fn snippet(
    service: &str,
    id: &str,
    token: &str,
    secret: &str,
    upload: Option<String>,
    etag: &str,
) -> Result<Snapshot> {
    use base64::engine::general_purpose::STANDARD;
    use sha2::{Digest, Sha256};
    let url = snippet_base(service, id)?;
    if secret.chars().count() < 6 || secret == token || token.is_empty() {
        return Err("请检查令牌及同步口令".into());
    }
    let lab = service == "gitlab";
    let client = Client::builder()
        .user_agent("NestTerm")
        .redirect(Policy::none())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(err)?;
    let request = |req: reqwest::blocking::RequestBuilder| {
        let req = if lab {
            req.header("PRIVATE-TOKEN", token)
        } else if service == "gitee" {
            req.header("Authorization", format!("token {token}"))
        } else {
            req.bearer_auth(token)
        };
        let response = req.send().map_err(|_| "同步服务连接失败")?;
        if !response.status().is_success() {
            return Err(format!("同步服务返回 {}", response.status()));
        }
        let mut buf = String::new();
        response
            .take(4_194_305)
            .read_to_string(&mut buf)
            .map_err(err)?;
        if buf.len() > 4_194_304 {
            return Err("云端片段过大".into());
        }
        Ok(buf)
    };
    let meta: serde_json::Value = serde_json::from_str(&request(client.get(&url))?).map_err(err)?;
    if (lab && meta["visibility"] != "private") || (!lab && meta["public"] != false) {
        return Err("仅支持非公开的片段".into());
    }
    let content = if lab {
        let files = meta["files"].as_array().ok_or("无法读取文件列表")?;
        if files
            .iter()
            .any(|f| f["path"] == OBJECT || f["file_path"] == OBJECT)
        {
            let branch = meta["default_branch"].as_str().unwrap_or("main");
            if !branch
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            {
                return Err("分支名称不受支持".into());
            }
            Some(request(
                client.get(format!("{url}/files/{branch}/{OBJECT}/raw")),
            )?)
        } else {
            None
        }
    } else {
        let files = meta["files"].as_object().ok_or("无法读取文件列表")?;
        files
            .get(OBJECT)
            .map(|f| {
                if f["truncated"] == true {
                    return Err("云端文件被截断，请改用 WebDAV");
                }
                Ok(f["content"].as_str().ok_or("无法读取文件内容")?.to_string())
            })
            .transpose()?
    };
    let digest = |s: &str| STANDARD.encode(Sha256::digest(s.trim().as_bytes()));
    if let Some(data) = upload {
        if content.as_deref().map(digest).unwrap_or_default() != etag {
            return Err("远端版本已变化，请先下载合并".into());
        }
        let encoded = STANDARD.encode(seal(secret, &data)?);
        if encoded.len() > 950_000 {
            return Err("片段过大，请改用 WebDAV".into());
        }
        let body = if lab {
            serde_json::json!({"files":[{"action":if content.is_some(){"update"}else{"create"},"file_path":OBJECT,"content":encoded}]})
        } else {
            serde_json::json!({"files":{(OBJECT):{"content":encoded}}})
        };
        let write = if lab {
            client.put(&url)
        } else {
            client.patch(&url)
        };
        request(
            write
                .header("Content-Type", "application/json")
                .body(body.to_string()),
        )?;
        Ok(Snapshot {
            data: None,
            etag: digest(&encoded),
        })
    } else {
        let encoded = content.ok_or("未找到 termnest.enc，请先上传")?;
        let mut sealed = Zeroizing::new(STANDARD.decode(encoded.trim()).map_err(err)?);
        Ok(Snapshot {
            data: Some(unseal(secret, &mut sealed)?),
            etag: digest(&encoded),
        })
    }
}
#[test]
fn snippet_hosts() {
    assert!(snippet_base("gitlab", "../1").is_err());
    assert!(snippet_base("other", "abc").is_err());
    assert_eq!(
        snippet_base("github", "abc").unwrap(),
        "https://api.github.com/gists/abc"
    );
}
#[tauri::command]
pub async fn log_archive(secret: String, data: String, read: bool) -> Result<String> {
    let secret = Zeroizing::new(secret);
    let data = Zeroizing::new(data);
    if secret.chars().count() < 12 || data.len() > LIMIT {
        return Err("口令至少 12 位，日志最多 2 MiB".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let pass = Zeroizing::new(format!("TermNest-log-v1:{}", secret.as_str()));
        if read {
            unseal(
                &pass,
                &mut STANDARD_NO_PAD.decode(data.as_bytes()).map_err(err)?,
            )
        } else {
            Ok(STANDARD_NO_PAD.encode(seal(&pass, &data)?))
        }
    })
    .await
    .map_err(err)?
}

#[test]
#[ignore = "run via tests/webdav_fixture.py with a temporary HTTPS server"]
fn webdav_https_scopes() {
    let port = std::env::var("TN_DAV_PORT").unwrap().parse::<u16>().unwrap();
    let endpoint = format!("https://127.0.0.1:{port}/test/");
    for file in [DavFile::Passwords, DavFile::Keys] {
        let call = |body| dav(&endpoint, "demo", "fixture-only", body, "", file);
        assert!(call(None).err().unwrap().starts_with("WebDAV 404"));
        assert_eq!(call(Some("test-only-389")).unwrap().etag, "\"v1\"");
        assert_eq!(call(None).unwrap().data.as_deref(), Some("test-only-389"));
        assert!(call(Some("other")).err().unwrap().contains("版本"));
    }
}
