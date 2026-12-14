use serde::Deserialize;
use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc::Sender,
    time::{SystemTime, UNIX_EPOCH},
};

pub const URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub bytes_per_second: f64,
}
pub enum Event {
    Progress(Progress),
    Done(Result<(), String>),
}
pub fn start(tx: Sender<Event>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let result = install(&tx, &ctx);
        let _ = tx.send(Event::Done(result));
        ctx.request_repaint();
    });
}
fn install(tx: &Sender<Event>, ctx: &eframe::egui::Context) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
    let base = exe.parent().ok_or("无法获取程序所在目录")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let stage = base.join(format!(".magic-box-native-{stamp}"));
    fs::create_dir_all(stage.join("bin"))
        .map_err(|e| format!("无法在程序目录创建下载文件夹，请检查写入权限：{e}"))?;
    let result = (|| {
        fs::write(stage.join("install.ps1"), include_str!("install.ps1"))
            .map_err(|e| e.to_string())?;
        let mut cmd = Command::new("powershell.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(stage.join("install.ps1"))
            .arg(URL)
            .arg(stage.join("ffmpeg.zip"))
            .arg(stage.join("bin"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("无法启动下载：{e}"))?;
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(p) = serde_json::from_str::<Progress>(&line) {
                    let _ = tx.send(Event::Progress(p));
                    ctx.request_repaint();
                }
            }
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!(
                "下载或解压失败（错误码 {}），请重试或手动安装。",
                status.code().unwrap_or_default()
            ));
        }
        let ffmpeg = stage.join("bin/ffmpeg.exe");
        if !super::compression::command(&ffmpeg)
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Err("FFmpeg 下载完成但无法运行，请手动安装。".into());
        }
        let dest = base.join("bin");
        fs::create_dir_all(&dest).map_err(|e| format!("无法创建程序目录下的 bin 文件夹：{e}"))?;
        for entry in fs::read_dir(stage.join("bin")).map_err(|e| e.to_string())? {
            let e = entry.map_err(|e| e.to_string())?;
            fs::copy(e.path(), dest.join(e.file_name()))
                .map_err(|e| format!("无法写入 {}：{e}", dest.display()))?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&stage);
    result
}
