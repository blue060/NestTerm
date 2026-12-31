// Only the fixed local macOS build uses the pinned, signed reader.
// Other platforms and developer builds continue to use their native keyring.
#[cfg(not(termnest_local))]
pub use keyring::Entry;

#[tauri::command]
pub fn credential_backend() -> &'static str {
    if cfg!(termnest_local) {
        "fixed-mac"
    } else {
        "native"
    }
}

#[cfg(termnest_local)]
pub use local::Entry;
#[cfg(termnest_local)]
mod local {
    use keyring::Error;
    use sha2::{Digest, Sha256};
    use std::{
        io::{self, Write},
        process::{Command, Stdio},
    };
    use zeroize::Zeroizing;
    pub struct Entry {
        service: String,
        account: String,
    }
    fn failure(e: impl ToString) -> Error {
        Error::PlatformFailure(Box::new(io::Error::other(e.to_string())))
    }
    impl Entry {
        pub fn new(service: &str, account: &str) -> keyring::Result<Self> {
            Ok(Self {
                service: service.into(),
                account: account.into(),
            })
        }
        fn call(&self, action: &str, secret: &[u8]) -> keyring::Result<Vec<u8>> {
            let exe = std::env::current_exe().map_err(failure)?;
            let helper = exe
                .parent()
                .and_then(|p| p.parent())
                .ok_or_else(|| failure("无效应用路径"))?
                .join("Helpers/TermNestKeychain");
            let bytes = std::fs::read(&helper).map_err(failure)?;
            if format!("{:x}", Sha256::digest(bytes)) != env!("TERMNEST_HELPER_SHA256") {
                return Err(failure("凭据组件校验失败，请重新安装完整应用"));
            }
            let mut child = Command::new(helper)
                .env_clear()
                .args([action, &self.service, &self.account])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(failure)?;
            let sent = child.stdin.take().unwrap().write_all(secret);
            let result = child.wait_with_output().map_err(failure)?;
            match result.status.code() {
                Some(0) => {
                    sent.map_err(failure)?;
                    Ok(result.stdout)
                }
                Some(44) => Err(Error::NoEntry),
                Some(77) => Err(failure("凭据组件拒绝了此签名")),
                _ => Err(failure(format!(
                    "钥匙串访问未授权或暂不可用 {}",
                    String::from_utf8_lossy(&result.stderr)
                ))),
            }
        }
        pub fn get_password(&self) -> keyring::Result<String> {
            let data = Zeroizing::new(self.call("get", &[])?);
            Ok(std::str::from_utf8(&data).map_err(failure)?.to_owned())
        }
        pub fn set_password(&self, password: &str) -> keyring::Result<()> {
            self.call("set", password.as_bytes()).map(|_| ())
        }
        pub fn delete_credential(&self) -> keyring::Result<()> {
            self.call("delete", &[]).map(|_| ())
        }
    }
}
