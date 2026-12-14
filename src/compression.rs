use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Light,
    Normal,
    Strong,
    Extreme,
}
impl Level {
    fn jpeg(self) -> &'static str {
        match self {
            Self::Light => "3",
            Self::Normal => "5",
            Self::Strong => "7",
            Self::Extreme => "10",
        }
    }
    fn webp(self) -> &'static str {
        match self {
            Self::Light => "90",
            Self::Normal => "82",
            Self::Strong => "72",
            Self::Extreme => "60",
        }
    }
}
#[derive(Clone)]
pub struct Output {
    pub bytes: Vec<u8>,
    pub extension: String,
    pub original: bool,
}
pub fn command(path: &Path) -> Command {
    let mut c = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
pub fn ffmpeg_path() -> Option<PathBuf> {
    let mut paths = Vec::new();
    if let Some(p) = std::env::var_os("MAGIC_BOX_FFMPEG") {
        paths.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("bin/ffmpeg.exe"));
            paths.push(dir.join("ffmpeg.exe"));
        }
    }
    paths.push(PathBuf::from("ffmpeg.exe"));
    paths.into_iter().find(|p| {
        command(p)
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}
pub fn compress(
    path: &Path,
    ffmpeg: &Path,
    level: Level,
    png_webp: bool,
) -> Result<Output, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["jpg", "jpeg", "png", "webp"].contains(&ext.as_str()) {
        return Err("仅支持 JPG、PNG、WebP".into());
    }
    let meta = fs::metadata(path).map_err(|e| format!("无法读取图片：{e}"))?;
    if !meta.is_file() || meta.len() > 25 * 1024 * 1024 {
        return Err("文件不可用或超过 25 MB".into());
    }
    let out_ext = if ext == "png" && png_webp {
        "webp"
    } else {
        &ext
    };
    let mut cmd = command(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-map_metadata", "-1", "-frames:v", "1"]);
    match out_ext {
        "webp" => {
            cmd.args([
                "-c:v",
                "libwebp",
                "-quality",
                level.webp(),
                "-compression_level",
                "6",
            ]);
        }
        "png" => {
            cmd.args(["-c:v", "png", "-compression_level", "9"]);
        }
        _ => {
            cmd.args(["-c:v", "mjpeg", "-q:v", level.jpeg()]);
        }
    }
    let output = cmd
        .args(["-f", "image2pipe", "pipe:1"])
        .output()
        .map_err(|e| format!("无法启动 FFmpeg：{e}"))?;
    if !output.status.success() {
        return Err(format!(
            "压缩失败：{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    if output.stdout.is_empty() {
        return Err("FFmpeg 未生成图片".into());
    }
    if output.stdout.len() as u64 >= meta.len() {
        Ok(Output {
            bytes: fs::read(path).map_err(|e| e.to_string())?,
            extension: ext,
            original: true,
        })
    } else {
        Ok(Output {
            bytes: output.stdout,
            extension: out_ext.into(),
            original: false,
        })
    }
}
pub fn archive(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in entries {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())?;
    }
    zip.finish()
        .map(|x| x.into_inner())
        .map_err(|e| e.to_string())
}
pub fn bytes(size: u64) -> String {
    if size < 1000 {
        format!("{size} B")
    } else if size < 1_000_000 {
        format!("{:.1} KB", size as f64 / 1000.)
    } else {
        format!("{:.1} MB", size as f64 / 1_000_000.)
    }
}
