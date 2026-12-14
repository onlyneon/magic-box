use eframe::egui;
use image::{DynamicImage, ImageFormat};
use pdfium_render::prelude::*;
use std::{
    collections::BTreeSet,
    fs,
    io::BufWriter,
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};

pub const DOWNLOAD_URL: &str = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/7543/pdfium-win-x64.tgz";
const DOWNLOAD_API: &str =
    "https://api.github.com/repos/bblanchon/pdfium-binaries/releases/assets/320163829";
pub const DOWNLOAD_PAGE: &str =
    "https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F7543";
const HASH: &str = "0b08b606792a6cc593426efdefc6622611bce446d9e0270743846956ea1554ca";

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Png,
    Jpg,
}
impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
        }
    }
}
pub enum Event {
    Count(usize),
    Thumbnail(usize, egui::ColorImage),
    PreviewDone(Result<(), String>),
    Page(usize, Result<PathBuf, String>),
    Zoom(usize, Result<egui::ColorImage, String>),
    ZipSaved(Result<String, String>),
    ExportDone(Option<String>),
    Installed(Result<(), String>),
    InstallProgress(crate::installer::Progress),
}
pub fn library_path() -> Result<PathBuf, String> {
    #[cfg(test)]
    if let Some(path) = std::env::var_os("MAGIC_BOX_TEST_PDFIUM") {
        return Ok(path.into());
    }
    let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
    Ok(exe
        .parent()
        .ok_or("无法获取程序目录")?
        .join("bin")
        .join("pdfium.dll"))
}
fn open_engine() -> Result<Pdfium, String> {
    let path = library_path()?;
    if !path.is_file() {
        return Err("未找到 PDFium，请先安装渲染组件。".into());
    }
    let bindings = Pdfium::bind_to_library(&path)
        .map_err(|e| format!("无法加载 PDFium：{e}。请确认使用兼容的 64 位版本。"))?;
    Ok(Pdfium::new(bindings))
}
pub fn parse_pages(input: &str, count: usize) -> Result<Vec<usize>, String> {
    if input.trim().is_empty() {
        return Err("请输入页码，例如 1,3,5-8。".into());
    }
    let mut pages = BTreeSet::new();
    for part in input.split([',', '，']) {
        let part = part.trim();
        if part.is_empty() {
            return Err("页码之间不能留空，请检查逗号。".into());
        }
        let mut bounds = part.split('-').map(str::trim);
        let parse = |s: &str| {
            s.parse::<usize>()
                .map_err(|_| format!("无法识别页码：{part}"))
        };
        let start = parse(bounds.next().unwrap_or(""))?;
        let end = match bounds.next() {
            Some(x) => parse(x)?,
            None => start,
        };
        if bounds.next().is_some() || start == 0 || end < start {
            return Err(format!("页码范围无效：{part}"));
        }
        if end > count {
            return Err(format!("页码 {end} 超出范围，当前 PDF 共 {count} 页。"));
        }
        pages.extend(start..=end);
    }
    Ok(pages.into_iter().collect())
}
fn load<'a>(pdfium: &'a Pdfium, path: &Path, password: &'a str) -> Result<PdfDocument<'a>, String> {
    pdfium
        .load_pdf_from_file(
            path,
            if password.is_empty() {
                None
            } else {
                Some(password)
            },
        )
        .map_err(|e| format!("无法打开 PDF：{e}。文件可能已损坏或需要正确的密码。"))
}
pub fn preview(path: PathBuf, password: String, tx: Sender<Event>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let result = (|| {
            let pdfium = open_engine()?;
            let doc = load(&pdfium, &path, &password)?;
            let count = doc.pages().len() as usize;
            if count == 0 {
                return Err("PDF 没有可预览的页面。".into());
            }
            let _ = tx.send(Event::Count(count));
            ctx.request_repaint();
            for i in 0..count {
                let page = doc
                    .pages()
                    .get(i as u16)
                    .map_err(|e| format!("无法读取第 {} 页：{e}", i + 1))?;
                let config = PdfRenderConfig::new()
                    .set_target_width(160)
                    .set_maximum_height(240)
                    .render_annotations(true)
                    .render_form_data(true);
                let image = page
                    .render_with_config(&config)
                    .map_err(|e| format!("无法预览第 {} 页：{e}", i + 1))?
                    .as_image()
                    .to_rgba8();
                let size = [image.width() as usize, image.height() as usize];
                let _ = tx.send(Event::Thumbnail(
                    i + 1,
                    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
                ));
                ctx.request_repaint();
            }
            Ok(())
        })();
        let _ = tx.send(Event::PreviewDone(result));
        ctx.request_repaint();
    });
}
pub fn export(
    path: PathBuf,
    password: String,
    pages: Vec<usize>,
    dpi: u32,
    format: Format,
    output_dir: PathBuf,
    tx: Sender<Event>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let result = (|| {
            let pdfium = open_engine()?;
            let doc = load(&pdfium, &path, &password)?;
            for number in pages {
                let output: Result<PathBuf, String> = (|| {
                    let page = doc
                        .pages()
                        .get((number - 1) as u16)
                        .map_err(|e| e.to_string())?;
                    let width = (page.width().value * dpi as f32 / 72.).round().max(1.) as i32;
                    let height = (page.height().value * dpi as f32 / 72.).round().max(1.) as i32;
                    if width > 12000 || height > 12000 || width as i64 * height as i64 > 60_000_000
                    {
                        return Err("页面尺寸过大，请降低 DPI。".into());
                    }
                    let config = PdfRenderConfig::new()
                        .set_target_width(width)
                        .render_annotations(true)
                        .render_form_data(true);
                    let image = page
                        .render_with_config(&config)
                        .map_err(|e| e.to_string())?
                        .as_image();
                    let output_path = output_dir.join(format!("page-{number:05}.{}", format.ext()));
                    let file = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&output_path)
                        .map_err(|e| format!("无法创建临时图片：{e}"))?;
                    let mut buffer = BufWriter::new(file);
                    match format {
                        Format::Png => image.write_to(&mut buffer, ImageFormat::Png),
                        Format::Jpg => DynamicImage::ImageRgb8(image.to_rgb8())
                            .write_to(&mut buffer, ImageFormat::Jpeg),
                    }
                    .map_err(|e| format!("编码失败：{e}"))?;
                    use std::io::Write;
                    buffer
                        .flush()
                        .map_err(|e| format!("写入临时图片失败：{e}"))?;
                    Ok(output_path)
                })();
                if output.is_err() {
                    let _ = fs::remove_file(
                        output_dir.join(format!("page-{number:05}.{}", format.ext())),
                    );
                }
                let _ = tx.send(Event::Page(number, output));
                ctx.request_repaint();
            }
            Ok(())
        })();
        let _ = tx.send(Event::ExportDone(result.err()));
        ctx.request_repaint();
    });
}
pub fn zoom(path: PathBuf, password: String, number: usize, tx: Sender<Event>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let result = (|| {
            let engine = open_engine()?;
            let doc = load(&engine, &path, &password)?;
            let page = doc
                .pages()
                .get((number - 1) as u16)
                .map_err(|e| e.to_string())?;
            let config = PdfRenderConfig::new()
                .set_target_width(1600)
                .set_maximum_height(2200)
                .render_annotations(true)
                .render_form_data(true);
            let image = page
                .render_with_config(&config)
                .map_err(|e| e.to_string())?
                .as_image()
                .to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            Ok(egui::ColorImage::from_rgba_unmultiplied(
                size,
                image.as_raw(),
            ))
        })();
        let _ = tx.send(Event::Zoom(number, result));
        ctx.request_repaint();
    });
}
pub fn install(tx: Sender<Event>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let result = (|| {
            if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
                return Err("自动安装目前只支持 64 位 Windows。".into());
            }
            let dest = library_path()?;
            let base = dest
                .parent()
                .ok_or("安装目录无效")?
                .parent()
                .ok_or("程序目录无效")?;
            let stage = base.join(format!(".pdfium-{}", std::process::id()));
            fs::create_dir_all(&stage).map_err(|e| format!("无法在程序目录创建临时文件夹：{e}"))?;
            let result = (|| {
                let script = stage.join("download.ps1");
                fs::write(&script, include_str!("pdf_install.ps1")).map_err(|e| e.to_string())?;
                let mut c = std::process::Command::new("powershell.exe");
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x08000000);
                }
                use std::io::{BufRead, BufReader};
                use std::process::Stdio;
                let mut child = c
                    .args([
                        "-NoLogo",
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                    ])
                    .arg(&script)
                    .arg(DOWNLOAD_API)
                    .arg(stage.join("pdfium.tgz"))
                    .arg(&stage)
                    .arg(HASH)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| format!("无法启动下载：{e}"))?;
                if let Some(stdout) = child.stdout.take() {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        if let Ok(progress) =
                            serde_json::from_str::<crate::installer::Progress>(&line)
                        {
                            let _ = tx.send(Event::InstallProgress(progress));
                            ctx.request_repaint();
                        }
                    }
                }
                let status = child.wait().map_err(|e| format!("无法等待下载完成：{e}"))?;
                if !status.success() {
                    return Err(match status.code() {
                        Some(10) => "PDFium 安装包校验失败，请重试或手动安装。".into(),
                        Some(11) => "PDFium 解压失败，请检查系统 tar 工具或手动安装。".into(),
                        Some(12) => "PDFium 下载不完整，请重试。".into(),
                        code => format!(
                            "PDFium 下载或解压失败（错误码 {}），请检查网络或手动安装。",
                            code.unwrap_or_default()
                        ),
                    });
                }
                let source = stage.join("bin/pdfium.dll");
                if !source.is_file() {
                    return Err("压缩包中没有找到 bin/pdfium.dll。".into());
                }
                fs::create_dir_all(dest.parent().ok_or("安装目录无效")?)
                    .map_err(|e| format!("无法创建 bin 目录：{e}"))?;
                fs::copy(&source, &dest).map_err(|e| format!("无法写入程序 bin 目录：{e}"))?;
                let _ = open_engine()?;
                Ok(())
            })();
            let _ = fs::remove_dir_all(&stage);
            result
        })();
        let _ = tx.send(Event::Installed(result));
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn page_ranges_validate_and_deduplicate() {
        assert_eq!(
            parse_pages("1, 3, 5-8, 3", 8).unwrap(),
            vec![1, 3, 5, 6, 7, 8]
        );
        assert!(parse_pages("0", 8).is_err());
        assert!(parse_pages("9", 8).is_err());
        assert!(parse_pages("5-2", 8).is_err());
        assert!(parse_pages("1,,2", 8).is_err());
    }

    #[test]
    fn pdfium_opens_and_renders_selected_pages() {
        let Some(path) = std::env::var_os("MAGIC_BOX_TEST_PDFIUM") else {
            eprintln!("Set MAGIC_BOX_TEST_PDFIUM to check PDFium rendering.");
            return;
        };
        let engine = Pdfium::new(Pdfium::bind_to_library(PathBuf::from(path)).unwrap());
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("pdf-test");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pages.pdf");
        let content = "0 0 1 rg 0 0 144 72 re f\n";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 144 72] /Resources << >> /Contents 6 0 R >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 144 72] /Resources << >> /Contents 6 0 R >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 144 72] /Resources << >> /Contents 6 0 R >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            write!(pdf, "{} 0 obj\n{}\nendobj\n", i + 1, object).unwrap();
        }
        let xref = pdf.len();
        write!(pdf, "xref\n0 7\n0000000000 65535 f \n").unwrap();
        for offset in offsets {
            write!(pdf, "{offset:010} 00000 n \n").unwrap();
        }
        write!(
            pdf,
            "trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        )
        .unwrap();
        fs::write(&path, pdf).unwrap();
        let document = engine.load_pdf_from_file(&path, None).unwrap();
        assert_eq!(document.pages().len(), 3);
        for page in parse_pages("1,3", 3).unwrap() {
            let rendered = document
                .pages()
                .get((page - 1) as u16)
                .unwrap()
                .render_with_config(&PdfRenderConfig::new().set_target_width(288))
                .unwrap()
                .as_image();
            assert_eq!((rendered.width(), rendered.height()), (288, 144));
            use image::GenericImageView;
            let pixel = rendered.get_pixel(40, 40).0;
            assert!(
                pixel[2] > 200 && pixel[0] < 30,
                "PDF content must render: {pixel:?}"
            );
        }
        drop(document);
        drop(engine);
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = egui::Context::default();
        preview(path.clone(), String::new(), tx.clone(), ctx.clone());
        let mut thumb_count = 0;
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap() {
                Event::Count(count) => assert_eq!(count, 3),
                Event::Thumbnail(_, image) => {
                    assert!(!image.pixels.is_empty());
                    thumb_count += 1;
                }
                Event::PreviewDone(result) => {
                    result.unwrap();
                    break;
                }
                _ => panic!("unexpected preview event"),
            }
        }
        assert_eq!(thumb_count, 3);
        export(
            path.clone(),
            String::new(),
            vec![1, 3],
            144,
            Format::Png,
            dir.clone(),
            tx.clone(),
            ctx.clone(),
        );
        let mut pages = Vec::new();
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap() {
                Event::Page(page, result) => {
                    let output = result.unwrap();
                    let image = image::open(&output).unwrap();
                    assert_eq!((image.width(), image.height()), (288, 144));
                    fs::remove_file(output).unwrap();
                    pages.push(page);
                }
                Event::ExportDone(error) => {
                    assert!(error.is_none(), "{error:?}");
                    break;
                }
                _ => panic!("unexpected export event"),
            }
        }
        assert_eq!(pages, vec![1, 3]);
        export(
            path.clone(),
            String::new(),
            vec![2],
            150,
            Format::Jpg,
            dir.clone(),
            tx.clone(),
            ctx.clone(),
        );
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap() {
                Event::Page(page, result) => {
                    assert_eq!(page, 2);
                    let output = result.unwrap();
                    let bytes = fs::read(&output).unwrap();
                    assert_eq!(image::guess_format(&bytes).unwrap(), ImageFormat::Jpeg);
                    fs::remove_file(output).unwrap();
                }
                Event::ExportDone(error) => {
                    assert!(error.is_none(), "{error:?}");
                    break;
                }
                _ => panic!("unexpected export event"),
            }
        }
        zoom(path.clone(), String::new(), 2, tx, ctx);
        match rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap() {
            Event::Zoom(page, result) => {
                assert_eq!(page, 2);
                assert!(!result.unwrap().pixels.is_empty());
            }
            _ => panic!("unexpected zoom event"),
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
