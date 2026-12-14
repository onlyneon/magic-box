pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: usize,
}
pub const CATEGORIES: [&str; 6] = [
    "全部工具",
    "图像处理",
    "文件处理",
    "开发辅助",
    "实用工具",
    "我的收藏",
];
pub const TOOLS: [Tool; 13] = [
    Tool {
        id: "image-compress",
        name: "图片压缩",
        description: "批量压缩图片体积，在画质与文件大小之间找到合适的平衡。",
        category: 1,
    },
    Tool {
        id: "image-convert",
        name: "图片格式转换",
        description: "在 JPG、PNG、WebP 等常见图片格式之间快速转换。",
        category: 1,
    },
    Tool {
        id: "image-resize",
        name: "图片尺寸调整",
        description: "按像素或比例缩放图片，也可以一次处理整个文件夹。",
        category: 1,
    },
    Tool {
        id: "image-watermark",
        name: "图片加水印",
        description: "为图片添加文字或图片水印，并预览位置与透明度。",
        category: 1,
    },
    Tool {
        id: "batch-rename",
        name: "批量重命名",
        description: "按规则整理文件名，支持序号、替换文本和预览结果。",
        category: 2,
    },
    Tool {
        id: "duplicate-files",
        name: "重复文件查找",
        description: "比较文件内容，找出重复项，确认后再决定如何清理。",
        category: 2,
    },
    Tool {
        id: "folder-size",
        name: "文件夹体积分析",
        description: "快速查看文件夹空间占用，定位体积较大的内容。",
        category: 2,
    },
    Tool {
        id: "file-hash",
        name: "文件校验值",
        description: "计算常见哈希值，用于核对文件完整性。",
        category: 2,
    },
    Tool {
        id: "json-format",
        name: "JSON 格式化",
        description: "格式化、压缩和校验 JSON 内容，方便阅读与排错。",
        category: 3,
    },
    Tool {
        id: "base64",
        name: "Base64 编解码",
        description: "在文本与 Base64 编码之间转换，支持复制结果。",
        category: 3,
    },
    Tool {
        id: "qr-code",
        name: "二维码生成",
        description: "把文本或链接生成二维码，并保存为图片。",
        category: 4,
    },
    Tool {
        id: "timestamp",
        name: "时间戳转换",
        description: "在时间戳与本地日期时间之间快速转换。",
        category: 4,
    },
    Tool {
        id: "pdf-to-images",
        name: "PDF 转图片",
        description: "预览 PDF 页面，选择全部页面或指定页码导出图片。",
        category: 2,
    },
];
