use crate::{
    catalog::{CATEGORIES, TOOLS},
    compression::{self, Level, Output},
    conversion::{self, Format},
    icons, installer,
    pdf_tool::PdfTool,
};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
};

const BLUE: Color32 = Color32::from_rgb(0, 102, 204);
const TEXT: Color32 = Color32::from_rgb(35, 40, 48);
const MUTED: Color32 = Color32::from_rgb(105, 113, 125);
const BG: Color32 = Color32::from_rgb(237, 242, 248);
struct Item {
    path: PathBuf,
    size: u64,
    output: Option<Output>,
    preview: Option<egui::TextureHandle>,
    error: Option<String>,
    invalid: bool,
    working: bool,
}
enum Job {
    Image(usize, Result<Output, String>),
    Finished,
}
pub struct MagicBox {
    category: usize,
    page: Option<usize>,
    search: String,
    favorites: HashSet<String>,
    items: Vec<Item>,
    compression_items: Vec<Item>,
    conversion_items: Vec<Item>,
    compression_keep_name: bool,
    conversion_keep_name: bool,
    level: Level,
    png_webp: bool,
    output_format: Format,
    keep_name: bool,
    ffmpeg: Option<PathBuf>,
    checking: bool,
    installing: bool,
    install_progress: Option<installer::Progress>,
    install_error: String,
    install_tx: Sender<installer::Event>,
    install_rx: Receiver<installer::Event>,
    job_tx: Sender<Job>,
    job_rx: Receiver<Job>,
    working: bool,
    status: String,
    pdf: PdfTool,
}
fn config_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.parent()
                .map(|dir| dir.join("data").join("favorites.json"))
        })
        .unwrap_or_else(|| PathBuf::from("data").join("favorites.json"))
}
impl MagicBox {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let mut fonts = egui::FontDefinitions::default();
        if let Ok(font) = fs::read(r"C:\Windows\Fonts\msyh.ttc") {
            fonts
                .font_data
                .insert("chinese".into(), egui::FontData::from_owned(font).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "chinese".into());
            }
        }
        ctx.set_fonts(fonts);
        let mut style = (*ctx.style()).clone();
        style.visuals = egui::Visuals::light();
        style.visuals.panel_fill = BG;
        style.visuals.widgets.inactive.bg_fill = Color32::WHITE;
        style.visuals.widgets.inactive.weak_bg_fill = Color32::WHITE;
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(232, 241, 252);
        style.visuals.widgets.active.bg_fill = Color32::from_rgb(218, 233, 250);
        style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(8);
        style.spacing.item_spacing = Vec2::new(10., 10.);
        style.spacing.button_padding = Vec2::new(12., 8.);
        style.spacing.scroll.floating = false;
        style.spacing.scroll.bar_width = 6.;
        style.spacing.scroll.bar_inner_margin = 12.;
        style.spacing.scroll.bar_outer_margin = 2.;
        style.spacing.scroll.handle_min_length = 36.;
        style.interaction.selectable_labels = false;
        ctx.set_style(style);
        let (install_tx, install_rx) = mpsc::channel();
        let (job_tx, job_rx) = mpsc::channel();
        let portable_config = config_path();
        let old_config = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|dir| dir.join("com.biwai.magicbox/native-favorites.json"));
        let migrate_favorites = !portable_config.is_file();
        let favorites = fs::read(&portable_config)
            .ok()
            .or_else(|| old_config.and_then(|path| fs::read(path).ok()))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut app = Self {
            category: 0,
            page: None,
            search: String::new(),
            favorites,
            items: vec![],
            compression_items: vec![],
            conversion_items: vec![],
            compression_keep_name: true,
            conversion_keep_name: true,
            level: Level::Normal,
            png_webp: false,
            output_format: Format::Png,
            keep_name: true,
            ffmpeg: None,
            checking: false,
            installing: false,
            install_progress: None,
            install_error: String::new(),
            install_tx,
            install_rx,
            job_tx,
            job_rx,
            working: false,
            status: String::new(),
            pdf: PdfTool::default(),
        };
        if migrate_favorites && !app.favorites.is_empty() {
            app.save_favorites();
        }
        #[cfg(debug_assertions)]
        if let Some(path) = std::env::var_os("MAGIC_BOX_UI_FIXTURE") {
            app.page = Some(12);
            app.pdf.load_fixture(PathBuf::from(path), ctx);
        }
        app.check_ffmpeg(ctx);
        app
    }
    fn check_ffmpeg(&mut self, ctx: &egui::Context) {
        if self.checking {
            return;
        }
        self.checking = true;
        let tx = self.install_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let found = compression::ffmpeg_path();
            let _ = tx.send(installer::Event::Done(
                found
                    .map(|_| ())
                    .ok_or_else(|| "未检测到可运行的 FFmpeg".into()),
            ));
            ctx.request_repaint();
        });
    }
    fn save_favorites(&self) {
        let p = config_path();
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        if let Ok(data) = serde_json::to_vec(&self.favorites) {
            let _ = fs::write(p, data);
        }
    }
    fn open_page(&mut self, i: usize) {
        if i == 0 {
            self.items = std::mem::take(&mut self.compression_items);
            self.keep_name = self.compression_keep_name;
        } else if i == 1 {
            self.items = std::mem::take(&mut self.conversion_items);
            self.keep_name = self.conversion_keep_name;
        }
        self.page = Some(i);
        self.status.clear();
    }
    fn go_back(&mut self) {
        if self.working || self.pdf.busy() {
            self.status = "处理进行中，请等待完成。".into();
            return;
        }
        match self.page {
            Some(0) => {
                self.compression_items = std::mem::take(&mut self.items);
                self.compression_keep_name = self.keep_name;
            }
            Some(1) => {
                self.conversion_items = std::mem::take(&mut self.items);
                self.conversion_keep_name = self.keep_name;
            }
            Some(12) => self.pdf.close_zoom(),
            _ => {}
        }
        self.page = None;
        self.status.clear();
    }
    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        if self.working {
            return;
        }
        for p in paths {
            if self.items.iter().any(|x| x.path == p) {
                continue;
            }
            if self.items.len() >= 30 {
                self.status = "一次最多选择 30 张图片。".into();
                break;
            }
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let meta = fs::metadata(&p);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let total: u64 = self
                .items
                .iter()
                .filter(|i| i.error.is_none())
                .map(|i| i.size)
                .sum();
            let error = if !["jpg", "jpeg", "png", "webp"].contains(&ext.as_str()) {
                Some("仅支持 JPG、PNG、WebP".into())
            } else if meta.as_ref().map(|m| !m.is_file()).unwrap_or(true) {
                Some("无法读取文件".into())
            } else if size > 25 * 1024 * 1024 {
                Some("单张不能超过 25 MB".into())
            } else if total + size > 200 * 1024 * 1024 {
                Some("单批总量不能超过 200 MB".into())
            } else {
                None
            };
            self.items.push(Item {
                path: p,
                size,
                output: None,
                preview: None,
                invalid: error.is_some(),
                error,
                working: false,
            });
        }
    }
    fn compress(&mut self, ctx: &egui::Context) {
        let Some(ffmpeg) = self.ffmpeg.clone() else {
            self.status = "请先安装 FFmpeg。".into();
            return;
        };
        let tasks: Vec<_> = self
            .items
            .iter_mut()
            .enumerate()
            .filter_map(|(i, item)| {
                if item.invalid {
                    return None;
                }
                item.output = None;
                item.preview = None;
                item.error = None;
                item.working = true;
                Some((i, item.path.clone()))
            })
            .collect();
        if tasks.is_empty() {
            return;
        }
        self.working = true;
        self.status.clear();
        let tx = self.job_tx.clone();
        let ctx = ctx.clone();
        let level = self.level;
        let webp = self.png_webp;
        let convert_format = (self.page == Some(1)).then_some(self.output_format);
        std::thread::spawn(move || {
            for (i, p) in tasks {
                let result = match convert_format {
                    Some(format) => conversion::convert(&p, &ffmpeg, format),
                    None => compression::compress(&p, &ffmpeg, level, webp),
                };
                let _ = tx.send(Job::Image(i, result));
                ctx.request_repaint();
            }
            let _ = tx.send(Job::Finished);
            ctx.request_repaint();
        });
    }
    fn output_name(item: &Item, keep: bool, is_conversion: bool) -> String {
        let stem = item
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image");
        format!(
            "{}{}.{}",
            stem,
            if keep {
                ""
            } else if is_conversion {
                "-converted"
            } else {
                "-compressed"
            },
            item.output
                .as_ref()
                .map(|o| o.extension.as_str())
                .unwrap_or("jpg")
        )
    }
    fn save_one(&mut self, i: usize) {
        let item = &self.items[i];
        let Some(output) = &item.output else { return };
        let name = Self::output_name(item, self.keep_name, self.page == Some(1));
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&name)
            .add_filter("图片", &[output.extension.as_str()])
            .save_file()
        {
            if fs::canonicalize(&path)
                .ok()
                .zip(fs::canonicalize(&item.path).ok())
                .is_some_and(|(destination, original)| destination == original)
            {
                self.status = "不能覆盖原图，请选择其他文件名或保存位置。".into();
                return;
            }
            self.status = match fs::write(&path, &output.bytes) {
                Ok(()) => format!("已保存：{}", path.display()),
                Err(e) => format!("保存失败：{e}"),
            };
        }
    }
    fn save_zip(&mut self) {
        let mut names = HashSet::new();
        let mut entries = vec![];
        for item in &self.items {
            if let Some(out) = &item.output {
                let name = Self::output_name(item, self.keep_name, self.page == Some(1));
                let mut unique = name.clone();
                let mut n = 2;
                while !names.insert(unique.to_lowercase()) {
                    let stem = Path::new(&name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("image");
                    unique = format!("{stem} ({n}).{}", out.extension);
                    n += 1;
                }
                entries.push((unique, out.bytes.clone()));
            }
        }
        if entries.is_empty() {
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(if self.page == Some(1) {
                "magic-box-converted.zip"
            } else {
                "magic-box-images.zip"
            })
            .add_filter("ZIP", &["zip"])
            .save_file()
        {
            self.status = match compression::archive(&entries)
                .and_then(|b| fs::write(&path, b).map_err(|e| e.to_string()))
            {
                Ok(()) => format!("已保存：{}", path.display()),
                Err(e) => format!("保存失败：{e}"),
            };
        }
    }
    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.install_rx.try_recv() {
            match event {
                installer::Event::Progress(p) => self.install_progress = Some(p),
                installer::Event::Done(res) => {
                    self.installing = false;
                    self.checking = false;
                    match res {
                        Ok(()) => {
                            self.ffmpeg = compression::ffmpeg_path();
                            self.install_error.clear()
                        }
                        Err(e) => {
                            self.ffmpeg = None;
                            if e != "未检测到可运行的 FFmpeg" {
                                self.install_error = e
                            }
                        }
                    }
                }
            }
        }
        while let Ok(job) = self.job_rx.try_recv() {
            match job {
                Job::Image(i, res) => {
                    if let Some(item) = self.items.get_mut(i) {
                        item.working = false;
                        match res {
                            Ok(o) => {
                                if let Ok(image) = image::load_from_memory(&o.bytes) {
                                    let thumb = image.thumbnail(104, 104).to_rgba8();
                                    let size = [thumb.width() as usize, thumb.height() as usize];
                                    let color = egui::ColorImage::from_rgba_unmultiplied(
                                        size,
                                        thumb.as_raw(),
                                    );
                                    item.preview = Some(ctx.load_texture(
                                        format!("preview-{i}"),
                                        color,
                                        egui::TextureOptions::LINEAR,
                                    ));
                                }
                                item.output = Some(o);
                            }
                            Err(e) => item.error = Some(e),
                        }
                    }
                }
                Job::Finished => {
                    self.working = false;
                    let succeeded = self
                        .items
                        .iter()
                        .filter(|item| item.output.is_some())
                        .count();
                    let failed = self
                        .items
                        .iter()
                        .filter(|item| !item.invalid && item.error.is_some())
                        .count();
                    let action = if self.page == Some(1) {
                        "转换"
                    } else {
                        "压缩"
                    };
                    self.status = if failed == 0 {
                        format!("{action}完成，共 {succeeded} 张，请及时保存结果。")
                    } else {
                        format!(
                            "{action}结束：成功 {succeeded} 张，失败 {failed} 张。请查看列表中的原因。"
                        )
                    };
                }
            }
        }
    }
    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sidebar")
            .exact_width(222.)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(246, 248, 251))
                    .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(222, 228, 235)))
                    .inner_margin(egui::Margin::symmetric(14, 22)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(225, 238, 252))
                        .corner_radius(10)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            icons::show(ui, "logo", 25., BLUE);
                        });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("工具箱").size(20.).strong().color(TEXT));
                        ui.label(RichText::new("Magic Box").size(12.).color(MUTED));
                    });
                });
                ui.add_space(35.);
                ui.label(RichText::new("分类").size(13.).color(MUTED));
                ui.add_space(8.);
                for (i, label) in CATEGORIES.iter().enumerate() {
                    let count = match i {
                        0 => TOOLS.len(),
                        5 => self.favorites.len(),
                        _ => TOOLS.iter().filter(|x| x.category == i).count(),
                    };
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(194., 42.), egui::Sense::click());
                    let active = i == self.category;
                    let color = if active { BLUE } else { MUTED };
                    let fill = if active {
                        Color32::from_rgb(218, 232, 249)
                    } else if response.hovered() {
                        Color32::from_rgb(232, 237, 244)
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(rect, 9., fill);
                    let icon_rect =
                        egui::Rect::from_min_size(rect.min + Vec2::new(10., 10.), Vec2::splat(22.));
                    icons::draw(
                        ui.painter(),
                        icon_rect,
                        [
                            "grid",
                            "image",
                            "folder",
                            "developer",
                            "utility",
                            "favorite",
                        ][i],
                        color,
                    );
                    ui.painter().text(
                        rect.left_center() + Vec2::new(40., 0.),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(15.),
                        color,
                    );
                    ui.painter().text(
                        rect.right_center() - Vec2::new(14., 0.),
                        egui::Align2::RIGHT_CENTER,
                        count,
                        egui::FontId::proportional(13.),
                        color,
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if self.working || self.pdf.busy() {
                            self.status = "处理进行中，请等待完成。".into()
                        } else {
                            self.category = i;
                            self.go_back();
                        }
                    }
                }
            });
    }
    fn tools_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(CATEGORIES[self.category])
                        .size(26.)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new("找到适合当前任务的工具")
                        .size(13.)
                        .color(MUTED),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(20.);
                ui.add_sized(
                    [220., 36.],
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("搜索工具")
                        .margin(egui::Margin::symmetric(10, 8))
                        .desired_width(220.),
                );
            });
        });
    }
    fn tools_page(&mut self, ui: &mut egui::Ui) {
        let search = self.search.to_lowercase();
        let ids: Vec<usize> = TOOLS
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                (self.category == 0
                    || self.category == t.category
                    || (self.category == 5 && self.favorites.contains(t.id)))
                    && (t.name.to_lowercase().contains(&search)
                        || t.description.to_lowercase().contains(&search))
            })
            .map(|(i, _)| i)
            .collect();
        if ids.is_empty() {
            ui.label(RichText::new("没有找到工具").color(MUTED));
            return;
        }
        let columns = if ui.available_width() >= 1000. { 3 } else { 2 };
        let gap = 16.;
        let width =
            ((ui.available_width() - ((columns - 1) as f32) * gap) / columns as f32).floor();
        let previous_spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.;
        for row in ids.chunks(columns) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &i in row {
                    let t = &TOOLS[i];
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, 164.), egui::Sense::click());
                    let fill = if response.is_pointer_button_down_on() {
                        Color32::from_rgb(239, 245, 252)
                    } else if response.hovered() {
                        Color32::from_rgb(249, 251, 254)
                    } else {
                        Color32::WHITE
                    };
                    ui.painter().rect_filled(rect, 14., fill);
                    let inset = 20.;
                    let icon_rect =
                        egui::Rect::from_min_size(rect.min + Vec2::splat(inset), Vec2::splat(36.));
                    ui.painter()
                        .rect_filled(icon_rect, 10., Color32::from_rgb(232, 242, 253));
                    icons::draw(ui.painter(), icon_rect.shrink(6.), t.id, BLUE);
                    let title_pos = rect.min + Vec2::new(inset, 66.);
                    ui.painter().text(
                        title_pos,
                        egui::Align2::LEFT_TOP,
                        t.name,
                        egui::FontId::proportional(16.),
                        TEXT,
                    );
                    let desc_pos = rect.min + Vec2::new(inset, 92.);
                    let galley = ui.painter().layout(
                        t.description.to_owned(),
                        egui::FontId::proportional(12.),
                        MUTED,
                        width - inset * 2.,
                    );
                    ui.painter().galley(desc_pos, galley, MUTED);
                    ui.painter().text(
                        rect.left_bottom() + Vec2::new(inset, -inset),
                        egui::Align2::LEFT_BOTTOM,
                        if i <= 1 || t.id == "pdf-to-images" {
                            "可使用"
                        } else {
                            "即将推出"
                        },
                        egui::FontId::proportional(11.),
                        if i <= 1 || t.id == "pdf-to-images" {
                            BLUE
                        } else {
                            MUTED
                        },
                    );
                    let favorite_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.right() - inset - 32., rect.top() + inset),
                        Vec2::splat(32.),
                    );
                    let selected = self.favorites.contains(t.id);
                    let mut favorite_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(favorite_rect)
                            .id_salt(("favorite", i)),
                    );
                    let favorite = icons::icon_button(&mut favorite_ui, "favorite", selected)
                        .on_hover_text(if selected { "取消收藏" } else { "收藏" });
                    if favorite.clicked() {
                        if selected {
                            self.favorites.remove(t.id);
                        } else {
                            self.favorites.insert(t.id.into());
                        }
                        self.save_favorites();
                    } else if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.open_page(i);
                    }
                }
            });
            ui.add_space(gap);
        }
        ui.spacing_mut().item_spacing.y = previous_spacing;
    }
    fn ffmpeg_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.ffmpeg.is_some() {
            return;
        }
        egui::Frame::new().fill(Color32::from_rgb(255,248,232)).corner_radius(10).inner_margin(12).show(ui,|ui|{
            ui.set_width(ui.available_width());
            if self.checking {ui.label("正在检测 FFmpeg…");return}
            if self.installing {
                ui.label(RichText::new("正在安装 FFmpeg").strong());
                if let Some(p)=&self.install_progress {
                    if p.stage=="extracting" {ui.label("下载完成，正在解压并检查文件…");}
                    else {
                        let total=p.total_bytes.map(compression::bytes).unwrap_or_else(||"总大小未知".into());
                        ui.label(format!("{} / {}    {}/s",compression::bytes(p.downloaded_bytes),total,compression::bytes(p.bytes_per_second.max(0.) as u64)));
                        if let Some(size)=p.total_bytes.filter(|s|*s>0) {ui.add(egui::ProgressBar::new((p.downloaded_bytes as f32/size as f32).min(1.)).show_percentage());}
                    }
                } else {ui.label("正在连接下载服务器…");}
                return;
            }
            ui.label(RichText::new("未检测到 FFmpeg").strong().color(TEXT));
            ui.label("图片处理需要 FFmpeg，可选择自动安装或手动安装。");
            if !self.install_error.is_empty(){ui.colored_label(Color32::from_rgb(155,53,45),&self.install_error);}
            ui.horizontal(|ui|{
                if ui.button("安装 FFmpeg").on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){self.installing=true;self.install_error.clear();self.install_progress=None;installer::start(self.install_tx.clone(),ctx.clone());}
                if ui.button("重新检测").on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){self.check_ffmpeg(ctx);}
            });
            egui::CollapsingHeader::new("手动下载与安装").default_open(!self.install_error.is_empty()).show(ui,|ui|{
                ui.hyperlink_to("下载 FFmpeg Windows 压缩包",installer::URL);
                ui.label("解压后，将 bin 文件夹中的 ffmpeg.exe 和同目录的 DLL 复制到：");
                let destination = std::env::current_exe().ok().and_then(|path| path.parent().map(|dir| dir.join("bin")));
                ui.add(egui::Label::new(RichText::new(destination.as_ref().map(|path| path.display().to_string()).unwrap_or_else(|| "程序所在目录\\bin".into())).monospace()).selectable(true));
                ui.label("目录不存在时请自行创建。回到此处点击“重新检测”，软件会尝试运行文件确认是否可用。");
            });
        });
    }
    fn compression_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let is_conversion = self.page == Some(1);
        ui.label(
            RichText::new(if is_conversion {
                "批量转换图片格式，原始图片不会被修改。"
            } else {
                "批量压缩图片，保留清晰度并减少文件体积。"
            })
            .color(MUTED),
        );
        ui.add_space(6.);
        egui::Frame::new()
            .fill(Color32::from_rgb(247, 250, 252))
            .corner_radius(10)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(
                        "本地处理   Rust 调用 FFmpeg，图片不会上传；处理结果保存在当前页面内存中。",
                    )
                    .color(MUTED),
                );
            });
        self.ffmpeg_panel(ui, ctx);
        if !self.status.is_empty() {
            ui.label(RichText::new(&self.status).color(BLUE));
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !dropped.is_empty() {
            self.add_paths(dropped);
        }
        ui.add_space(8.);
        egui::Frame::new()
            .fill(Color32::from_rgb(246, 249, 253))
            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(185, 205, 229)))
            .corner_radius(14)
            .inner_margin(24)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(48.), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, 12., Color32::from_rgb(226, 238, 251));
                    icons::draw(ui.painter(), icon_rect.shrink(9.), "image", BLUE);
                    ui.add_space(5.);
                    ui.label(RichText::new("把图片拖到这里").size(18.).strong());
                    ui.label(RichText::new("或").color(MUTED));
                    if ui
                        .add_enabled_ui(!self.working, |ui| {
                            ui.add_sized(
                                [110., 36.],
                                egui::Button::new(RichText::new("选择图片").size(14.).color(BLUE))
                                    .fill(Color32::WHITE)
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgb(190, 214, 241),
                                    ))
                                    .corner_radius(8),
                            )
                        })
                        .inner
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if let Some(paths) = rfd::FileDialog::new()
                            .add_filter("图片", &["jpg", "jpeg", "png", "webp"])
                            .pick_files()
                        {
                            self.add_paths(paths);
                        }
                    }
                    ui.add_space(4.);
                    ui.label(
                        RichText::new(
                            "支持 JPG、PNG、WebP，最多 30 张；单张不超过 25 MB，单批不超过 200 MB",
                        )
                        .size(12.)
                        .color(MUTED),
                    );
                });
            });
        ui.add_space(8.);
        egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(14)
            .inner_margin(20)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if is_conversion {
                    ui.label(RichText::new("输出格式").size(17.).strong());
                    ui.add_space(8.);
                    ui.add_enabled_ui(!self.working, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (format, label, detail) in [
                                (Format::Png, "PNG", "支持透明背景"),
                                (Format::Jpeg, "JPG", "白色背景"),
                                (Format::Webp, "WebP", "支持透明背景"),
                            ] {
                                let selected = self.output_format == format;
                                let text = RichText::new(format!("{label}\n{detail}"))
                                    .size(13.).color(if selected { BLUE } else { MUTED });
                                if ui.add_sized([145., 50.], egui::Button::new(text)
                                    .fill(if selected { Color32::from_rgb(227,239,253) } else { Color32::from_rgb(245,246,248) })
                                    .stroke(if selected { egui::Stroke::new(1.0_f32, Color32::from_rgb(162,200,241)) } else { egui::Stroke::NONE })
                                    .corner_radius(9))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.output_format = format;
                                }
                            }
                        });
                        ui.add_space(10.);
                        ui.checkbox(&mut self.keep_name, "保留原文件名")
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                    });
                    ui.add_space(5.);
                    ui.label(RichText::new("JPG 不支持透明背景，透明区域将填充为白色；JPG 和 WebP 使用高质量编码。").size(12.).color(MUTED));
                    ui.add_space(8.);
                    let enabled = !self.working && self.ffmpeg.is_some() && self.items.iter().any(|i| !i.invalid);
                    if ui.add_enabled_ui(enabled, |ui| ui.add_sized([124.,38.], egui::Button::new(
                        RichText::new(if self.working {"正在转换…"} else {"开始转换"}).color(Color32::WHITE))
                        .fill(if enabled { BLUE } else { Color32::from_rgb(154,185,220) }).corner_radius(8)))
                        .inner.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.compress(ctx);
                    }
                    if self.working {
                        let completed = self.items.iter().filter(|i| !i.working && !i.invalid).count();
                        let total = self.items.iter().filter(|i| !i.invalid).count();
                        ui.label(format!("正在处理 {completed} / {total}"));
                    }
                    return;
                }
                ui.label(RichText::new("压缩强度").size(17.).strong());
                ui.add_space(8.);
                ui.add_enabled_ui(!self.working, |ui| {
                    let option_width = ((ui.available_width() - 30.) / 4.).clamp(100., 145.);
                    ui.horizontal_wrapped(|ui| {
                        for (level, title, detail) in [
                            (Level::Light, "轻度", "尽量保留画质"),
                            (Level::Normal, "普通", "画质与体积平衡"),
                            (Level::Strong, "强力", "明显减小体积"),
                            (Level::Extreme, "极强", "优先缩小体积"),
                        ] {
                            let selected = self.level == level;
                            let text = RichText::new(format!("{title}\n{detail}"))
                                .size(13.)
                                .color(if selected { BLUE } else { MUTED });
                            if ui
                                .add_sized(
                                    [option_width, 50.],
                                    egui::Button::new(text)
                                        .fill(if selected {
                                            Color32::from_rgb(227, 239, 253)
                                        } else {
                                            Color32::from_rgb(245, 246, 248)
                                        })
                                        .stroke(if selected {
                                            egui::Stroke::new(
                                                1.0_f32,
                                                Color32::from_rgb(162, 200, 241),
                                            )
                                        } else {
                                            egui::Stroke::NONE
                                        })
                                        .corner_radius(9),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.level = level;
                            }
                        }
                    });
                    ui.add_space(10.);
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.png_webp, "PNG 转 WebP，体积更小")
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        ui.add_space(20.);
                        ui.checkbox(&mut self.keep_name, "保留原文件名")
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                    });
                });
                ui.add_space(5.);
                ui.label(
                    RichText::new("PNG 转 WebP 保留透明背景；关闭时使用 PNG 无损压缩。")
                        .size(12.)
                        .color(MUTED),
                );
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    let enabled = !self.working
                        && self.ffmpeg.is_some()
                        && self.items.iter().any(|i| !i.invalid);
                    if ui
                        .add_enabled_ui(enabled, |ui| {
                            ui.add_sized(
                                [124., 38.],
                                egui::Button::new(
                                    RichText::new(if self.working {
                                        "正在压缩…"
                                    } else {
                                        "开始压缩"
                                    })
                                    .color(Color32::WHITE),
                                )
                                .fill(if enabled {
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
                        self.compress(ctx);
                    }
                    if self.working {
                        let complete = self.items.iter().filter(|i| !i.working).count();
                        ui.label(format!("正在处理 {complete} / {}", self.items.len()));
                    }
                });
            });
        if !self.items.is_empty() {
            ui.add_space(8.);
            let done = self.items.iter().filter(|i| i.output.is_some()).count();
            egui::Frame::new()
                .fill(Color32::WHITE)
                .corner_radius(14)
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "共 {} 张    完成 {} 张",
                                self.items.len(),
                                done
                            ))
                            .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled_ui(done > 0 && !self.working, |ui| {
                                    ui.add_sized(
                                        [112., 34.],
                                        egui::Button::new(
                                            RichText::new("打包下载 ZIP").color(Color32::WHITE),
                                        )
                                        .fill(BLUE)
                                        .corner_radius(8),
                                    )
                                })
                                .inner
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.save_zip();
                            }
                            if ui
                                .add_enabled_ui(!self.working, |ui| {
                                    ui.add_sized(
                                        [80., 34.],
                                        egui::Button::new("清空列表")
                                            .fill(Color32::from_rgb(246, 248, 251))
                                            .stroke(egui::Stroke::new(
                                                1.0_f32,
                                                Color32::from_rgb(224, 229, 235),
                                            ))
                                            .corner_radius(8),
                                    )
                                })
                                .inner
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.items.clear();
                            }
                        });
                    });
                    let mut remove = None;
                    let mut save = None;
                    for (i, item) in self.items.iter().enumerate() {
                        ui.separator();
                        ui.add_space(4.);
                        ui.horizontal(|ui| {
                            if let Some(texture) = &item.preview {
                                ui.add(
                                    egui::Image::new(texture).fit_to_exact_size(Vec2::splat(48.)),
                                );
                            } else {
                                icons::show(ui, "image", 48., MUTED);
                            }
                            let text_width = (ui.available_width() - 160.).max(120.);
                            ui.allocate_ui_with_layout(
                                Vec2::new(text_width, 48.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_max_width(text_width);
                                    let name =
                                        item.path.file_name().unwrap_or_default().to_string_lossy();
                                    ui.add(
                                        egui::Label::new(RichText::new(name.as_ref()).strong())
                                            .truncate(),
                                    )
                                    .on_hover_text(name);
                                    let info = if let Some(out) = &item.output {
                                        format!(
                                            "{} → {}    {}    {}",
                                            compression::bytes(item.size),
                                            compression::bytes(out.bytes.len() as u64),
                                            out.extension.to_uppercase(),
                                            if out.original {
                                                "原图更小，已保留"
                                            } else {
                                                "已完成"
                                            }
                                        )
                                    } else if item.working {
                                        if is_conversion {
                                            "转换中"
                                        } else {
                                            "压缩中"
                                        }
                                        .into()
                                    } else if let Some(e) = &item.error {
                                        e.clone()
                                    } else {
                                        format!(
                                            "{}    {}",
                                            compression::bytes(item.size),
                                            if is_conversion {
                                                "待转换"
                                            } else {
                                                "待压缩"
                                            }
                                        )
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&info).size(12.).color(MUTED),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(info);
                                },
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled_ui(!self.working, |ui| {
                                            ui.add_sized(
                                                [58., 32.],
                                                egui::Button::new("移除")
                                                    .fill(Color32::from_rgb(246, 248, 251))
                                                    .corner_radius(8),
                                            )
                                        })
                                        .inner
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                    if item.output.is_some()
                                        && ui
                                            .add_sized(
                                                [58., 32.],
                                                egui::Button::new(
                                                    RichText::new("下载").color(BLUE),
                                                )
                                                .fill(Color32::from_rgb(235, 244, 254))
                                                .corner_radius(8),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                    {
                                        save = Some(i);
                                    }
                                },
                            );
                        });
                        ui.add_space(4.);
                    }
                    if let Some(i) = remove {
                        self.items.remove(i);
                    }
                    if let Some(i) = save {
                        self.save_one(i);
                    }
                    ui.add_space(8.);
                    ui.label(
                        RichText::new(
                            "处理结果保存在本次运行的内存中，关闭软件后会消失，请及时下载。",
                        )
                        .size(12.)
                        .color(MUTED),
                    );
                });
        }
    }
}
impl eframe::App for MagicBox {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::from_rgb(222, 228, 235).to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events(ctx);
        self.sidebar(ctx);
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(25, 16)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.page.is_some() {
                        if ui
                            .add_sized(
                                [82., 32.],
                                egui::Button::new(RichText::new("‹  工具箱").color(MUTED))
                                    .fill(Color32::from_rgb(245, 247, 250))
                                    .corner_radius(8),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.go_back();
                        }
                        ui.label(RichText::new("/").color(MUTED));
                        ui.label(
                            RichText::new(self.page.map(|i| TOOLS[i].name).unwrap_or(""))
                                .size(20.)
                                .strong()
                                .color(TEXT),
                        );
                    } else {
                        ui.label(RichText::new("工具箱").size(20.).strong().color(TEXT));
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(28, 22)),
            )
            .show(ctx, |ui| {
                if self.page.is_none() {
                    self.tools_header(ui);
                    ui.add_space(18.);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let content_width = (ui.available_width() - 20.).max(1.);
                        ui.set_max_width(content_width);
                        ui.set_width(content_width);
                        match self.page {
                            None => self.tools_page(ui),
                            Some(0 | 1) => self.compression_page(ui, ctx),
                            Some(12) => self.pdf.ui(ui, ctx),
                            Some(i) => {
                                ui.label(RichText::new(TOOLS[i].name).size(26.).strong());
                                ui.label(RichText::new(TOOLS[i].description).color(MUTED));
                                ui.add_space(18.);
                                ui.label("该工具还在规划中，敬请期待。");
                            }
                        }
                    });
            });
    }
}
