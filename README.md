# Magic Box 原生版

使用 Rust 和 egui/eframe 构建的 Windows 桌面工具箱，不依赖 Tauri、Node.js 或 WebView。

## 运行和编译

在 PowerShell 进入项目目录后运行 `cargo run`。执行 `cargo build --release` 编译发布版本，生成的程序位于 `target\release\magic-box-native.exe`，可双击运行。exe 本身不是安装程序。首次运行需要联网下载 Rust 依赖，还需要 Rust 和 Visual Studio C++ 桌面开发工具。

## 图片压缩

图片处理由本地 FFmpeg 完成。缺少时，由用户选择自动安装或手动安装。自动安装使用 Gyan.dev 的 Windows 构建并显示下载进度，安装到程序同目录的 `bin` 文件夹；下载和解压的临时文件也放在程序同目录，并在结束后清理。手动安装时，将压缩包 `bin` 中的 `ffmpeg.exe` 及 DLL 放到程序同目录的 `bin` 中，随后点击“重新检测”。程序目录需要有写入权限。收藏记录存放在程序同目录的 `data\favorites.json`。

压缩结果保存在当前页面内存中，离开页面或关闭程序后消失。单张和 ZIP 下载会弹出保存窗口。PNG 转 WebP 默认关闭。

图片格式转换支持 JPG、PNG 和 WebP 批量互转；转 JPG 时透明区域使用白色背景。JPG 与 WebP 使用高质量编码，结果在保存前只保存在内存中。

PDF 转图片支持预览全部页面、按 `1,3,5-8` 等页码选择、输出 PNG 或 JPG、选择 150/200/300 DPI，以及单张保存或 ZIP 保存。页面结果保存在内存中，大小取决于文档及清晰度设置。渲染使用 PDFium（开源 BSD 许可），首次缺少时可手动确认下载到程序目录的 `bin\pdfium.dll`，也可从界面链接手动下载；程序不会自动下载。加密文档可输入密码重新打开。

原有 Tauri 项目保留在 `../magic-box`；除图片压缩、格式转换和 PDF 转图片外，其他工具入口目前为规划中的占位页面。
