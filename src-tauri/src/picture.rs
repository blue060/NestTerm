#[cfg(target_os = "macos")]
fn prepare(path: &std::path::Path) -> super::Result<Vec<u8>> {
    if path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("mp4"))
    {
        if !path.is_file() || path.metadata().map_err(super::err)?.len() > 128 * 1024 * 1024 {
            return Err("动态壁纸上限 128 MiB".into());
        }
        let bytes = std::fs::read(path).map_err(super::err)?;
        if bytes.get(4..8) != Some(b"ftyp") {
            return Err("不是有效的 MP4".into());
        }
        return Ok(bytes);
    }
    if !path.is_file() || path.metadata().map_err(super::err)?.len() > 64 * 1024 * 1024 {
        return Err("请选择 64 MiB 以内的图片".into());
    }
    let invalid = "系统无法解码该图片，请转换为 JPEG 或 PNG";
    let size = std::process::Command::new("/usr/bin/sips")
        .args(["-g", "pixelWidth", "-g", "pixelHeight", "-g", "format"])
        .arg(path)
        .output()
        .map_err(super::err)?;
    let info = String::from_utf8_lossy(&size.stdout);
    let dim = |name: &str| {
        info.lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix(name)?.trim().parse::<u64>().ok())
            .ok_or(invalid)
    };
    let w = dim("pixelWidth:")?;
    let h = dim("pixelHeight:")?;
    if w == 0 || h == 0 || w.saturating_mul(h) > 160_000_000 {
        return Err("图片尺寸无效或超过 1.6 亿像素".into());
    }
    let dir = tempfile::tempdir().map_err(super::err)?;
    let output = dir.path().join("background.jpg");
    let mut cmd = std::process::Command::new("/usr/bin/sips");
    cmd.args(["-s", "format", "jpeg", "-s", "formatOptions", "92"]);
    if w.max(h) > 3840 {
        cmd.args(["-Z", "3840"]);
    }
    let result = cmd
        .arg(path)
        .arg("--out")
        .arg(&output)
        .output()
        .map_err(super::err)?;
    if !result.status.success() {
        return Err(invalid.into());
    }
    std::fs::read(output).map_err(super::err)
}
#[tauri::command]
pub async fn pick_wallpaper() -> super::Result<tauri::ipc::Response> {
    #[cfg(target_os = "macos")]
    {
        let path = rfd::AsyncFileDialog::new()
            .add_filter(
                "背景图片或 MP4",
                &[
                    "png", "jpg", "jpeg", "webp", "avif", "heic", "heif", "tiff", "gif", "bmp",
                    "mp4",
                ],
            )
            .pick_file()
            .await;
        let Some(path) = path else {
            return Ok(tauri::ipc::Response::new(Vec::<u8>::new()));
        };
        return tauri::async_runtime::spawn_blocking(move || {
            prepare(path.path()).map(tauri::ipc::Response::new)
        })
        .await
        .map_err(super::err)?;
    }
    #[cfg(not(target_os = "macos"))]
    Err("请使用图片选择器".into())
}
#[cfg(all(test, target_os = "macos"))]
#[test]
fn native_background() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("【图片】 空格.png");
    std::fs::copy("icons/icon.png", &path).unwrap();
    assert!(prepare(&path).unwrap().starts_with(&[255, 216]));
    std::fs::write(&path, b"invalid").unwrap();
    assert!(prepare(&path).is_err());
}
