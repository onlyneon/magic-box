use crate::compression::{Output, command};
use std::{fs, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }
}

pub fn convert(path: &Path, ffmpeg: &Path, format: Format) -> Result<Output, String> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["jpg", "jpeg", "png", "webp"].contains(&extension.as_str()) {
        return Err("仅支持 JPG、PNG、WebP 图片。".into());
    }
    let metadata = fs::metadata(path).map_err(|e| format!("无法读取图片：{e}"))?;
    if !metadata.is_file() || metadata.len() > 25 * 1024 * 1024 {
        return Err("文件不可用或超过 25 MB。".into());
    }
    let mut cmd = command(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(path);
    match format {
        Format::Jpeg => {
            // Composite alpha against white before JPEG encoding.
            cmd.args(["-filter_complex", "[0:v]split[fg][src];[src]format=rgb24,lutrgb=r=255:g=255:b=255[bg];[bg][fg]overlay=shortest=1,format=yuvj420p",
                      "-c:v", "mjpeg", "-q:v", "3"]);
        }
        Format::Png => {
            cmd.args(["-c:v", "png", "-compression_level", "6"]);
        }
        Format::Webp => {
            cmd.args([
                "-c:v",
                "libwebp",
                "-quality",
                "90",
                "-compression_level",
                "6",
            ]);
        }
    }
    let output = cmd
        .args([
            "-map_metadata",
            "-1",
            "-frames:v",
            "1",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .output()
        .map_err(|e| format!("无法启动 FFmpeg：{e}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "转换失败：{}",
            detail.trim().chars().take(400).collect::<String>()
        ));
    }
    if output.stdout.is_empty() {
        return Err("FFmpeg 未生成图片。".into());
    }
    Ok(Output {
        bytes: output.stdout,
        extension: format.extension().into(),
        original: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, Rgba, RgbaImage};

    #[test]
    fn converts_supported_formats_and_composites_transparency() {
        let Some(ffmpeg) = std::env::var_os("MAGIC_BOX_TEST_FFMPEG") else {
            eprintln!("Set MAGIC_BOX_TEST_FFMPEG to run the FFmpeg integration check.");
            return;
        };
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("conversion-check");
        fs::create_dir_all(&dir).unwrap();
        let png = dir.join("source.png");
        let mut source = RgbaImage::from_pixel(32, 32, Rgba([0, 0, 0, 0]));
        for y in 8..24 {
            for x in 8..24 {
                source.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        source.save(&png).unwrap();
        let ffmpeg = Path::new(&ffmpeg);
        let jpg = convert(&png, ffmpeg, Format::Jpeg).unwrap();
        let webp = convert(&png, ffmpeg, Format::Webp).unwrap();
        let corner = image::load_from_memory(&jpg.bytes).unwrap().get_pixel(0, 0);
        assert!(
            corner.0[0] > 240 && corner.0[1] > 240 && corner.0[2] > 240,
            "transparent area must become white: {corner:?}"
        );
        assert_eq!(
            image::load_from_memory(&webp.bytes)
                .unwrap()
                .get_pixel(0, 0)
                .0[3],
            0
        );
        fs::write(dir.join("source.jpg"), jpg.bytes).unwrap();
        fs::write(dir.join("source.webp"), webp.bytes).unwrap();
        for input in [&png, &dir.join("source.jpg"), &dir.join("source.webp")] {
            for format in [Format::Jpeg, Format::Png, Format::Webp] {
                let output = convert(input, ffmpeg, format).unwrap();
                assert_eq!(output.extension, format.extension());
                assert_eq!(
                    image::load_from_memory(&output.bytes).unwrap().dimensions(),
                    (32, 32)
                );
            }
        }
        fs::remove_file(png).unwrap();
        fs::remove_file(dir.join("source.jpg")).unwrap();
        fs::remove_file(dir.join("source.webp")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
