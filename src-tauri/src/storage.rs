use super::*;
use rusty_s3::{actions::ListObjectsV2, Bucket, Credentials, S3Action, UrlStyle};

pub mod transfer;
#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct Request {
    kind: String,
    host: String,
    port: u16,
    user: String,
    secret: String,
    bucket: String,
    region: String,
    path: String,
    op: String,
    name: String,
}
#[derive(serde::Serialize)]
pub struct Entry {
    name: String,
    dir: bool,
    size: u64,
}
fn connect(a: std::net::SocketAddr) -> std::io::Result<TcpStream> {
    let s = TcpStream::connect_timeout(&a, Duration::from_secs(10))?;
    let wait = Some(Duration::from_secs(25));
    s.set_read_timeout(wait)?;
    s.set_write_timeout(wait)?;
    Ok(s)
}
impl Drop for Request {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.secret)
    }
}
fn validate(r: &Request) -> Result<()> {
    for v in [&r.user, &r.secret, &r.path, &r.name, &r.host] {
        if v.chars().any(char::is_control) {
            return Err("参数包含控制字符".into());
        }
    }
    if !r.path.is_empty() {
        for part in r.path.split('/') {
            tree::valid(part)?
        }
    }
    Ok(())
}
fn ftp(r: &Request) -> Result<suppaftp::NativeTlsFtpStream> {
    let s = (r.host.as_str(), r.port)
        .to_socket_addrs()
        .map_err(err)?
        .find_map(|a| connect(a).ok())
        .ok_or("连接 FTP 失败")?;
    let mut f = suppaftp::NativeTlsFtpStream::connect_with_stream(s)
        .map_err(err)?
        .passive_stream_builder(|a| connect(a).map_err(suppaftp::FtpError::ConnectionError));
    if r.kind == "FTPS" {
        let tls = suppaftp::native_tls::TlsConnector::builder();
        #[cfg(test)]
        let tls = {
            let mut builder = tls;
            if let Ok(file) = std::env::var("FTPS_TEST_CA") {
                builder.add_root_certificate(
                    suppaftp::native_tls::Certificate::from_pem(&std::fs::read(file).map_err(err)?)
                        .map_err(err)?,
                );
            }
            builder
        };
        let tls = tls.build().map_err(err)?;
        f = f
            .into_secure(suppaftp::NativeTlsConnector::from(tls), &r.host)
            .map_err(|_| "FTPS TLS 握手失败，请检查证书、域名和显式 TLS 支持")?;
    }
    f.set_passive_nat_workaround(true);
    f.login(r.user.as_str(), r.secret.as_str()).map_err(err)?;
    f.transfer_type(suppaftp::types::FileType::Binary)
        .map_err(err)?;
    f.cwd(format!("/{}", r.path)).map_err(err)?;
    Ok(f)
}
fn s3(r: &Request) -> Result<(Bucket, Credentials)> {
    let url = reqwest::Url::parse(&r.host).map_err(err)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
        || !r
            .bucket
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || matches!(r.bucket.as_str(), "" | "." | "..")
    {
        return Err("请输入有效的端点和桶名".into());
    }
    let bucket =
        Bucket::new(url, UrlStyle::Path, r.bucket.clone(), r.region.clone()).map_err(err)?;
    let auth = Credentials::new(r.user.clone(), r.secret.as_str());
    Ok((bucket, auth))
}
fn run(r: Request) -> Result<Vec<Entry>> {
    validate(&r)?;
    let op = r.op.as_str();
    if op != "list" {
        tree::valid(&r.name)?
    }
    let mut rows = Vec::new();
    let name = r.name.as_str();
    if matches!(r.kind.as_str(), "FTP" | "FTPS") {
        let mut f = ftp(&r)?;
        match op {
            "list" => {
                for line in f.mlsd(None).or_else(|_| f.list(None)).map_err(err)? {
                    if let Ok(file) = suppaftp::list::File::try_from(line.as_str()) {
                        if !file.is_symlink() && !matches!(file.name(), "." | "..") {
                            rows.push(Entry {
                                name: file.name().to_owned(),
                                dir: file.is_directory(),
                                size: file.size() as u64,
                            })
                        }
                    }
                }
            }
            "mkdir" => f.mkdir(name).map_err(err)?,
            "delete" => f.rm(name).map_err(err)?,
            "rmdir" => f.rmdir(name).map_err(err)?,
            _ => return Err("未知 FTP 操作".into()),
        }
        let _ = f.quit();
    } else if r.kind == "S3" {
        let (bucket, auth) = s3(&r)?;
        let creds = Some(&auth);
        let ttl = Duration::from_secs(120);
        let http = reqwest::blocking::Client::builder()
            .timeout(ttl)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(err)?;
        let send = |req: reqwest::blocking::RequestBuilder| -> Result<_> {
            let res = req
                .send()
                .map_err(|_| "S3 请求失败，请检查端点、网络与证书")?;
            if !res.status().is_success() {
                return Err(format!("S3 请求失败 · {}", res.status()));
            }
            Ok(res)
        };
        let prefix = if r.path.is_empty() {
            String::new()
        } else {
            format!("{}/", r.path)
        };
        let key = format!("{prefix}{name}");
        match op {
            "list" => {
                let mut action = bucket.list_objects_v2(creds);
                action.with_prefix(&prefix);
                action.with_delimiter("/");
                for page in 0..100 {
                    let mut xml = String::new();
                    send(http.get(action.sign(ttl)))?
                        .take(8 * 1024 * 1024)
                        .read_to_string(&mut xml)
                        .map_err(|_| "读取目录失败")?;
                    let list = ListObjectsV2::parse_response(&xml).map_err(err)?;
                    for p in list.common_prefixes {
                        if let Some(v) = p.prefix.strip_prefix(&prefix) {
                            rows.push(Entry {
                                name: v.trim_end_matches('/').into(),
                                dir: true,
                                size: 0,
                            })
                        }
                    }
                    for item in list.contents {
                        if let Some(v) = item.key.strip_prefix(&prefix) {
                            if !v.is_empty() {
                                rows.push(Entry {
                                    name: v.into(),
                                    dir: false,
                                    size: item.size.unwrap_or_default(),
                                })
                            }
                        }
                    }
                    let Some(next) = list.next_continuation_token else {
                        break;
                    };
                    if page == 99 {
                        return Err("目录过大，请缩小前缀".into());
                    }
                    action.with_continuation_token(next);
                }
            }
            "mkdir" => {
                send(
                    http.put(bucket.put_object(creds, &format!("{key}/")).sign(ttl))
                        .body(Vec::<u8>::new()),
                )?;
            }
            "delete" => {
                send(http.delete(bucket.delete_object(creds, &key).sign(ttl)))?;
            }
            _ => return Err("未知 S3 操作".into()),
        }
    } else {
        return Err("未知协议".into());
    }
    rows.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.cmp(&b.name)));
    Ok(rows)
}
#[tauri::command]
pub async fn storage(request: Request) -> Result<Vec<Entry>> {
    tauri::async_runtime::spawn_blocking(move || run(request))
        .await
        .map_err(err)?
}

