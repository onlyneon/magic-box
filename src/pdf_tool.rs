use crate::{
    compression, icons,
    pdf::{self, Event, Format},
};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
};

const BLUE: Color32 = Color32::from_rgb(0, 102, 204);
const MUTED: Color32 = Color32::from_rgb(105, 113, 125);
fn choice(ui: &mut egui::Ui, label: &str, selected: bool, width: f32) -> egui::Response {
    let button = egui::Button::new(RichText::new(label).size(13.).color(if selected {
        BLUE
    } else {
        MUTED
    }))
    .fill(if selected {
        Color32::from_rgb(227, 239, 253)
    } else {
        Color32::from_rgb(245, 247, 250)
    })
    .stroke(if selected {
        egui::Stroke::new(1.0_f32, Color32::from_rgb(162, 200, 241))
    } else {
        egui::Stroke::NONE
    })
    .corner_radius(8);
    ui.add_sized([width, 34.], button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub struct PdfTool {
    path: Option<PathBuf>,
    password: String,
    count: usize,
    thumbs: BTreeMap<usize, egui::TextureHandle>,
    custom: bool,
    range: String,
    selected_only: bool,
    format: Format,
    dpi: u32,
    outputs: BTreeMap<usize, PathBuf>,
    output_dir: Option<PathBuf>,
    output_format: Format,
    output_dpi: u32,
    output_pages: Vec<usize>,
    errors: Vec<String>,
    total: usize,
    loading: bool,
    exporting: bool,
    installing: bool,
    install_progress: Option<crate::installer::Progress>,
    engine_error: bool,
    zoom_page: Option<usize>,
    zoom_texture: Option<egui::TextureHandle>,
    zoom_factor: f32,
    zooming: bool,
    zipping: bool,
    zoom_error: String,
    notice: String,
    tx: Sender<Event>,
    rx: Receiver<Event>,
}
impl Default for PdfTool {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            path: None,
            password: String::new(),
            count: 0,
            thumbs: BTreeMap::new(),
            custom: false,
            range: String::new(),
            selected_only: false,
            format: Format::Png,
            dpi: 150,
            outputs: BTreeMap::new(),
            output_dir: None,
            output_format: Format::Png,
            output_dpi: 150,
            output_pages: Vec::new(),
            errors: vec![],
            total: 0,
            loading: false,
            exporting: false,
            installing: false,
            install_progress: None,
            engine_error: false,
            zoom_page: None,
            zoom_texture: None,
            zoom_factor: 1.0,
            zooming: false,
            zipping: false,
            zoom_error: String::new(),
            notice: String::new(),
            tx,
            rx,
        }
    }
}
impl PdfTool {
    #[cfg(debug_assertions)]
    pub fn load_fixture(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.path = Some(path);
        self.open(ctx);
    }
    pub fn busy(&self) -> bool {
        self.loading || self.exporting || self.installing || self.zooming || self.zipping
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn close_zoom(&mut self) {
        self.zoom_page = None;
        self.zoom_texture = None;
        self.zoom_error.clear();
    }
    fn clear_outputs(&mut self) {
        for path in self.outputs.values() {
            let _ = fs::remove_file(path);
        }
        self.outputs.clear();
        if let Some(dir) = self.output_dir.take() {
            let _ = fs::remove_dir(dir);
        }
        self.errors.clear();
        self.output_pages.clear();
    }
    fn create_output_dir() -> Result<PathBuf, String> {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
        let root = exe
            .parent()
            .ok_or("无法获取程序目录")?
            .join("data")
            .join("pdf-temp");
        fs::create_dir_all(&root).map_err(|e| format!("无法创建临时目录：{e}"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let dir = root.join(format!("{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).map_err(|e| format!("无法创建临时目录：{e}"))?;
        Ok(dir)
    }
    fn installed(&self) -> bool {
        pdf::library_path().map(|p| p.is_file()).unwrap_or(false)
    }
    fn process(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Count(count) => self.count = count,
                Event::Thumbnail(page, image) => {
                    self.thumbs.insert(
                        page,
                        ctx.load_texture(
                            format!("pdf-page-{page}"),
                            image,
                            egui::TextureOptions::LINEAR,
                        ),
                    );
                }
                Event::PreviewDone(result) => {
                    self.loading = false;
                    self.engine_error = result
                        .as_ref()
                        .err()
                        .is_some_and(|e| e.contains("无法加载 PDFium"));
                    self.notice = match result {
                        Ok(()) => format!("已加载 {} 页，请选择需要导出的页面。", self.count),
                        Err(e) => e,
                    };
                }
                Event::Page(page, result) => match result {
                    Ok(path) => {
                        self.outputs.insert(page, path);
                    }
                    Err(e) => self.errors.push(format!("第 {page} 页：{e}")),
                },
                Event::ExportDone(error) => {
                    self.exporting = false;
                    self.notice = error.unwrap_or_else(|| {
                        format!(
                            "已完成 {} 页，失败 {} 页。请选择保存位置。",
                            self.outputs.len(),
                            self.errors.len()
                        )
                    });
                }
                Event::Installed(result) => {
                    self.installing = false;
                    self.engine_error = result.is_err();
                    self.notice = match result {
                        Ok(()) => "PDFium 已安装，请选择 PDF 文件。".into(),
                        Err(e) => e,
                    };
                }
                Event::InstallProgress(progress) => self.install_progress = Some(progress),
                Event::Zoom(page, result) => {
                    self.zooming = false;
                    if self.zoom_page == Some(page) {
                        match result {
                            Ok(image) => {
                                self.zoom_texture = Some(ctx.load_texture(
                                    format!("pdf-zoom-{page}"),
                                    image,
                                    egui::TextureOptions::LINEAR,
                                ))
                            }
                            Err(error) => self.zoom_error = format!("无法放大预览：{error}"),
                        }
                    }
                }
                Event::ZipSaved(result) => {
                    self.zipping = false;
                    self.notice = match result {
                        Ok(path) => format!("已保存：{path}"),
                        Err(error) => format!("保存失败：{error}"),
                    };
                }
            }
        }
    }
    fn open(&mut self, ctx: &egui::Context) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.count = 0;
        self.thumbs.clear();
        self.clear_outputs();
        self.close_zoom();
        self.notice.clear();
        self.loading = true;
        pdf::preview(path, self.password.clone(), self.tx.clone(), ctx.clone());
    }
    fn name(&self, page: usize) -> String {
        let stem = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("PDF");
        format!("{stem}-第{page:03}页.{}", self.output_format.ext())
    }
    fn save_page(&mut self, page: usize) {
        let Some(source) = self.outputs.get(&page) else {
            return;
        };
        let ext = self.output_format.ext();
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(self.name(page))
            .add_filter("图片", &[ext])
            .save_file()
        {
            if self.is_source_path(&path) {
                self.notice = "不能覆盖原 PDF，请选择其他保存位置。".into();
                return;
            }
            self.notice = match fs::copy(source, &path) {
                Ok(_) => format!("已保存：{}", path.display()),
                Err(e) => format!("保存失败：{e}"),
            };
        }
    }
    fn save_all(&mut self, ctx: &egui::Context) {
        if self.outputs.is_empty() {
            return;
        }
        let stem = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("PDF");
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{stem}-图片.zip"))
            .add_filter("ZIP", &["zip"])
            .save_file()
        {
            if self.is_source_path(&path) {
                self.notice = "不能覆盖原 PDF，请选择其他保存位置。".into();
                return;
            }
            let entries: Vec<_> = self.outputs.iter()
                .map(|(page, source)| (self.name(*page), source.clone())).collect();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.zipping = true;
            self.notice = "正在打包保存，请稍候…".into();
            std::thread::spawn(move || {
                let result = (|| -> Result<String, String> {
                    let file = fs::File::create(&path).map_err(|e| e.to_string())?;
                    let mut zip = zip::ZipWriter::new(file);
                    let options = zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Stored);
                    for (name, source) in entries {
                        zip.start_file(name, options).map_err(|e| e.to_string())?;
                        let mut input = fs::File::open(source).map_err(|e| e.to_string())?;
                        std::io::copy(&mut input, &mut zip).map_err(|e| e.to_string())?;
                    }
                    zip.finish().map_err(|e| e.to_string())?;
                    Ok(path.display().to_string())
                })();
                let _ = tx.send(Event::ZipSaved(result));
                ctx.request_repaint();
            });
        }
    }
    fn is_source_path(&self, destination: &std::path::Path) -> bool {
        self.path
            .as_ref()
            .and_then(|source| fs::canonicalize(source).ok())
            .zip(fs::canonicalize(destination).ok())
            .is_some_and(|(source, destination)| source == destination)
    }
    fn open_zoom(&mut self, page: usize, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        self.zoom_page = Some(page);
        self.zoom_texture = None;
        self.zoom_error.clear();
        self.zoom_factor = 1.0;
        self.zooming = true;
        pdf::zoom(
            path,
            self.password.clone(),
            page,
            self.tx.clone(),
            ctx.clone(),
        );
    }
    fn zoom_window(&mut self, ctx: &egui::Context) {
        let Some(page) = self.zoom_page else {
            return;
        };
        let mut open = true;
        egui::Window::new(format!("第 {page} 页 · 放大预览"))
            .id(egui::Id::new("pdf-zoom-window"))
            .open(&mut open)
            .default_size([760., 620.])
            .min_size([420., 340.])
            .collapsible(false)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized([36., 30.], egui::Button::new("−"))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.zoom_factor = (self.zoom_factor / 1.2).clamp(0.5, 5.0);
                    }
                    ui.label(format!("{:.0}%", self.zoom_factor * 100.));
                    if ui
                        .add_sized([36., 30.], egui::Button::new("+"))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.zoom_factor = (self.zoom_factor * 1.2).clamp(0.5, 5.0);
                    }
                    if ui
                        .button("适合窗口")
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.zoom_factor = 1.0;
                    }
                    ui.label(
                        RichText::new("在图片区域滚动鼠标滚轮缩放")
                            .size(12.)
                            .color(MUTED),
                    );
                });
                ui.add_space(8.);
                if self.zooming {
                    ui.spinner();
                    ui.label("正在加载高清预览…");
                } else if !self.zoom_error.is_empty() {
                    ui.colored_label(Color32::from_rgb(174, 64, 54), &self.zoom_error);
                } else if let Some(texture) = &self.zoom_texture {
                    let width = ui.available_width();
                    egui::ScrollArea::both()
                        .id_salt("pdf-zoom-scroll")
                        .auto_shrink([false, false])
                        .max_height(520.)
                        .show(ui, |ui| {
                            if ui.input(|i| {
                                i.pointer
                                    .hover_pos()
                                    .is_some_and(|p| ui.clip_rect().contains(p))
                            }) {
                                let delta = ui.input_mut(|i| {
                                    let delta = i.smooth_scroll_delta.y;
                                    i.smooth_scroll_delta.y = 0.;
                                    delta
                                });
                                if delta.abs() > 0.01 {
                                    self.zoom_factor =
                                        (self.zoom_factor * (delta * 0.003).exp()).clamp(0.5, 5.0);
                                    ui.ctx().request_repaint();
                                }
                            }
                            let size = texture.size_vec2();
                            let fit = (width / size.x).min(500. / size.y).min(1.0);
                            ui.add(
                                egui::Image::new(texture)
                                    .fit_to_exact_size(size * fit * self.zoom_factor),
                            );
                        });
                }
            });
        if !open {
            self.close_zoom();
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.process(ctx);
        ui.label(
            RichText::new("选择 PDF，预览页面后导出为图片。文件全程在本地处理。").color(MUTED),
        );
        ui.add_space(8.);
        if !self.installed() || self.installing || self.engine_error {
            egui::Frame::new()
                .fill(Color32::from_rgb(255, 248, 232))
                .corner_radius(12)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("需要 PDFium 渲染组件").strong());
                    ui.label("组件安装到程序同目录的 bin 文件夹，只有点击安装后才会下载。");
                    if self.installing {
                        if let Some(progress) = &self.install_progress {
                            if progress.stage == "extracting" {
                                ui.label("下载完成，正在校验并安装…");
                            } else {
                                let total = progress
                                    .total_bytes
                                    .map(compression::bytes)
                                    .unwrap_or_else(|| "总大小未知".into());
                                ui.label(format!(
                                    "正在下载 PDFium：{} / {}    {}/s",
                                    compression::bytes(progress.downloaded_bytes),
                                    total,
                                    compression::bytes(progress.bytes_per_second.max(0.) as u64)
                                ));
                                if let Some(total) = progress.total_bytes.filter(|n| *n > 0) {
                                    ui.add(
                                        egui::ProgressBar::new(
                                            (progress.downloaded_bytes as f32 / total as f32)
                                                .min(1.),
                                        )
                                        .show_percentage(),
                                    );
                                }
                            }
                        } else {
                            ui.spinner();
                            ui.label("正在连接下载服务器…");
                        }
                    } else {
                        if ui
                            .add_sized([120., 34.], egui::Button::new("安装 PDFium"))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.installing = true;
                            self.install_progress = None;
                            self.notice.clear();
                            pdf::install(self.tx.clone(), ctx.clone());
                        }
                        egui::CollapsingHeader::new("手动安装").show(ui, |ui| {
                            ui.hyperlink_to("下载 PDFium Windows x64 版本", pdf::DOWNLOAD_URL);
                            ui.hyperlink_to("打开版本下载页", pdf::DOWNLOAD_PAGE);
                            let path = pdf::library_path()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|_| "程序目录\\bin\\pdfium.dll".into());
                            ui.label("解压下载的 tgz 文件，将其中 bin 文件夹的 pdfium.dll 放到：");
                            ui.add(
                                egui::Label::new(RichText::new(path).monospace()).selectable(true),
                            );
                            ui.label("放好后点击“重新检测”。");
                        });
                        if ui
                            .button("重新检测")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.engine_error = false;
                            self.notice = if self.installed() {
                                "已找到 PDFium，请选择 PDF 文件。".into()
                            } else {
                                "仍未找到 PDFium，请确认文件放置位置。".into()
                            };
                        }
                    }
                });
        }
        if !self.notice.is_empty() {
            ui.label(RichText::new(&self.notice).color(
                if self.notice.contains("失败")
                    || self.notice.contains("无法")
                    || self.notice.contains("停止")
                {
                    Color32::from_rgb(169, 57, 47)
                } else {
                    BLUE
                },
            ));
        }
        ui.add_space(8.);
        egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(14)
            .inner_margin(20)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    icons::show(ui, "document", 28., BLUE);
                    if ui
                        .add_enabled_ui(
                            !self.busy() && self.installed() && !self.engine_error,
                            |ui| {
                                ui.add_sized(
                                    [110., 36.],
                                    egui::Button::new(RichText::new("选择 PDF").color(BLUE))
                                        .fill(Color32::from_rgb(240, 247, 255))
                                        .stroke(egui::Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgb(190, 214, 241),
                                        ))
                                        .corner_radius(8),
                                )
                            },
                        )
                        .inner
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("PDF 文件", &["pdf"])
                            .pick_file()
                        {
                            self.path = Some(path);
                            self.open(ctx);
                        }
                    }
                    let file = self
                        .path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "尚未选择文件".into());
                    ui.label(RichText::new(file).color(MUTED));
                    if self.count > 0 {
                        ui.label(RichText::new(format!("共 {} 页", self.count)).color(BLUE));
                    }
                    if self.path.is_some()
                        && ui
                            .add_enabled(
                                !self.busy(),
                                egui::Button::new("清空 PDF")
                                    .min_size(Vec2::new(80., 34.))
                                    .corner_radius(8),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                    {
                        self.reset();
                    }
                });
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    ui.label("文档密码（如有）");
                    ui.add_enabled_ui(!self.busy(), |ui| {
                        ui.add_sized(
                            [190., 34.],
                            egui::TextEdit::singleline(&mut self.password)
                                .password(true)
                                .hint_text("留空表示无密码")
                                .background_color(Color32::from_rgb(245, 247, 250))
                                .margin(egui::Margin::symmetric(10, 8))
                                .desired_width(190.),
                        )
                    });
                    if ui
                        .add_enabled(
                            !self.busy()
                                && self.path.is_some()
                                && self.installed()
                                && !self.engine_error,
                            egui::Button::new("重新打开")
                                .min_size(Vec2::new(80., 34.))
                                .fill(Color32::from_rgb(245, 247, 250))
                                .corner_radius(8),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.open(ctx);
                    }
                });
            });
        if self.count == 0 {
            if self.loading {
                ui.add_space(8.);
                ui.spinner();
                ui.label("正在读取 PDF…");
            }
            return;
        }
        ui.add_space(8.);
        egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(14)
            .inner_margin(20)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("导出设置").size(17.).strong());
                ui.add_space(8.);
                ui.add_enabled_ui(!self.busy(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(&mut self.custom, false, "全部页面")
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        ui.add_space(18.);
                        ui.radio_value(&mut self.custom, true, "指定页码")
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if self.custom {
                            ui.add_sized(
                                [190., 34.],
                                egui::TextEdit::singleline(&mut self.range)
                                    .hint_text("例如 1,3,5-8")
                                    .background_color(Color32::from_rgb(245, 247, 250))
                                    .margin(egui::Margin::symmetric(10, 8))
                                    .desired_width(190.),
                            );
                        }
                    });
                    ui.add_space(5.);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("图片格式");
                        for (format, label) in [(Format::Png, "PNG"), (Format::Jpg, "JPG")] {
                            if choice(ui, label, self.format == format, 64.).clicked() {
                                self.format = format;
                            }
                        }
                        ui.add_space(20.);
                        ui.label("清晰度");
                        for dpi in [150, 200, 300] {
                            if choice(ui, &format!("{dpi} DPI"), self.dpi == dpi, 84.).clicked() {
                                self.dpi = dpi;
                            }
                        }
                    });
                });
                ui.label(
                    RichText::new("PNG 清晰，JPG 通常更小；DPI 越高，图片越大。")
                        .size(12.)
                        .color(MUTED),
                );
            });
        let selection = if self.custom {
            pdf::parse_pages(&self.range, self.count)
        } else {
            Ok((1..=self.count).collect())
        };
        let outputs_outdated = !self.outputs.is_empty()
            && (self.format != self.output_format
                || self.dpi != self.output_dpi
                || selection
                    .as_ref()
                    .map_or(true, |pages| *pages != self.output_pages));
        if outputs_outdated {
            ui.label(
                RichText::new("设置已更改，保存的是上一次导出的图片；重新导出后更新结果。")
                    .size(12.)
                    .color(MUTED),
            );
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            let can_start = !self.busy()
                && self.thumbs.len() == self.count
                && selection.as_ref().is_ok_and(|p| !p.is_empty());
            if ui
                .add_enabled_ui(can_start, |ui| {
                    ui.add_sized(
                        [124., 38.],
                        egui::Button::new(RichText::new("开始导出").color(Color32::WHITE))
                            .fill(if can_start {
                                BLUE
                            } else {
                                Color32::from_rgb(154, 185, 220)
                            })
                            .corner_radius(8),
                    )
                })
                .inner
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                if let (Some(path), Ok(pages)) = (self.path.clone(), selection.clone()) {
                    let output_dir = match Self::create_output_dir() {
                        Ok(dir) => dir,
                        Err(error) => {
                            self.notice = error;
                            return;
                        }
                    };
                    self.clear_outputs();
                    self.total = pages.len();
                    self.output_dir = Some(output_dir.clone());
                    self.output_format = self.format;
                    self.output_dpi = self.dpi;
                    self.output_pages = pages.clone();
                    self.exporting = true;
                    self.notice.clear();
                    pdf::export(
                        path,
                        self.password.clone(),
                        pages,
                        self.dpi,
                        self.format,
                        output_dir,
                        self.tx.clone(),
                        ctx.clone(),
                    );
                }
            }
            if self.exporting {
                ui.label(format!(
                    "正在导出 {} / {} 页",
                    self.outputs.len() + self.errors.len(),
                    self.total
                ));
            }
            if ui
                .add_enabled(
                    !self.busy() && !self.outputs.is_empty(),
                    egui::Button::new("打包保存 ZIP")
                        .min_size(Vec2::new(120., 38.))
                        .corner_radius(8),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.save_all(ctx);
            }
            if ui
                .add_enabled(
                    !self.busy() && !self.outputs.is_empty(),
                    egui::Button::new("清除导出结果")
                        .min_size(Vec2::new(110., 38.))
                        .corner_radius(8),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.clear_outputs();
                self.notice = "已清除导出结果，PDF 页面预览仍保留。".into();
            }
        });
        for error in &self.errors {
            ui.colored_label(Color32::from_rgb(174, 64, 54), error);
        }
        if !self.outputs.is_empty() {
            ui.label(
                RichText::new(
                    "结果暂存在程序目录，切换页面后保留；关闭程序或清除结果时会清理，请及时保存。",
                )
                .size(12.)
                .color(MUTED),
            );
        }
        ui.add_space(8.);
        egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(14)
            .inner_margin(20)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("页面预览").size(17.).strong());
                    match &selection {
                        Ok(pages) => {
                            ui.label(
                                RichText::new(format!("将导出 {} 页", pages.len())).color(BLUE),
                            );
                        }
                        Err(error) => {
                            ui.colored_label(Color32::from_rgb(174, 64, 54), error);
                        }
                    }
                    ui.checkbox(&mut self.selected_only, "只显示选中页")
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                });
                if self.loading {
                    ui.label(format!(
                        "正在生成预览 {} / {}",
                        self.thumbs.len(),
                        self.count
                    ));
                }
                ui.label(
                    RichText::new("向下滚动查看全部页面；点击页面可放大预览。")
                        .size(12.)
                        .color(MUTED),
                );
                ui.add_space(8.);
                let pages = selection.as_ref().ok();
                let mut save = None;
                let mut zoom = None;
                let visible: Vec<_> = self
                    .thumbs
                    .iter()
                    .filter(|(number, _)| {
                        !self.selected_only
                            || pages.is_some_and(|p| p.binary_search(number).is_ok())
                    })
                    .collect();
                let columns = ((ui.available_width() + 14.) / 144.).floor().max(1.) as usize;
                for row in visible.chunks(columns) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.;
                        for &(number, texture) in row {
                            let selected = pages.is_some_and(|p| p.binary_search(number).is_ok());
                            egui::Frame::new()
                                .fill(if selected {
                                    Color32::from_rgb(235, 244, 254)
                                } else {
                                    Color32::from_rgb(246, 248, 251)
                                })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if selected {
                                        Color32::from_rgb(135, 185, 241)
                                    } else {
                                        Color32::from_rgb(231, 235, 240)
                                    },
                                ))
                                .corner_radius(10)
                                .inner_margin(8)
                                .show(ui, |ui| {
                                    ui.set_width(112.);
                                    ui.vertical_centered(|ui| {
                                        let size = texture.size_vec2();
                                        let scale = (112. / size.x).min(145. / size.y).min(1.);
                                        if ui
                                            .add_sized(
                                                [112., 145.],
                                                egui::Image::new(texture)
                                                    .fit_to_exact_size(size * scale)
                                                    .sense(egui::Sense::click()),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text("点击放大预览")
                                            .clicked()
                                        {
                                            zoom = Some(*number);
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "第 {number} 页{}",
                                                if selected { " · 已选" } else { "" }
                                            ))
                                            .size(12.)
                                            .color(if selected { BLUE } else { MUTED }),
                                        );
                                        if self.outputs.contains_key(number)
                                            && ui
                                                .button("保存图片")
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                        {
                                            save = Some(*number);
                                        }
                                    });
                                });
                        }
                    });
                    ui.add_space(14.);
                }
                if let Some(page) = save {
                    self.save_page(page);
                }
                if let Some(page) = zoom {
                    self.open_zoom(page, ctx);
                }
                if self.thumbs.is_empty() && !self.loading {
                    ui.label("没有可显示的页面。");
                }
            });
        self.zoom_window(ctx);
    }
}

impl Drop for PdfTool {
    fn drop(&mut self) {
        self.clear_outputs();
    }
}