#[test]
#[ignore = "run via tests/storage.py"]
fn isolated_storage() {
    let tls = std::env::var_os("FTPS_TEST_CA").is_some();
    for kind in if tls { vec!["FTPS"] } else { vec!["FTP", "S3"] } {
        let dir = tempfile::tempdir().unwrap();
        let settings = Request {
            kind: kind.into(),
            host: if kind != "S3" {
                "127.0.0.1".into()
            } else {
                std::env::var("S3_TEST").unwrap()
            },
            port: std::env::var("FTP_TEST").unwrap().parse().unwrap(),
            user: "fixture".into(),
            secret: "fixturepass".into(),
            bucket: "fixture".into(),
            region: "us-east-1".into(),
            path: String::new(),
            op: "list".into(),
            name: "tree".into(),
        };
        if tls {
            let mut wrong = settings.clone();
            wrong.host = "localhost".into();
            assert!(ftp(&wrong).is_err(), "wrong certificate name accepted");
        }
        let call = |op: &str, name: &str| {
            let mut r = settings.clone();
            r.op = op.into();
            r.name = name.into();
            if matches!(op, "put" | "get") {
                transfer::single(r, dir.path(), op == "put")?;
                Ok(vec![])
            } else {
                run(r)
            }
        };
        assert!(call("delete", "../bad").is_err());
        assert!(call("put", "x\r\nquit").is_err());
        call("mkdir", "docs").unwrap();
        call("put", "测试 a.txt").unwrap();
        let rows = call("list", "").unwrap();
        assert!(
            rows.iter().any(|r| r.name == "docs" && r.dir),
            "{kind} directory"
        );
        assert!(
            rows.iter()
                .any(|r| r.name == "测试 a.txt" && !r.dir && r.size == 3),
            "{kind} file"
        );
        call("get", "测试 a.txt").unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("测试 a.txt")).unwrap(),
            b"abc"
        );
        assert!(call("get", "测试 a.txt").is_err());
        call("delete", "测试 a.txt").unwrap();
        if kind != "S3" {
            call("rmdir", "docs").unwrap();
        }
        assert!(call("list", "").unwrap().iter().all(|r| r.dir));
        transfer::roundtrip(settings);
    }
}
