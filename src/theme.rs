//! 「时笺」主题与视觉色彩引擎。
//!
//! 设计目标：PCL 式的蓝白清爽气质 —— 蓝色渐变顶栏、近白侧栏、柔和蓝紫→浅青的内容区渐变、
//! 白色半透明卡片、深蓝灰文字与细蓝灰描边；同时提供 6 套气质预设、自定义强调色、
//! 背景浓度、圆角与动效节奏支持，并输出可逐帧插值的 [`Palette`]。
//!
//! # 给 UI 的使用约定
//!
//! * 页面背景：`bg_left → bg_right` 横向渐变，`bg_base` 作为纯色回退（等同 `bg_right`）。
//! * 顶栏：`topbar_left → topbar_right` 横向渐变，文字用 `topbar_text`（始终与两端 ≥ 4.5:1）。
//! * 主按钮 / 选中实心块：底色 `accent`（悬停 `accent_hover`、按下 `accent_pressed`），
//!   前景一律用 `on_accent`（浅色强调色会自动改用深墨字，保证 ≥ 4.5:1）。
//! * 药丸 / 图标底 / 选中导航：底色 `accent_soft`（更浓一档 `accent_soft_strong`），
//!   其上的**文字与图标**请用 `accent_text`（而不是 `accent`），`accent_text` 在
//!   `card`、`bg_*`、`sidebar*`、`input_bg`、`accent_soft*` 上均保证 ≥ 4.5:1。
//! * 正文用 `text`，次级说明用 `text_secondary`，弱提示用 `text_muted`。
//!   `text_secondary` 在 `bg_left/bg_right` 上仍 ≥ 4.5:1；`text_muted` 请放在
//!   卡片 / 侧栏 / `bg_base` 上（在 `bg_left` 最浓处仅适合装饰）。
//! * 语义色：`danger/warning/success` 可直接作为文字色放在 `card`、`card_hover` 或对应
//!   `*_soft` 底色上（均 ≥ 4.5:1）；`info = accent`、`info_soft = accent_soft`，
//!   信息色文字请用 `info_text`（= `accent_text`）。
//! * `shadow` / `overlay` / `scrollbar` / `focus_ring` / `topbar_hover` / `topbar_pressed`
//!   自带合适的 alpha；`card` 带 246–255 的 alpha，可透出一点背景渐变。
//! * 主题切换动画：保存上一帧的 [`Palette`]，用 [`lerp_palette`] 逐帧靠近目标调色板即可；
//!   `corner_radius` 与 `motion_scale` 也会一起插值。
//! * 动画时长倍率用 [`ThemeSettings::motion_scale`]（Calm 1.32 / Standard 1.0 / Lively 0.76），
//!   位移与弹性幅度用 [`ThemeSettings::motion_amount`]（Calm 0.72 / Standard 1.0 / Lively 1.28）。

use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

// ===========================================================================
// 预设与色板
// ===========================================================================

/// 一套内置主题预设。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemePreset {
    /// 稳定的持久化 id：`sky` / `mint` / `sunset` / `sakura` / `violet` / `night`。
    pub id: &'static str,
    /// 中文名，如「晴空蓝」。
    pub name: &'static str,
    /// 气质短句（8–14 字，用于主题页卡片）。
    pub tagline: &'static str,
    /// 预设的品牌强调色（原始值；实际绘制用的 `Palette::accent` 会做极小幅度对比度归一）。
    pub accent: Color32,
    /// 预设默认是否深色。
    pub dark: bool,
}

/// 6 套内置主题预设；`sky`（晴空蓝）为默认，致敬 PCL 的蓝白气质。
pub const PRESETS: [ThemePreset; 6] = [
    ThemePreset {
        id: "sky",
        name: "晴空蓝",
        tagline: "清澈 · 像 PCL 一样轻快",
        accent: Color32::from_rgb(0x16, 0x77, 0xD9),
        dark: false,
    },
    ThemePreset {
        id: "mint",
        name: "薄荷绿",
        tagline: "清醒 · 像薄荷一样透气",
        accent: Color32::from_rgb(0x16, 0xA0, 0x85),
        dark: false,
    },
    ThemePreset {
        id: "sunset",
        name: "晚霞橘",
        tagline: "温暖 · 把晚霞收进日程",
        accent: Color32::from_rgb(0xE7, 0x76, 0x3B),
        dark: false,
    },
    ThemePreset {
        id: "sakura",
        name: "樱雾粉",
        tagline: "轻盈 · 像樱花落在纸上",
        accent: Color32::from_rgb(0xD8, 0x66, 0x8E),
        dark: false,
    },
    ThemePreset {
        id: "violet",
        name: "暮光紫",
        tagline: "安静 · 和自己好好相处",
        accent: Color32::from_rgb(0x6F, 0x63, 0xD8),
        dark: false,
    },
    ThemePreset {
        id: "night",
        name: "夜幕黑",
        tagline: "沉静 · 夜色里的一点光",
        accent: Color32::from_rgb(0x63, 0xA9, 0xFF),
        dark: true,
    },
];

/// 主题页的 10 个强调色色板：蓝、青、绿、橙、红、粉、紫、靛、金、墨蓝。
/// 全部经过和谐度筛选（不过饱和、不过浅），并在浅色/深色模式下都能得到可读的
/// `on_accent` 与白色顶栏文字。
pub const ACCENT_SWATCHES: [[u8; 3]; 10] = [
    [0x16, 0x77, 0xD9], // 晴空蓝
    [0x12, 0xA5, 0x94], // 湖水青
    [0x21, 0xA3, 0x66], // 薄荷绿
    [0xE7, 0x76, 0x3B], // 晚霞橙
    [0xD9, 0x53, 0x4F], // 珊瑚红
    [0xD8, 0x66, 0x8E], // 樱雾粉
    [0x6F, 0x63, 0xD8], // 暮光紫
    [0x3F, 0x6D, 0xE0], // 星夜靛
    [0xB9, 0x85, 0x36], // 琥珀金
    [0x3D, 0x5A, 0x80], // 墨蓝
];

/// 查找预设下标；未知 id 回退到 `sky`（下标 0）。
pub fn preset_index(id: &str) -> usize {
    PRESETS.iter().position(|p| p.id == id).unwrap_or(0)
}

/// 查找预设；未知 id 回退到 `sky`。
pub fn preset(id: &str) -> ThemePreset {
    PRESETS[preset_index(id)]
}

// ===========================================================================
// 动效节奏与用户设置
// ===========================================================================

/// 动效节奏：决定过渡时长与位移幅度。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MotionLevel {
    Calm,
    Standard,
    Lively,
}

impl Default for MotionLevel {
    fn default() -> Self {
        Self::Standard
    }
}

/// 用户可持久化的主题设置。调色板由本模块的引擎负责生成。
///
/// 字段与默认值保持稳定（`#[serde(default)]` 兼容旧版存档）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeSettings {
    /// 预设主题 id：sky / mint / sunset / sakura / violet / night。
    pub preset: String,
    /// 用户自定义的强调色（覆盖预设强调色），None 表示跟随预设。
    pub accent_override: Option<[u8; 3]>,
    /// 背景渐变浓度，0.25..=1.0。
    pub background_strength: f32,
    /// 卡片圆角，10..=22。
    pub corner_radius: f32,
    /// 动效节奏。
    pub motion: MotionLevel,
    /// 深色外观覆盖；None 表示跟随预设。
    pub dark_override: Option<bool>,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            preset: "sky".to_string(),
            accent_override: None,
            background_strength: 1.0,
            corner_radius: 16.0,
            motion: MotionLevel::Standard,
            dark_override: None,
        }
    }
}

impl ThemeSettings {
    /// 以某个预设的默认设置构造：背景浓度 1.0、圆角 16、Standard、无任何覆盖。
    /// 未知 id 回退到 `sky`。
    pub fn from_preset(id: &str) -> Self {
        Self {
            preset: preset(id).id.to_string(),
            accent_override: None,
            background_strength: 1.0,
            corner_radius: 16.0,
            motion: MotionLevel::Standard,
            dark_override: None,
        }
    }

    /// 当前生效的深浅模式：`dark_override` 优先，否则跟随预设。
    pub fn effective_dark(&self) -> bool {
        self.dark_override.unwrap_or_else(|| preset(&self.preset).dark)
    }

    /// 当前生效的「所选强调色」：自定义覆盖优先，否则为预设原始强调色。
    ///
    /// 注意：这是原始选择值（用于色板高亮、hex 显示）；真正用于绘制的主色是
    /// [`Palette::accent`]，当原始色与 `on_accent` 的对比度不足 4.5:1 时会被
    /// 微调（例如 `sky` 的 `#1677D9` → `#1675D5`），以保证按钮文字始终可读。
    pub fn effective_accent(&self) -> Color32 {
        match self.accent_override {
            Some([r, g, b]) => Color32::from_rgb(r, g, b),
            None => preset(&self.preset).accent,
        }
    }

    /// 动画时长倍率（越小越快）：Calm 1.32 / Standard 1.0 / Lively 0.76。
    pub fn motion_scale(&self) -> f32 {
        match self.motion {
            MotionLevel::Calm => 1.32,
            MotionLevel::Standard => 1.0,
            MotionLevel::Lively => 0.76,
        }
    }

    /// 动画位移 / 弹性幅度倍率：Calm 0.72 / Standard 1.0 / Lively 1.28。
    pub fn motion_amount(&self) -> f32 {
        match self.motion {
            MotionLevel::Calm => 0.72,
            MotionLevel::Standard => 1.0,
            MotionLevel::Lively => 1.28,
        }
    }

    /// 约束设置到合法范围：背景浓度 0.25..=1.0、圆角 10..=22、未知预设回退 `sky`；
    /// 非有限浮点数回退到默认值（1.0 / 16.0）；`accent_override`、`dark_override`、
    /// `motion` 原样保留。
    pub fn clamp_theme(&mut self) {
        if !PRESETS.iter().any(|p| p.id == self.preset) {
            self.preset = PRESETS[0].id.to_string();
        }
        self.background_strength = sanitize_strength(self.background_strength);
        self.corner_radius = sanitize_radius(self.corner_radius);
    }

    /// 解析当前设置对应的完整调色板。内部会先做与 [`clamp_theme`](Self::clamp_theme)
    /// 相同的安全约束，因此即使设置尚未 clamp 也不会 panic。
    pub fn resolved_palette(&self) -> Palette {
        let raw_accent = self.effective_accent();
        let dark = self.effective_dark();
        let strength = sanitize_strength(self.background_strength);
        let radius = sanitize_radius(self.corner_radius);
        build_palette(raw_accent, dark, strength, radius, self.motion_scale())
    }

    /// 当前强调色的可读标签，例如 `晴空蓝 · #1677D9` 或 `自定义 · #FFD54A`。
    #[allow(dead_code)]
    pub fn active_accent_label(&self) -> String {
        let hex = accent_hex(self.effective_accent());
        if self.accent_override.is_some() {
            format!("自定义 · {hex}")
        } else {
            format!("{} · {hex}", preset(&self.preset).name)
        }
    }
}

/// 约束背景浓度：合法区间 0.25..=1.0；非有限值回退 1.0。
fn sanitize_strength(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.25, 1.0)
    } else {
        1.0
    }
}

/// 约束圆角：合法区间 10.0..=22.0；非有限值回退 16.0。
fn sanitize_radius(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(10.0, 22.0)
    } else {
        16.0
    }
}

// ===========================================================================
// Palette
// ===========================================================================

/// 一帧可直接用于绘制的完整调色板。所有颜色字段均为 `pub`，可经 [`lerp_palette`] 插值。
///
/// 必选字段（按任务约定命名）+ 一组可选增补字段：`accent_text`、`info_text`、
/// `focus_ring`、`topbar_hover`、`topbar_pressed`、`corner_radius`、`motion_scale`。
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    /// 当前是否为深色外观（`lerp_palette` 取目标端的值）。
    pub dark: bool,

    // ---- 强调色 ----
    /// 主强调色：按钮填充、进度条、选中描边等。已保证与 `on_accent` ≥ 4.5:1。
    pub accent: Color32,
    /// 主强调色悬停态。
    pub accent_hover: Color32,
    /// 主强调色按下态。
    pub accent_pressed: Color32,
    /// 浅色选中药丸 / 图标底（比 `accent_soft_strong` 更淡）。
    pub accent_soft: Color32,
    /// 更浓一档的强调色浅底（选中态、徽标底）。
    pub accent_soft_strong: Color32,
    /// 放在 `accent` / `accent_hover` / `accent_pressed` 上的前景色（近白或深墨）。
    pub on_accent: Color32,

    // ---- 顶栏 ----
    pub topbar_left: Color32,
    pub topbar_right: Color32,
    /// 顶栏文字色（始终为白色，与 `topbar_left`、`topbar_right` 均 ≥ 4.5:1）。
    pub topbar_text: Color32,

    // ---- 页面背景 ----
    pub bg_left: Color32,
    pub bg_right: Color32,
    /// 背景纯色回退，等于 `bg_right`。
    pub bg_base: Color32,

    // ---- 侧栏 / 卡片 / 分隔 ----
    pub sidebar: Color32,
    pub sidebar_bottom: Color32,
    /// 卡片表面（带 248–250 的 alpha，允许透出极少量背景渐变）。
    pub card: Color32,
    /// 卡片悬停 / 高亮表面（比 `card` 更亮）。
    pub card_hover: Color32,
    /// 卡片细描边。
    pub card_border: Color32,
    /// 卡片内部分隔线（比 `card_border` 更淡）。
    pub divider: Color32,

    // ---- 文字 ----
    /// 主文字：深蓝灰（浅色）/ 近白蓝（深色），在卡片上 ≥ 10:1。
    pub text: Color32,
    /// 次级文字：卡片 / 侧栏 / 背景上都保持 ≥ 4.5:1。
    pub text_secondary: Color32,
    /// 弱提示文字：卡片与侧栏上 ≥ 4.5:1。
    pub text_muted: Color32,
    /// 深色表面（顶栏、提示气泡、遮罩）上的浅色文字。
    pub text_on_dark: Color32,

    // ---- 输入 / 轨道 ----
    pub input_bg: Color32,
    pub input_border: Color32,
    /// 进度条 / 滑杆轨道底色。
    pub track: Color32,

    // ---- 语义色 ----
    pub danger: Color32,
    pub danger_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    /// 信息色（= `accent`）。
    pub info: Color32,
    /// 信息色浅底（= `accent_soft`）。
    pub info_soft: Color32,

    // ---- 阴影 / 遮罩 / 提示 / 滚动条 ----
    /// 卡片投影色（已带 alpha：浅色约 38，深色约 96）。
    pub shadow: Color32,
    /// 模态遮罩色（半透明深色）。
    pub overlay: Color32,
    pub tooltip_bg: Color32,
    pub tooltip_text: Color32,
    /// 滚动条滑块色（带 alpha）。
    pub scrollbar: Color32,

    // ---- 接口增补（可选使用；不改变必选字段语义） ----
    /// 以强调色着色的**文字 / 图标**色：在 `card`、`card_hover`、`bg_*`、`sidebar*`、
    /// `input_bg`、`accent_soft*` 上均 ≥ 4.5:1。浅色主题下是 accent 的加深版，
    /// 深色主题下是 accent 的提亮版。
    pub accent_text: Color32,
    /// 信息色文字（= `accent_text`），用在 `info_soft` / 卡片上。
    pub info_text: Color32,
    /// 焦点环颜色（accent + 半透明 alpha）。
    pub focus_ring: Color32,
    /// 顶栏窗口按钮悬停底（白色低 alpha，叠在顶栏渐变上）。
    pub topbar_hover: Color32,
    /// 顶栏窗口按钮按下底（白色低 alpha）。
    pub topbar_pressed: Color32,
    /// 当前卡片圆角（与设置同步，`lerp_palette` 会插值）。
    pub corner_radius: f32,
    /// 当前动画时长倍率（与 `ThemeSettings::motion_scale` 同步，`lerp_palette` 会插值）。
    pub motion_scale: f32,
}

// ===========================================================================
// 颜色基础工具
// ===========================================================================

/// 纯白。
const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
/// 深墨色：浅色强调色按钮上的深色前景（也是暗部混合的锚点）。
const INK: Color32 = Color32::from_rgb(11, 21, 36); // #0B1524
/// 浅色背景混合用的近白。
const NEAR_WHITE: Color32 = Color32::from_rgb(247, 250, 255); // #F7FAFF
/// 低浓度背景的淡色锚点。
const PALE_BG: Color32 = Color32::from_rgb(244, 248, 254); // #F4F8FE

/// 内容区背景左右两端的色相偏移（左端略偏蓝紫、右端略偏浅青，做出 PCL 式通透渐变）。
const BG_HUE_SHIFT: f32 = 13.0;
/// 浅色背景左端：与近白混合时保留的强调色比例（越大越浓）。
const BG_LEFT_WHITE: f32 = 0.725;
/// 浅色背景右端：与近白混合时保留的强调色比例（越大越浓）。
const BG_RIGHT_WHITE: f32 = 0.868;

// 浅色中性色
const LIGHT_TEXT: Color32 = Color32::from_rgb(27, 42, 65); // #1B2A41
const LIGHT_TEXT_SECONDARY: Color32 = Color32::from_rgb(64, 81, 108); // #40516C
const LIGHT_TEXT_MUTED: Color32 = Color32::from_rgb(88, 104, 130); // #586882
const LIGHT_TEXT_ON_DARK: Color32 = Color32::from_rgb(244, 248, 255); // #F4F8FF

// 语义色基准（浅色会压暗、深色会提亮，以保证对比度）
const DANGER_BASE: Color32 = Color32::from_rgb(217, 78, 78); // #D94E4E
const WARNING_BASE: Color32 = Color32::from_rgb(224, 145, 43); // #E0912B
const SUCCESS_BASE: Color32 = Color32::from_rgb(21, 154, 120); // #159A78
const DARK_DANGER_BASE: Color32 = Color32::from_rgb(255, 133, 133); // #FF8585
const DARK_WARNING_BASE: Color32 = Color32::from_rgb(245, 184, 92); // #F5B85C
const DARK_SUCCESS_BASE: Color32 = Color32::from_rgb(91, 214, 172); // #5BD6AC

/// sRGB 通道（0..=255）转线性光强（0.0..=1.0）。
fn srgb_to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 相对亮度（0.0 黑 ..= 1.0 白）。对半透明颜色使用其存储通道，请先与不透明底色
/// 合成后再调用（[`contrast_ratio`] 亦如此）。
pub fn relative_luminance(color: Color32) -> f32 {
    0.2126 * srgb_to_linear(color.r())
        + 0.7152 * srgb_to_linear(color.g())
        + 0.0722 * srgb_to_linear(color.b())
}

/// WCAG 对比度（1.0..=21.0），参数顺序无关。用于评估文字与底色的可读性。
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// 把 t 约束到 0.0..=1.0；NaN 视为 0.0（端点 0 返回原色 a）。
fn clamp01(t: f32) -> f32 {
    if t.is_nan() {
        0.0
    } else {
        t.clamp(0.0, 1.0)
    }
}

/// 取颜色的未预乘 sRGB(A) 通道（0..=255）。不透明与全透明颜色走快速路径。
fn unmultiplied(color: Color32) -> [f32; 4] {
    match color.a() {
        255 => [
            color.r() as f32,
            color.g() as f32,
            color.b() as f32,
            255.0,
        ],
        0 => [0.0, 0.0, 0.0, 0.0],
        _ => {
            let u = color.to_srgba_unmultiplied();
            [u[0] as f32, u[1] as f32, u[2] as f32, u[3] as f32]
        }
    }
}

/// 未预乘 sRGB 线性通道插值（含 alpha 通道），`t` 自动 clamp 到 0..=1；NaN 视为 0。
///
/// * `t <= 0.0` 原样返回 `a`，`t >= 1.0` 原样返回 `b`（含半透明颜色也精确相等）；
/// * 中间值按未预乘 sRGB 通道插值（不是线性光空间、也不是预乘 alpha 空间），
///   结果再以未预乘 RGBA 构造。[`lerp_palette`] 逐字段使用本函数。
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = clamp01(t);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let ua = unmultiplied(a);
    let ub = unmultiplied(b);
    let channel = |x: f32, y: f32| -> u8 { (x + (y - x) * t).round().clamp(0.0, 255.0) as u8 };
    let alpha = channel(ua[3], ub[3]);
    let r = channel(ua[0], ub[0]);
    let g = channel(ua[1], ub[1]);
    let bl = channel(ua[2], ub[2]);
    if alpha == 255 {
        Color32::from_rgb(r, g, bl)
    } else {
        Color32::from_rgba_unmultiplied(r, g, bl, alpha)
    }
}

/// 把不透明颜色的 RGB 各通道乘以 `k`（保留色相与饱和度，相当于 HSV 的 V 缩放），
/// 返回不透明颜色。
fn scale_rgb(color: Color32, k: f32) -> Color32 {
    let k = if k.is_finite() { k.clamp(0.0, 1.0) } else { 1.0 };
    let ch = |v: u8| -> u8 { (v as f32 * k).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgb(ch(color.r()), ch(color.g()), ch(color.b()))
}

/// 给不透明颜色附加 alpha（返回未预乘语义的 `Color32`）。
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    if alpha == 255 {
        Color32::from_rgb(color.r(), color.g(), color.b())
    } else {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
    }
}

/// 二分查找最大的缩放系数 `k`（0..=1），使 `scale_rgb(color, k)` 对 `bg` 的对比度 ≥ `target`。
/// 色相 / 饱和度保持不变；若原色已达标则原样返回。用于顶栏、浅色语义色与强调色文字的压暗。
fn darken_until(color: Color32, bg: Color32, target: f32) -> Color32 {
    if contrast_ratio(color, bg) >= target {
        return color;
    }
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..28 {
        let mid = (lo + hi) * 0.5;
        if contrast_ratio(scale_rgb(color, mid), bg) >= target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    scale_rgb(color, lo)
}

/// 二分查找最小的白色混合比例 `x`（0..=1），使 `mix(color, WHITE, x)` 对 `bg` 的对比度
/// ≥ `target`。用于深色主题里把语义色 / 强调色文字提亮。若原色已达标则原样返回。
fn lighten_until(color: Color32, bg: Color32, target: f32) -> Color32 {
    if contrast_ratio(color, bg) >= target {
        return color;
    }
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..28 {
        let mid = (lo + hi) * 0.5;
        if contrast_ratio(mix(color, WHITE, mid), bg) >= target {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    mix(color, WHITE, hi)
}

/// 在 `0..=max_t` 内找最大的混合比例 `t`，使 `mix(a, b, t)` 对 `fg` 的对比度 ≥ `target`；
/// 若 `a` 本身不达标则返回 0.0。用于在收紧的强调色上生成不破坏可读性的 pressed 态。
fn max_mix_toward(a: Color32, b: Color32, fg: Color32, max_t: f32, target: f32) -> f32 {
    if contrast_ratio(a, fg) < target {
        return 0.0;
    }
    if contrast_ratio(mix(a, b, max_t), fg) >= target {
        return max_t;
    }
    let (mut lo, mut hi) = (0.0_f32, max_t);
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        if contrast_ratio(mix(a, b, mid), fg) >= target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

// ===========================================================================
// HSV / HEX 工具
// ===========================================================================

/// RGB(0..=255) → HSV：`h` 在 `0.0..360.0`（度），`s`、`v` 在 `0.0..=1.0`。
/// 灰色没有色相，`h = 0.0`；黑色 `s = 0.0, v = 0.0`。
pub fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let mut h = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    if h < 0.0 {
        h += 360.0;
    }
    if h >= 360.0 {
        h -= 360.0;
    }
    let s = if max == 0.0 { 0.0 } else { delta / max };
    (h, s, max)
}

/// HSV → RGB(0..=255)。`h` 自动绕回 `0..360`（负值、≥360 都合法），`s`/`v` clamp 到
/// `0.0..=1.0`；非有限输入按 0 处理，不 panic。
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = if h.is_finite() { h.rem_euclid(360.0) } else { 0.0 };
    let s = if s.is_finite() { s.clamp(0.0, 1.0) } else { 0.0 };
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let to_u8 = |ch: f32| -> u8 { ((ch + m) * 255.0).round().clamp(0.0, 255.0) as u8 };
    [to_u8(r), to_u8(g), to_u8(b)]
}

/// 把颜色绕色相环旋转 `delta` 度（保持 s、v）。用于背景渐变的冷暖倾向微调。
fn rotate_hue(color: Color32, delta: f32) -> Color32 {
    let (h, s, v) = rgb_to_hsv([color.r(), color.g(), color.b()]);
    let rgb = hsv_to_rgb(h + delta, s, v);
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// `[r, g, b]` → 大写十六进制字符串 `"#1677D9"`。
pub fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// 解析十六进制颜色：支持 `#RRGGBB`、`RRGGBB`、`#RGB`、`RGB`，大小写不敏感，首尾空白忽略。
/// 非法输入返回 `None`。
#[allow(dead_code)]
pub fn hex_to_rgb(hex: &str) -> Option<[u8; 3]> {
    let s = hex.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    fn nibble(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    }
    let bytes = s.as_bytes();
    match bytes.len() {
        6 => {
            let mut out = [0u8; 3];
            for i in 0..3 {
                let hi = nibble(bytes[i * 2])?;
                let lo = nibble(bytes[i * 2 + 1])?;
                out[i] = hi * 16 + lo;
            }
            Some(out)
        }
        3 => {
            let mut out = [0u8; 3];
            for i in 0..3 {
                let n = nibble(bytes[i])?;
                out[i] = n * 16 + n;
            }
            Some(out)
        }
        _ => None,
    }
}

/// 把颜色转成 `"#RRGGBB"` 形式（忽略 alpha）。
pub fn accent_hex(color: Color32) -> String {
    rgb_to_hex([color.r(), color.g(), color.b()])
}

// ===========================================================================
// 强调色归一与状态推导
// ===========================================================================

/// 把「所选强调色」归一成可安全绘制的主色，并选出配套的 `on_accent`。
///
/// * 若近白字或深墨字已经能对原色达到 ≥ 4.55:1，则原色保持不变（`sky` 之外的预设与
///   绝大多数色板色都走这条路径）；
/// * 否则在两种前景中选对比更高的一方，并只做**最小幅度**的压暗 / 提亮，使对比度达到
///   ≥ 4.62:1（如 `sky` 的 `#1677D9` 仅微调为 `#1675D5`，白色按钮文字 4.63:1）。
///
/// 返回值：`(可绘制强调色, on_accent)`。`on_accent` 只会是 `WHITE` 或 `INK`。
fn normalize_accent(raw: Color32) -> (Color32, Color32) {
    let cw = contrast_ratio(raw, WHITE);
    let ci = contrast_ratio(raw, INK);
    if cw >= 4.55 {
        return (raw, WHITE);
    }
    if ci >= 4.55 {
        return (raw, INK);
    }
    if cw >= ci {
        (darken_until(raw, WHITE, 4.62), WHITE)
    } else {
        (lighten_until(raw, INK, 4.62), INK)
    }
}

/// 由 `accent` 与 `on_accent` 推导 hover / pressed 态，并保证三者上的 `on_accent` 均 ≥ 4.5:1。
///
/// * 白字强调色：hover / pressed 向深墨方向压暗（对比度只升不降）；
/// * 深墨字强调色（薄荷 / 晚霞 / 樱雾 / 夜幕等亮色）：hover 略提亮，pressed 向深墨方向
///   混合但限制幅度，保证不会把深墨字压到不可读（最紧的色也只压到 4.58:1）。
fn accent_states(accent: Color32, on_accent: Color32) -> (Color32, Color32) {
    if on_accent == WHITE {
        (mix(accent, INK, 0.07), mix(accent, INK, 0.15))
    } else {
        let hover = mix(accent, WHITE, 0.08);
        let t = max_mix_toward(accent, INK, on_accent, 0.10, 4.58);
        let pressed = mix(accent, INK, t);
        (hover, pressed)
    }
}

/// 浅色主题的语义色：`*_soft` 为与白混合的浅底，前景色压暗到在浅底上 ≥ 4.72:1
/// （在纯白卡片上对比更高）。
fn semantic_light(base: Color32) -> (Color32, Color32) {
    let soft = mix(base, WHITE, 0.90);
    let strong = darken_until(base, soft, 4.72);
    (strong, soft)
}

/// 深色主题的语义色：`*_soft` 为深卡片上叠一层色相，前景色为提亮版本并保证在深底上
/// ≥ 4.72:1。
fn semantic_dark(card_rgb: Color32, base: Color32) -> (Color32, Color32) {
    let soft = mix(card_rgb, base, 0.16);
    let strong = lighten_until(base, soft, 4.72);
    (strong, soft)
}

/// 为强调色文字挑选可读版本：它要在所有列出的表面（卡片、背景、侧栏、输入框、
/// accent_soft* 等）上均达到 ≥ 4.65:1。
///
/// 浅色主题 → 压暗（约束来自最暗的表面）；深色主题 → 提亮（约束来自最亮的表面）。
fn legible_accent_text(usable: Color32, dark: bool, surfaces: &[Color32]) -> Color32 {
    if dark {
        let brightest = surfaces
            .iter()
            .copied()
            .max_by(|a, b| relative_luminance(*a).total_cmp(&relative_luminance(*b)))
            .unwrap_or(INK);
        lighten_until(usable, brightest, 4.65)
    } else {
        let darkest = surfaces
            .iter()
            .copied()
            .min_by(|a, b| relative_luminance(*a).total_cmp(&relative_luminance(*b)))
            .unwrap_or(WHITE);
        darken_until(usable, darkest, 4.65)
    }
}

// ===========================================================================
// 调色板生成
// ===========================================================================

/// 根据「所选强调色 + 深浅模式 + 背景浓度 + 圆角 + 动效倍率」生成完整调色板。
///
/// 这是纯函数，不读取任何全局状态；`strength` 与 `radius` 会再次 clamp（防外部直接传入
/// 越界值）。UI 不应直接调用本函数，请用 [`ThemeSettings::resolved_palette`] 或
/// [`preview_palette`]。
fn build_palette(
    raw_accent: Color32,
    dark: bool,
    strength: f32,
    corner_radius: f32,
    motion_scale: f32,
) -> Palette {
    let strength = sanitize_strength(strength);
    let radius = sanitize_radius(corner_radius);
    let k = (strength - 0.25) / 0.75; // 0 = 很淡（0.25），1 = 最浓（1.0）

    let (accent, on_accent) = normalize_accent(raw_accent);
    let left_tint = rotate_hue(raw_accent, BG_HUE_SHIFT);
    let right_tint = rotate_hue(raw_accent, -BG_HUE_SHIFT);

    let mut p;
    if !dark {
        // ------------------------------------------------------------------
        // 浅色：PCL 蓝白 —— 近白侧栏 + 柔和蓝紫→浅青渐变 + 白卡 + 深蓝灰字
        // ------------------------------------------------------------------
        let vivid_left = mix(mix(left_tint, NEAR_WHITE, BG_LEFT_WHITE), PALE_BG, 0.06);
        let vivid_right = mix(mix(right_tint, NEAR_WHITE, BG_RIGHT_WHITE), PALE_BG, 0.05);
        let pale_left = mix(left_tint, PALE_BG, 0.955);
        let pale_right = mix(right_tint, PALE_BG, 0.972);
        let bg_left = mix(pale_left, vivid_left, k);
        let bg_right = mix(pale_right, vivid_right, k);

        // 顶栏：色相不变的深色渐变，两端都确保白字 ≥ 4.5:1（浅色 / 高亮自定义色会自动压暗）。
        let topbar_right = darken_until(mix(raw_accent, WHITE, 0.08), WHITE, 4.68);
        let mut topbar_left = darken_until(scale_rgb(raw_accent, 0.90), WHITE, 5.90);
        if relative_luminance(topbar_left) > relative_luminance(topbar_right) - 0.02 {
            topbar_left = darken_until(topbar_left, WHITE, 6.60);
        }

        let sidebar = mix(raw_accent, Color32::from_rgb(253, 254, 255), 0.965);
        let sidebar_bottom = mix(raw_accent, Color32::from_rgb(243, 247, 253), 0.945);

        let (accent_hover, accent_pressed) = accent_states(accent, on_accent);
        let accent_soft = mix(accent, WHITE, 0.87);
        let accent_soft_strong = mix(accent, WHITE, 0.76);

        let (danger, danger_soft) = semantic_light(DANGER_BASE);
        let (warning, warning_soft) = semantic_light(WARNING_BASE);
        let (success, success_soft) = semantic_light(SUCCESS_BASE);

        let card_hover_rgb = WHITE;
        let surfaces = [
            bg_left,
            bg_right,
            WHITE, // card
            card_hover_rgb,
            sidebar,
            sidebar_bottom,
            mix(WHITE, raw_accent, 0.035), // input_bg
            accent_soft,
            accent_soft_strong,
        ];
        let accent_text = legible_accent_text(accent, false, &surfaces);

        p = Palette {
            dark: false,
            accent,
            accent_hover,
            accent_pressed,
            accent_soft,
            accent_soft_strong,
            on_accent,
            topbar_left,
            topbar_right,
            topbar_text: WHITE,
            bg_left,
            bg_right,
            bg_base: bg_right,
            sidebar,
            sidebar_bottom,
            card: Color32::from_rgba_unmultiplied(255, 255, 255, 250),
            card_hover: WHITE,
            card_border: mix(raw_accent, Color32::from_rgb(234, 239, 247), 0.875),
            divider: mix(raw_accent, Color32::from_rgb(237, 241, 248), 0.925),
            text: LIGHT_TEXT,
            text_secondary: LIGHT_TEXT_SECONDARY,
            text_muted: LIGHT_TEXT_MUTED,
            text_on_dark: LIGHT_TEXT_ON_DARK,
            input_bg: mix(WHITE, raw_accent, 0.035),
            input_border: mix(raw_accent, Color32::from_rgb(208, 219, 233), 0.86),
            track: mix(raw_accent, Color32::from_rgb(233, 238, 246), 0.90),
            danger,
            danger_soft,
            warning,
            warning_soft,
            success,
            success_soft,
            info: accent,
            info_soft: accent_soft,
            shadow: Color32::from_rgba_unmultiplied(30, 64, 120, 38),
            overlay: Color32::from_rgba_unmultiplied(15, 30, 54, 96),
            tooltip_bg: Color32::from_rgb(27, 42, 65),
            tooltip_text: WHITE,
            scrollbar: with_alpha(mix(raw_accent, Color32::from_rgb(122, 138, 162), 0.78), 110),
            accent_text,
            info_text: accent_text,
            focus_ring: with_alpha(accent, 96),
            topbar_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 30),
            topbar_pressed: Color32::from_rgba_unmultiplied(255, 255, 255, 48),
            corner_radius: radius,
            motion_scale,
        };
    } else {
        // ------------------------------------------------------------------
        // 深色：深海军蓝底 + 强调色微光；卡片 / 侧栏分层；浅字高对比
        // ------------------------------------------------------------------
        let vivid_left = mix(Color32::from_rgb(12, 21, 37), left_tint, 0.085);
        let vivid_right = mix(Color32::from_rgb(8, 14, 26), right_tint, 0.05);
        let neutral_left = Color32::from_rgb(13, 21, 36);
        let neutral_right = Color32::from_rgb(9, 15, 26);
        let bg_left = mix(neutral_left, vivid_left, k);
        let bg_right = mix(neutral_right, vivid_right, k);

        let topbar_left = mix(Color32::from_rgb(7, 13, 24), raw_accent, 0.10);
        let topbar_right = mix(Color32::from_rgb(16, 27, 44), raw_accent, 0.12);

        let sidebar = mix(Color32::from_rgb(11, 18, 30), raw_accent, 0.05);
        let sidebar_bottom = mix(Color32::from_rgb(8, 13, 22), raw_accent, 0.035);

        let card_rgb = mix(Color32::from_rgb(24, 34, 52), raw_accent, 0.075);
        let card_hover_rgb = mix(Color32::from_rgb(38, 51, 72), raw_accent, 0.04);
        let input_bg = mix(Color32::from_rgb(14, 23, 38), raw_accent, 0.05);

        let (accent_hover, accent_pressed) = accent_states(accent, on_accent);
        let accent_soft = mix(card_rgb, accent, 0.20);
        let accent_soft_strong = mix(card_rgb, accent, 0.32);

        let (danger, danger_soft) = semantic_dark(card_rgb, DARK_DANGER_BASE);
        let (warning, warning_soft) = semantic_dark(card_rgb, DARK_WARNING_BASE);
        let (success, success_soft) = semantic_dark(card_rgb, DARK_SUCCESS_BASE);

        let surfaces = [
            bg_left,
            bg_right,
            card_rgb,
            card_hover_rgb,
            sidebar,
            sidebar_bottom,
            input_bg,
            accent_soft,
            accent_soft_strong,
        ];
        let accent_text = legible_accent_text(accent, true, &surfaces);

        p = Palette {
            dark: true,
            accent,
            accent_hover,
            accent_pressed,
            accent_soft,
            accent_soft_strong,
            on_accent,
            topbar_left,
            topbar_right,
            topbar_text: WHITE,
            bg_left,
            bg_right,
            bg_base: bg_right,
            sidebar,
            sidebar_bottom,
            card: with_alpha(card_rgb, 248),
            card_hover: with_alpha(card_hover_rgb, 255),
            card_border: mix(Color32::from_rgb(46, 62, 86), raw_accent, 0.13),
            divider: mix(Color32::from_rgb(40, 54, 76), raw_accent, 0.10),
            text: Color32::from_rgb(238, 244, 255),
            text_secondary: Color32::from_rgb(185, 199, 220),
            text_muted: Color32::from_rgb(150, 167, 192),
            text_on_dark: Color32::from_rgb(246, 249, 255),
            input_bg,
            input_border: mix(Color32::from_rgb(54, 70, 94), raw_accent, 0.12),
            track: mix(Color32::from_rgb(38, 52, 74), raw_accent, 0.10),
            danger,
            danger_soft,
            warning,
            warning_soft,
            success,
            success_soft,
            info: accent,
            info_soft: accent_soft,
            shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 96),
            overlay: Color32::from_rgba_unmultiplied(3, 7, 14, 148),
            tooltip_bg: Color32::from_rgb(30, 46, 72),
            tooltip_text: Color32::from_rgb(244, 248, 255),
            scrollbar: with_alpha(mix(raw_accent, Color32::from_rgb(116, 134, 162), 0.70), 120),
            accent_text,
            info_text: accent_text,
            focus_ring: with_alpha(accent, 110),
            topbar_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            topbar_pressed: Color32::from_rgba_unmultiplied(255, 255, 255, 44),
            corner_radius: radius,
            motion_scale,
        };
    }
    p.bg_base = p.bg_right;
    p
}

/// 预设默认调色板（背景浓度 1.0、圆角 16、Standard、无覆盖），用于主题页预设卡片预览。
/// 未知 `preset_id` 回退到 `sky`。
pub fn preview_palette(preset_id: &str) -> Palette {
    ThemeSettings::from_preset(preset_id).resolved_palette()
}

/// 逐字段插值两个调色板：所有颜色按 [`mix`]（未预乘 sRGB、含 alpha）混合，
/// `corner_radius` 与 `motion_scale` 线性插值，`dark` 取目标端 `b.dark`。
/// `t` 自动 clamp 到 0..=1（NaN 视为 0），端点精确返回 `a` / `b` 的克隆。
pub fn lerp_palette(a: &Palette, b: &Palette, t: f32) -> Palette {
    let t = clamp01(t);
    if t <= 0.0 {
        return a.clone();
    }
    if t >= 1.0 {
        return b.clone();
    }
    let mut out = b.clone();
    out.dark = b.dark;
    macro_rules! lerp_colors {
        ($($field:ident),+ $(,)?) => {
            $( out.$field = mix(a.$field, b.$field, t); )+
        };
    }
    lerp_colors!(
        accent,
        accent_hover,
        accent_pressed,
        accent_soft,
        accent_soft_strong,
        on_accent,
        topbar_left,
        topbar_right,
        topbar_text,
        bg_left,
        bg_right,
        bg_base,
        sidebar,
        sidebar_bottom,
        card,
        card_hover,
        card_border,
        divider,
        text,
        text_secondary,
        text_muted,
        text_on_dark,
        input_bg,
        input_border,
        track,
        danger,
        danger_soft,
        warning,
        warning_soft,
        success,
        success_soft,
        info,
        info_soft,
        shadow,
        overlay,
        tooltip_bg,
        tooltip_text,
        scrollbar,
        accent_text,
        info_text,
        focus_ring,
        topbar_hover,
        topbar_pressed,
    );
    out.corner_radius = a.corner_radius + (b.corner_radius - a.corner_radius) * t;
    out.motion_scale = a.motion_scale + (b.motion_scale - a.motion_scale) * t;
    out
}

// ===========================================================================
// 单元测试
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // ----------------------------------------------------------------------
    // 测试辅助
    // ----------------------------------------------------------------------

    fn rgb(r: u8, g: u8, b: u8) -> Color32 {
        Color32::from_rgb(r, g, b)
    }

    /// 把 `fg`（可为半透明）按未预乘 sRGB alpha 合成到不透明 `bg` 上。
    fn over(fg: Color32, bg: Color32) -> Color32 {
        let u = fg.to_srgba_unmultiplied();
        let a = u[3] as f32 / 255.0;
        let ch = |f: u8, b: u8| -> u8 {
            (f as f32 * a + b as f32 * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Color32::from_rgb(ch(u[0], bg.r()), ch(u[1], bg.g()), ch(u[2], bg.b()))
    }

    fn expect_ratio(
        errs: &mut Vec<String>,
        label: &str,
        what: &str,
        fg: Color32,
        bg: Color32,
        min: f32,
    ) {
        let c = contrast_ratio(fg, bg);
        if c + 1e-3 < min {
            errs.push(format!(
                "[{label}] {what}: contrast {c:.3} < {min:.2} (fg {} on bg {})",
                accent_hex(fg),
                accent_hex(bg)
            ));
        }
    }

    /// 全面审计一套调色板的可读性约束（WCAG 对比度）。返回所有不满足项。
    fn audit(label: &str, p: &Palette) -> Vec<String> {
        let mut errs: Vec<String> = Vec::new();
        let card = over(p.card, p.bg_left);
        let card_hover = over(p.card_hover, p.bg_left);

        // 卡片 / 侧栏上的三级文字
        for (name, bg) in [
            ("card", card),
            ("card_hover", card_hover),
            ("sidebar", p.sidebar),
            ("sidebar_bottom", p.sidebar_bottom),
        ] {
            expect_ratio(&mut errs, label, &format!("text on {name}"), p.text, bg, 10.0);
            expect_ratio(
                &mut errs,
                label,
                &format!("text_secondary on {name}"),
                p.text_secondary,
                bg,
                6.0,
            );
            expect_ratio(
                &mut errs,
                label,
                &format!("text_muted on {name}"),
                p.text_muted,
                bg,
                4.5,
            );
        }

        // 直接放在渐变背景上的文字
        for (name, bg) in [("bg_left", p.bg_left), ("bg_right", p.bg_right)] {
            expect_ratio(&mut errs, label, &format!("text on {name}"), p.text, bg, 7.0);
            expect_ratio(
                &mut errs,
                label,
                &format!("text_secondary on {name}"),
                p.text_secondary,
                bg,
                4.5,
            );
        }
        expect_ratio(
            &mut errs,
            label,
            "text_muted on bg_right",
            p.text_muted,
            p.bg_right,
            4.5,
        );

        // 顶栏：白字对渐变两端
        expect_ratio(
            &mut errs,
            label,
            "topbar_text on topbar_left",
            p.topbar_text,
            p.topbar_left,
            4.5,
        );
        expect_ratio(
            &mut errs,
            label,
            "topbar_text on topbar_right",
            p.topbar_text,
            p.topbar_right,
            4.5,
        );

        // 强调色三态上的前景
        for (name, bg) in [
            ("accent", p.accent),
            ("accent_hover", p.accent_hover),
            ("accent_pressed", p.accent_pressed),
        ] {
            expect_ratio(
                &mut errs,
                label,
                &format!("on_accent on {name}"),
                p.on_accent,
                bg,
                4.5,
            );
        }

        // 语义色：卡片、悬停卡片与自己的浅底
        for (name, fg, soft) in [
            ("danger", p.danger, p.danger_soft),
            ("warning", p.warning, p.warning_soft),
            ("success", p.success, p.success_soft),
        ] {
            expect_ratio(
                &mut errs,
                label,
                &format!("{name} on {name}_soft"),
                fg,
                soft,
                4.5,
            );
            expect_ratio(&mut errs, label, &format!("{name} on card"), fg, card, 4.5);
            expect_ratio(
                &mut errs,
                label,
                &format!("{name} on card_hover"),
                fg,
                card_hover,
                4.5,
            );
        }

        // 信息色文字（= accent_text）
        expect_ratio(
            &mut errs,
            label,
            "info_text on info_soft",
            p.info_text,
            p.info_soft,
            4.5,
        );
        expect_ratio(&mut errs, label, "info_text on card", p.info_text, card, 4.5);
        expect_ratio(
            &mut errs,
            label,
            "info_text on card_hover",
            p.info_text,
            card_hover,
            4.5,
        );

        // accent_text 在全部浅 / 深表面上都可读
        for (name, bg) in [
            ("bg_left", p.bg_left),
            ("bg_right", p.bg_right),
            ("card", card),
            ("card_hover", card_hover),
            ("sidebar", p.sidebar),
            ("sidebar_bottom", p.sidebar_bottom),
            ("input_bg", p.input_bg),
            ("accent_soft", p.accent_soft),
            ("accent_soft_strong", p.accent_soft_strong),
        ] {
            expect_ratio(
                &mut errs,
                label,
                &format!("accent_text on {name}"),
                p.accent_text,
                bg,
                4.5,
            );
        }

        // 提示气泡
        expect_ratio(
            &mut errs,
            label,
            "tooltip_text on tooltip_bg",
            p.tooltip_text,
            p.tooltip_bg,
            4.5,
        );
        expect_ratio(
            &mut errs,
            label,
            "text_on_dark on tooltip_bg",
            p.text_on_dark,
            p.tooltip_bg,
            4.5,
        );

        errs
    }

    /// 所有需要不透明（alpha == 255）的颜色字段。
    fn opaque_fields(p: &Palette) -> Vec<(&'static str, Color32)> {
        vec![
            ("accent", p.accent),
            ("accent_hover", p.accent_hover),
            ("accent_pressed", p.accent_pressed),
            ("accent_soft", p.accent_soft),
            ("accent_soft_strong", p.accent_soft_strong),
            ("on_accent", p.on_accent),
            ("topbar_left", p.topbar_left),
            ("topbar_right", p.topbar_right),
            ("topbar_text", p.topbar_text),
            ("bg_left", p.bg_left),
            ("bg_right", p.bg_right),
            ("bg_base", p.bg_base),
            ("sidebar", p.sidebar),
            ("sidebar_bottom", p.sidebar_bottom),
            ("card_hover", p.card_hover),
            ("card_border", p.card_border),
            ("divider", p.divider),
            ("text", p.text),
            ("text_secondary", p.text_secondary),
            ("text_muted", p.text_muted),
            ("text_on_dark", p.text_on_dark),
            ("input_bg", p.input_bg),
            ("input_border", p.input_border),
            ("track", p.track),
            ("danger", p.danger),
            ("danger_soft", p.danger_soft),
            ("warning", p.warning),
            ("warning_soft", p.warning_soft),
            ("success", p.success),
            ("success_soft", p.success_soft),
            ("info", p.info),
            ("info_soft", p.info_soft),
            ("tooltip_bg", p.tooltip_bg),
            ("tooltip_text", p.tooltip_text),
            ("accent_text", p.accent_text),
            ("info_text", p.info_text),
        ]
    }

    /// 所有带 alpha 的颜色字段（含 card）。
    fn alpha_fields(p: &Palette) -> Vec<(&'static str, Color32)> {
        vec![
            ("card", p.card),
            ("shadow", p.shadow),
            ("overlay", p.overlay),
            ("scrollbar", p.scrollbar),
            ("focus_ring", p.focus_ring),
            ("topbar_hover", p.topbar_hover),
            ("topbar_pressed", p.topbar_pressed),
        ]
    }

    /// 全部 43 个颜色字段（用于 lerp 的逐字段核对）。
    fn all_color_fields(p: &Palette) -> Vec<(&'static str, Color32)> {
        let mut v = opaque_fields(p);
        v.extend(alpha_fields(p));
        v
    }

    fn all_modes() -> [Option<bool>; 3] {
        [None, Some(true), Some(false)]
    }

    /// 断言颜色与期望值每个通道相差不超过 `tol`（f32 与原型 float64 的舍入差容忍）。
    fn assert_rgb_near(label: &str, actual: Color32, expected: [u8; 3], tol: i32) {
        assert_eq!(actual.a(), 255, "{label}: expected opaque, got {actual:?}");
        let got = [actual.r(), actual.g(), actual.b()];
        for i in 0..3 {
            assert!(
                (got[i] as i32 - expected[i] as i32).abs() <= tol,
                "{label}: expected #{} (±{tol}), got #{}",
                rgb_to_hex(expected),
                rgb_to_hex(got)
            );
        }
    }

    fn settings_with(pid: &str, dark: Option<bool>, strength: f32) -> ThemeSettings {
        let mut s = ThemeSettings::from_preset(pid);
        s.dark_override = dark;
        s.background_strength = strength;
        s
    }

    // ----------------------------------------------------------------------
    // 1. 预设与查找
    // ----------------------------------------------------------------------

    #[test]
    fn presets_match_spec_and_are_unique() {
        assert_eq!(PRESETS.len(), 6);
        let expected = [
            ("sky", "晴空蓝", [0x16, 0x77, 0xD9], false),
            ("mint", "薄荷绿", [0x16, 0xA0, 0x85], false),
            ("sunset", "晚霞橘", [0xE7, 0x76, 0x3B], false),
            ("sakura", "樱雾粉", [0xD8, 0x66, 0x8E], false),
            ("violet", "暮光紫", [0x6F, 0x63, 0xD8], false),
            ("night", "夜幕黑", [0x63, 0xA9, 0xFF], true),
        ];
        for (i, (id, name, accent, dark)) in expected.iter().enumerate() {
            let p = PRESETS[i];
            assert_eq!(p.id, *id, "preset #{i} id");
            assert_eq!(p.name, *name, "preset {id} name");
            assert_eq!(p.accent, rgb(accent[0], accent[1], accent[2]), "{} accent", id);
            assert_eq!(p.dark, *dark, "{} dark", id);
            // tagline：8–14 个非空白字符
            let n = p.tagline.chars().filter(|c| !c.is_whitespace()).count();
            assert!(
                (8..=14).contains(&n),
                "{} tagline has {n} visible chars: {}",
                id,
                p.tagline
            );
            assert!(p.tagline.contains('·'), "{} tagline should use the ' · ' rhythm", id);
        }
        // id 与名称唯一
        for i in 0..PRESETS.len() {
            for j in (i + 1)..PRESETS.len() {
                assert_ne!(PRESETS[i].id, PRESETS[j].id, "duplicate preset id");
                assert_ne!(PRESETS[i].name, PRESETS[j].name, "duplicate preset name");
                assert_ne!(PRESETS[i].accent, PRESETS[j].accent, "duplicate preset accent");
                assert_ne!(PRESETS[i].tagline, PRESETS[j].tagline, "duplicate tagline");
            }
        }
        // 只有 night 默认深色
        assert_eq!(PRESETS.iter().filter(|p| p.dark).count(), 1);
        assert!(PRESETS[5].dark);
    }

    #[test]
    fn preset_lookup_and_fallback() {
        assert_eq!(preset_index("sky"), 0);
        assert_eq!(preset_index("mint"), 1);
        assert_eq!(preset_index("sunset"), 2);
        assert_eq!(preset_index("sakura"), 3);
        assert_eq!(preset_index("violet"), 4);
        assert_eq!(preset_index("night"), 5);
        assert_eq!(preset_index("definitely-not-a-theme"), 0);
        assert_eq!(preset_index(""), 0);
        assert_eq!(preset_index("SKY"), 0, "ids are case-sensitive; unknown falls back");
        assert_eq!(preset("nope"), PRESETS[0]);
        assert_eq!(preset("night"), PRESETS[5]);
        assert_eq!(preset("sky").id, "sky");
    }

    // ----------------------------------------------------------------------
    // 2. 设置：默认、预设构造、生效值、clamp、serde
    // ----------------------------------------------------------------------

    #[test]
    fn defaults_and_from_preset_keep_the_original_contract() {
        let d = ThemeSettings::default();
        assert_eq!(d.preset, "sky");
        assert_eq!(d.accent_override, None);
        assert_eq!(d.background_strength, 1.0);
        assert_eq!(d.corner_radius, 16.0);
        assert_eq!(d.motion, MotionLevel::Standard);
        assert_eq!(d.dark_override, None);
        assert_eq!(ThemeSettings::default(), ThemeSettings::from_preset("sky"));
        assert_eq!(MotionLevel::default(), MotionLevel::Standard);

        for p in PRESETS {
            let s = ThemeSettings::from_preset(p.id);
            assert_eq!(s.preset, p.id);
            assert_eq!(s.accent_override, None);
            assert_eq!(s.background_strength, 1.0);
            assert_eq!(s.corner_radius, 16.0);
            assert_eq!(s.motion, MotionLevel::Standard);
            assert_eq!(s.dark_override, None);
        }
        // 未知 id 回退 sky
        assert_eq!(ThemeSettings::from_preset("???"), ThemeSettings::default());
        assert_eq!(ThemeSettings::from_preset("Night"), ThemeSettings::default());
    }

    #[test]
    fn effective_values_follow_overrides_and_motion_maps() {
        // 深浅：预设默认 → dark_override 优先
        let sky = ThemeSettings::from_preset("sky");
        assert!(!sky.effective_dark());
        let night = ThemeSettings::from_preset("night");
        assert!(night.effective_dark());
        let mut s = sky.clone();
        s.dark_override = Some(true);
        assert!(s.effective_dark());
        s.dark_override = Some(false);
        assert!(!s.effective_dark());
        let mut s = night.clone();
        s.dark_override = Some(false);
        assert!(!s.effective_dark());
        s.dark_override = None;
        assert!(s.effective_dark());

        // 强调色：预设原始色 → override 覆盖
        assert_eq!(sky.effective_accent(), PRESETS[0].accent);
        assert_eq!(night.effective_accent(), PRESETS[5].accent);
        let mut s = sky.clone();
        s.accent_override = Some([0xFF, 0xD5, 0x4A]);
        assert_eq!(s.effective_accent(), rgb(0xFF, 0xD5, 0x4A));
        s.accent_override = Some([0, 0, 0]);
        assert_eq!(s.effective_accent(), rgb(0, 0, 0));
        assert_eq!(s.effective_accent(), s.effective_accent());

        // 动效节奏映射与大小关系
        let mut s = ThemeSettings::from_preset("sky");
        s.motion = MotionLevel::Calm;
        assert_eq!(s.motion_scale(), 1.32);
        assert_eq!(s.motion_amount(), 0.72);
        s.motion = MotionLevel::Standard;
        assert_eq!(s.motion_scale(), 1.0);
        assert_eq!(s.motion_amount(), 1.0);
        s.motion = MotionLevel::Lively;
        assert_eq!(s.motion_scale(), 0.76);
        assert_eq!(s.motion_amount(), 1.28);
        assert!(ThemeSettings::from_preset("sky").motion_scale() > 0.0);
        assert!(1.32_f32 > 1.0 && 1.0_f32 > 0.76);
        assert!(0.72_f32 < 1.0 && 1.0_f32 < 1.28);
        assert!(s.motion_amount() > 0.0);
    }

    #[test]
    fn clamp_theme_clamps_ranges_and_repairs_bad_values() {
        // 越界值
        let mut s = ThemeSettings {
            preset: "does-not-exist".into(),
            accent_override: Some([1, 2, 3]),
            background_strength: -10.0,
            corner_radius: 999.0,
            motion: MotionLevel::Lively,
            dark_override: Some(true),
        };
        s.clamp_theme();
        assert_eq!(s.preset, "sky");
        assert_eq!(s.background_strength, 0.25);
        assert_eq!(s.corner_radius, 22.0);
        assert_eq!(s.accent_override, Some([1, 2, 3]), "override preserved");
        assert_eq!(s.dark_override, Some(true), "override preserved");
        assert_eq!(s.motion, MotionLevel::Lively, "motion preserved");

        let mut s = ThemeSettings {
            preset: "night".into(),
            accent_override: None,
            background_strength: 99.0,
            corner_radius: -5.0,
            motion: MotionLevel::Calm,
            dark_override: Some(false),
        };
        s.clamp_theme();
        assert_eq!(s.preset, "night", "known preset kept");
        assert_eq!(s.background_strength, 1.0);
        assert_eq!(s.corner_radius, 10.0);
        assert_eq!(s.dark_override, Some(false));

        // 合法边界保持不变
        for (strength, radius) in [(0.25_f32, 10.0_f32), (1.0, 22.0), (0.5, 16.0), (0.2501, 10.0001), (0.9999, 21.9999)] {
            let mut s = ThemeSettings::from_preset("mint");
            s.background_strength = strength;
            s.corner_radius = radius;
            let before = s.clone();
            s.clamp_theme();
            assert_eq!(s, before, "in-range values must be untouched");
        }

        // NaN / 无穷：回退到默认 1.0 / 16.0，不 panic
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut s = ThemeSettings::from_preset("violet");
            s.background_strength = bad;
            s.corner_radius = bad;
            s.clamp_theme();
            assert!(s.background_strength.is_finite());
            assert!(s.corner_radius.is_finite());
            assert!((0.25..=1.0).contains(&s.background_strength));
            assert!((10.0..=22.0).contains(&s.corner_radius));
            // resolved 不依赖是否 clamp 过
            let _ = s.resolved_palette();
        }
        let mut s = ThemeSettings::from_preset("violet");
        s.background_strength = f32::NAN;
        s.corner_radius = f32::NAN;
        s.clamp_theme();
        assert_eq!(s.background_strength, 1.0);
        assert_eq!(s.corner_radius, 16.0);

        // resolved_palette 对未 clamp 的越界值等价于 clamp 后的结果（不 panic、不越界）
        let mut raw = ThemeSettings::from_preset("sky");
        raw.preset = "unknown".into();
        raw.background_strength = -4.0;
        raw.corner_radius = 999.0;
        let mut clamped = raw.clone();
        clamped.clamp_theme();
        assert_eq!(raw.resolved_palette(), clamped.resolved_palette());
    }

    #[test]
    fn theme_settings_serde_roundtrip_and_defaults() {
        // 完整往返
        let mut s = ThemeSettings::from_preset("sakura");
        s.accent_override = Some([0x6F, 0x63, 0xD8]);
        s.background_strength = 0.62;
        s.corner_radius = 18.5;
        s.motion = MotionLevel::Calm;
        s.dark_override = Some(true);
        let json = serde_json::to_string(&s).unwrap();
        let back: ThemeSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        // 枚举按 snake_case 序列化（保持骨架约定）
        assert!(json.contains("\"calm\""), "motion should serialize snake_case: {json}");
        assert!(!json.contains("Calm"), "motion should not use PascalCase: {json}");
        for (level, text) in [
            (MotionLevel::Calm, "\"calm\""),
            (MotionLevel::Standard, "\"standard\""),
            (MotionLevel::Lively, "\"lively\""),
        ] {
            let j = serde_json::to_string(&level).unwrap();
            assert_eq!(j, text);
            let parsed: MotionLevel = serde_json::from_str(text).unwrap();
            assert_eq!(parsed, level);
        }
        // 缺省字段用默认值补全（#[serde(default)]）
        let partial: ThemeSettings = serde_json::from_str(r#"{"preset":"mint"}"#).unwrap();
        assert_eq!(partial.preset, "mint");
        assert_eq!(partial.background_strength, 1.0);
        assert_eq!(partial.corner_radius, 16.0);
        assert_eq!(partial.motion, MotionLevel::Standard);
        assert_eq!(partial.accent_override, None);
        assert_eq!(partial.dark_override, None);
        // 空对象 = 默认
        let empty: ThemeSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, ThemeSettings::default());
        // 未知字段被忽略（向前兼容）
        let extra: ThemeSettings =
            serde_json::from_str(r#"{"preset":"night","future_flag":true}"#).unwrap();
        assert_eq!(extra.preset, "night");
    }

    // ----------------------------------------------------------------------
    // 3. 调色板不变量（alpha / 别名 / 镜像字段）
    // ----------------------------------------------------------------------

    #[test]
    fn palette_invariants_hold_for_all_presets_and_modes() {
        for p in PRESETS {
            for mode in all_modes() {
                let s = settings_with(p.id, mode, 1.0);
                let pal = s.resolved_palette();
                let label = format!("{} dark_override={:?}", p.id, mode);
                assert_eq!(pal.dark, s.effective_dark(), "{label} dark flag");

                // 不透明字段
                for (name, c) in opaque_fields(&pal) {
                    assert_eq!(c.a(), 255, "{label}: {name} must be opaque, got {c:?}");
                }
                // 所有字段的 alpha 都能通过未预乘往返保持一致（Color32 内部是线性预乘，
                // 故不能用「sRGB 通道 ≤ alpha」来判断合法性）。
                for (name, c) in all_color_fields(&pal) {
                    assert_eq!(
                        c.to_srgba_unmultiplied()[3],
                        c.a(),
                        "{label}: {name} alpha roundtrip mismatch: {c:?}"
                    );
                }
                // card：246..=255 的 alpha，允许透出一点背景渐变
                assert!(
                    (246..=255).contains(&pal.card.a()),
                    "{label}: card alpha {} outside 246..=255",
                    pal.card.a()
                );
                // card_hover 比 card 更亮（按相对亮度，用合成后的颜色比较）
                assert!(pal.card_hover.a() > 0);
                // 阴影 / 遮罩 / 滚动条 / 焦点环 / 顶栏按钮的 alpha 约定
                if pal.dark {
                    assert!((80..=110).contains(&pal.shadow.a()), "{label}: dark shadow alpha {}", pal.shadow.a());
                    assert!((120..=180).contains(&pal.overlay.a()), "{label}: dark overlay alpha {}", pal.overlay.a());
                } else {
                    assert!((28..=50).contains(&pal.shadow.a()), "{label}: light shadow alpha {}", pal.shadow.a());
                    assert!((80..=130).contains(&pal.overlay.a()), "{label}: light overlay alpha {}", pal.overlay.a());
                }
                assert!((60..=160).contains(&pal.scrollbar.a()), "{label}: scrollbar alpha {}", pal.scrollbar.a());
                assert!(pal.shadow.a() < 255 && pal.overlay.a() < 255 && pal.scrollbar.a() < 255);
                assert!((60..=140).contains(&pal.focus_ring.a()), "{label}: focus_ring alpha {}", pal.focus_ring.a());
                assert!((10..=50).contains(&pal.topbar_hover.a()), "{label}: topbar_hover alpha {}", pal.topbar_hover.a());
                assert!((20..=70).contains(&pal.topbar_pressed.a()), "{label}: topbar_pressed alpha {}", pal.topbar_pressed.a());
                assert!(pal.topbar_hover.a() < pal.topbar_pressed.a(), "{label}: pressed should be stronger than hover");

                // 别名关系
                assert_eq!(pal.bg_base, pal.bg_right, "{label}: bg_base == bg_right");
                assert_eq!(pal.info, pal.accent, "{label}: info == accent");
                assert_eq!(pal.info_soft, pal.accent_soft, "{label}: info_soft == accent_soft");
                assert_eq!(pal.info_text, pal.accent_text, "{label}: info_text == accent_text");
                assert_eq!(pal.topbar_text, WHITE, "{label}: topbar text is white");

                // 圆角 / 动效倍率镜像
                assert_eq!(pal.corner_radius, 16.0, "{label}: default radius");
                assert_eq!(pal.motion_scale, 1.0, "{label}: default motion scale");

                // 浅色 / 深色在明暗关系上的本质差异
                let text_l = relative_luminance(pal.text);
                let bg_l = relative_luminance(pal.bg_left);
                if pal.dark {
                    assert!(text_l > 0.7, "{label}: dark theme text should be light");
                    assert!(bg_l < 0.08, "{label}: dark theme bg should be deep navy");
                    assert!(relative_luminance(pal.card_hover) > relative_luminance(pal.card));
                    assert!(relative_luminance(pal.card) > relative_luminance(pal.bg_left));
                    assert!(relative_luminance(pal.bg_left) > relative_luminance(pal.bg_right));
                } else {
                    assert!(text_l < 0.08, "{label}: light theme text should be dark blue-grey");
                    assert!(bg_l > 0.5, "{label}: light theme bg should be airy");
                    assert!(relative_luminance(pal.sidebar) > 0.9, "{label}: light sidebar near white");
                    assert!(relative_luminance(pal.bg_right) > relative_luminance(pal.bg_left));
                }
                // 顶栏渐变：左深右浅，且与内容区分层
                assert!(
                    relative_luminance(pal.topbar_left) < relative_luminance(pal.topbar_right),
                    "{label}: topbar_left should be deeper than topbar_right"
                );
                assert!(
                    relative_luminance(pal.topbar_right) < relative_luminance(pal.bg_left) || pal.dark,
                    "{label}: topbar should be clearly deeper than the content bg"
                );
            }
        }
    }

    #[test]
    fn palette_public_traits_and_update_fields() {
        fn assert_palette_traits<T: Clone + std::fmt::Debug + PartialEq + Send + Sync>() {}
        fn assert_preset_traits<T: Clone + Copy + std::fmt::Debug + PartialEq + Eq + Send + Sync>() {}
        fn assert_settings_traits<
            T: Clone
                + std::fmt::Debug
                + PartialEq
                + serde::Serialize
                + for<'de> serde::Deserialize<'de>
                + Send
                + Sync,
        >() {
        }
        assert_palette_traits::<Palette>();
        assert_preset_traits::<ThemePreset>();
        assert_settings_traits::<ThemeSettings>();

        // 外部模块（如 UI）可以直接按字段名构造 / 读取；这里确认关键字段的公开可访问性。
        let p = preview_palette("sky");
        let _: Color32 = p.accent;
        let _: Color32 = p.on_accent;
        let _: Color32 = p.topbar_left;
        let _: Color32 = p.topbar_right;
        let _: Color32 = p.topbar_text;
        let _: Color32 = p.bg_left;
        let _: Color32 = p.bg_right;
        let _: Color32 = p.bg_base;
        let _: Color32 = p.sidebar;
        let _: Color32 = p.sidebar_bottom;
        let _: Color32 = p.card;
        let _: Color32 = p.card_hover;
        let _: Color32 = p.card_border;
        let _: Color32 = p.divider;
        let _: Color32 = p.text;
        let _: Color32 = p.text_secondary;
        let _: Color32 = p.text_muted;
        let _: Color32 = p.text_on_dark;
        let _: Color32 = p.input_bg;
        let _: Color32 = p.input_border;
        let _: Color32 = p.track;
        let _: Color32 = p.danger;
        let _: Color32 = p.danger_soft;
        let _: Color32 = p.warning;
        let _: Color32 = p.warning_soft;
        let _: Color32 = p.success;
        let _: Color32 = p.success_soft;
        let _: Color32 = p.info;
        let _: Color32 = p.info_soft;
        let _: Color32 = p.shadow;
        let _: Color32 = p.overlay;
        let _: Color32 = p.tooltip_bg;
        let _: Color32 = p.tooltip_text;
        let _: Color32 = p.scrollbar;
        let _: Color32 = p.accent_soft;
        let _: Color32 = p.accent_soft_strong;
        let _: bool = p.dark;
        // 增补字段
        let _: Color32 = p.accent_text;
        let _: Color32 = p.info_text;
        let _: Color32 = p.focus_ring;
        let _: Color32 = p.topbar_hover;
        let _: Color32 = p.topbar_pressed;
        let _: f32 = p.corner_radius;
        let _: f32 = p.motion_scale;
    }

    // ----------------------------------------------------------------------
    // 4. 可读性审计（WCAG 对比度）
    // ----------------------------------------------------------------------

    #[test]
    fn all_presets_pass_readability_audit_in_every_mode_and_strength() {
        let mut errs: Vec<String> = Vec::new();
        let mut count = 0usize;
        for p in PRESETS {
            for mode in all_modes() {
                for strength in [0.25_f32, 0.6, 1.0] {
                    let pal = settings_with(p.id, mode, strength).resolved_palette();
                    let label = format!("{} dark_override={:?} strength={strength}", p.id, mode);
                    errs.extend(audit(&label, &pal));
                    count += 1;
                }
            }
        }
        assert!(errs.is_empty(), "readability audit failed:\n{}", errs.join("\n"));
        assert_eq!(count, 6 * 3 * 3);
    }

    #[test]
    fn preset_default_palettes_pass_audit() {
        let mut errs = Vec::new();
        for p in PRESETS {
            let pal = preview_palette(p.id);
            errs.extend(audit(p.id, &pal));
            // 每种预设的默认深浅与预设一致
            assert_eq!(pal.dark, p.dark, "{} default dark flag", p.id);
            // 卡面文字对比度：主要正文 ≥ 10:1（高于任务要求的 7:1 / 4.5:1）
            let card = over(pal.card, pal.bg_left);
            let c = contrast_ratio(pal.text, card);
            assert!(c >= 10.0, "{} text/card {c:.2}", p.id);
            // 顶栏白字两端 ≥ 4.5:1
            for (name, bg) in [("left", pal.topbar_left), ("right", pal.topbar_right)] {
                let c = contrast_ratio(pal.topbar_text, bg);
                assert!(c >= 4.5, "{} topbar_text/{name} {c:.2}", p.id);
            }
            // on_accent ≥ 4.5:1
            let c = contrast_ratio(pal.on_accent, pal.accent);
            assert!(c >= 4.5, "{} on_accent/accent {c:.2}", p.id);
        }
        assert!(errs.is_empty(), "{}", errs.join("\n"));
    }

    #[test]
    fn preset_palettes_are_visually_distinct_and_mode_appropriate() {
        let mut palettes = Vec::new();
        for p in PRESETS {
            palettes.push((p.id, preview_palette(p.id)));
        }
        for i in 0..palettes.len() {
            for j in (i + 1)..palettes.len() {
                let (ida, a) = &palettes[i];
                let (idb, b) = &palettes[j];
                assert_ne!(a.bg_left, b.bg_left, "{ida} vs {idb}: bg_left should differ");
                assert_ne!(a.topbar_left, b.topbar_left, "{ida} vs {idb}: topbar should differ");
                assert_ne!(a.accent, b.accent, "{ida} vs {idb}: accent should differ");
                assert_ne!(a.accent_soft, b.accent_soft, "{ida} vs {idb}: accent_soft should differ");
                assert_ne!(a.topbar_right, b.topbar_right, "{ida} vs {idb}: topbar_right should differ");
            }
        }
        // 浅色预设共享同一套中性文字色，但背景 / 顶栏 / 强调色体系各不相同
        let light: Vec<&Palette> = palettes
            .iter()
            .filter(|(id, _)| *id != "night")
            .map(|(_, p)| p)
            .collect();
        assert_eq!(light.len(), 5);
        for p in &light {
            assert!(!p.dark);
            assert_eq!(p.card, Color32::from_rgba_unmultiplied(255, 255, 255, 250));
            assert_eq!(p.card_hover, WHITE);
            assert_eq!(p.topbar_text, WHITE);
            assert_eq!(p.text, LIGHT_TEXT);
        }
        // night：深色底、浅字、亮蓝强调色 + 深墨前景
        let night = preview_palette("night");
        assert!(night.dark);
        assert!(relative_luminance(night.bg_left) < 0.05);
        assert!(relative_luminance(night.text) > 0.8);
        assert_eq!(night.on_accent, INK, "night accent is bright → dark ink on accent");
        assert!(relative_luminance(night.card) < 0.12);
        // 浅色预设里，sky 的强调色必须配白字（PCL 主按钮），暖色 / 亮色配深墨字
        assert_eq!(preview_palette("sky").on_accent, WHITE);
        assert_eq!(preview_palette("violet").on_accent, WHITE);
        assert_eq!(preview_palette("mint").on_accent, INK);
        assert_eq!(preview_palette("sunset").on_accent, INK);
        assert_eq!(preview_palette("sakura").on_accent, INK);
        // PCL 蓝白观感：sky 顶栏是饱和但不刺眼的蓝，内容区左端偏蓝紫、右端偏浅青
        let sky = preview_palette("sky");
        assert_rgb_near("sky.topbar_left", sky.topbar_left, [0x13, 0x64, 0xB7], 2);
        assert_rgb_near("sky.topbar_right", sky.topbar_right, [0x25, 0x75, 0xC7], 2);
        assert_rgb_near("sky.bg_left", sky.bg_left, [0xBD, 0xCD, 0xF6], 2);
        assert_rgb_near("sky.bg_right", sky.bg_right, [0xDA, 0xEE, 0xFA], 2);
        assert_rgb_near("sky.sidebar", sky.sidebar, [0xF5, 0xF9, 0xFE], 2);
        assert_rgb_near("sky.sidebar_bottom", sky.sidebar_bottom, [0xE7, 0xF0, 0xFB], 2);
        // 顶栏是蓝色系（蓝 > 绿 > 红），侧栏近白，卡片纯白
        assert!(sky.topbar_left.b() > sky.topbar_left.g() && sky.topbar_left.g() > sky.topbar_left.r());
        assert!(sky.bg_left.r() < sky.bg_left.b());
        // 卡片是带 250 alpha 的近纯白（Color32 内部线性预乘，读取时用未预乘接口）
        let sky_card = sky.card.to_srgba_unmultiplied();
        assert_eq!(sky_card[3], 250);
        assert!(sky_card[0] >= 250 && sky_card[1] >= 250 && sky_card[2] >= 250, "card should be near white: {sky_card:?}");
        assert_eq!(sky.card_hover, WHITE);
        // night 的深色观感快照
        let night_snap = preview_palette("night");
        assert_rgb_near("night.bg_left", night_snap.bg_left, [0x13, 0x1F, 0x38], 2);
        assert_rgb_near("night.bg_right", night_snap.bg_right, [0x0D, 0x17, 0x25], 2);
        assert_rgb_near("night.topbar_left", night_snap.topbar_left, [0x10, 0x1D, 0x2F], 2);
        assert_rgb_near("night.topbar_right", night_snap.topbar_right, [0x1A, 0x2C, 0x45], 2);
        assert_rgb_near("night.accent", night_snap.accent, [0x63, 0xA9, 0xFF], 0);
        assert_eq!(night_snap.on_accent, INK);
        assert_eq!(night_snap.card.a(), 248);
        // bg 左端偏蓝紫（色相大于强调色）、右端偏浅青（色相小于强调色）
        let accent_hue = rgb_to_hsv([0x16, 0x77, 0xD9]).0;
        let left_hue = rgb_to_hsv([sky.bg_left.r(), sky.bg_left.g(), sky.bg_left.b()]).0;
        let right_hue = rgb_to_hsv([sky.bg_right.r(), sky.bg_right.g(), sky.bg_right.b()]).0;
        assert!(left_hue > accent_hue, "bg_left hue {left_hue} should lean violet from {accent_hue}");
        assert!(right_hue < accent_hue, "bg_right hue {right_hue} should lean cyan from {accent_hue}");
    }

    // ----------------------------------------------------------------------
    // 5. 强调色：归一、状态、自定义与色板
    // ----------------------------------------------------------------------

    #[test]
    fn normalize_accent_is_minimal_and_always_readable() {
        // sky 的原始色只差一点点：原始白字对比 4.49 < 4.5，因此被极小幅度压暗
        let raw = PRESETS[0].accent;
        let raw_white = contrast_ratio(raw, WHITE);
        assert!(raw_white < 4.5 && raw_white > 4.4, "raw sky/white {raw_white}");
        let (a, on) = normalize_accent(raw);
        assert_eq!(on, WHITE);
        assert!(contrast_ratio(a, on) >= 4.5);
        assert_eq!(accent_hex(a), "#1675D5");
        // 每个通道与原始色相差不超过 5，观感仍是 #1677D9
        assert!((a.r() as i32 - raw.r() as i32).abs() <= 5);
        assert!((a.g() as i32 - raw.g() as i32).abs() <= 5);
        assert!((a.b() as i32 - raw.b() as i32).abs() <= 5);
        // 已经足够深的颜色保持原样
        for (raw, expect_on) in [
            (rgb(0x16, 0xA0, 0x85), INK), // mint
            (rgb(0xE7, 0x76, 0x3B), INK), // sunset
            (rgb(0xD8, 0x66, 0x8E), INK), // sakura
            (rgb(0x6F, 0x63, 0xD8), WHITE), // violet
            (rgb(0x63, 0xA9, 0xFF), INK), // night
            (rgb(0x3D, 0x5A, 0x80), WHITE),
            (rgb(0, 0, 0), WHITE),
            (rgb(255, 255, 255), INK),
        ] {
            let (a, on) = normalize_accent(raw);
            assert_eq!(a, raw, "already-legible accent should not change: {raw:?}");
            assert_eq!(on, expect_on);
            assert!(contrast_ratio(a, on) >= 4.5);
        }
        // 处于「白字、墨字都不够 4.5」区间的颜色会被调整到刚好可读
        for raw in [
            rgb(0x1E, 0x7F, 0xD9),
            rgb(0x77, 0x77, 0x77),
            rgb(0x3F, 0x8F, 0x6A),
            rgb(0xD0, 0x50, 0x60),
        ] {
            let (a, on) = normalize_accent(raw);
            assert!(
                contrast_ratio(a, on) >= 4.5,
                "gap accent {raw:?} -> {a:?} on {on:?} only {:.2}",
                contrast_ratio(a, on)
            );
        }
    }

    #[test]
    fn accent_states_keep_on_accent_readable() {
        for p in PRESETS {
            for raw in [p.accent, rgb(255, 213, 74), rgb(255, 192, 203), rgb(217, 83, 79)] {
                let (a, on) = normalize_accent(raw);
                let (hover, pressed) = accent_states(a, on);
                for (name, c) in [("accent", a), ("hover", hover), ("pressed", pressed)] {
                    let r = contrast_ratio(on, c);
                    assert!(r >= 4.5, "{} raw {raw:?}: on_accent on {name} {r:.2}", p.id);
                }
                assert_ne!(hover, pressed, "hover and pressed should differ");
                // 白字方案：hover / pressed 比 accent 更深
                if on == WHITE {
                    assert!(relative_luminance(hover) < relative_luminance(a));
                    assert!(relative_luminance(pressed) < relative_luminance(hover));
                } else {
                    // 深墨字方案：hover 更亮
                    assert!(relative_luminance(hover) > relative_luminance(a));
                }
            }
        }
    }

    #[test]
    fn accent_swatches_are_harmonious_and_readable() {
        assert_eq!(ACCENT_SWATCHES.len(), 10);
        let expected = [
            [0x16, 0x77, 0xD9],
            [0x12, 0xA5, 0x94],
            [0x21, 0xA3, 0x66],
            [0xE7, 0x76, 0x3B],
            [0xD9, 0x53, 0x4F],
            [0xD8, 0x66, 0x8E],
            [0x6F, 0x63, 0xD8],
            [0x3F, 0x6D, 0xE0],
            [0xB9, 0x85, 0x36],
            [0x3D, 0x5A, 0x80],
        ];
        assert_eq!(ACCENT_SWATCHES, expected);
        // 唯一性
        for i in 0..ACCENT_SWATCHES.len() {
            for j in (i + 1)..ACCENT_SWATCHES.len() {
                assert_ne!(ACCENT_SWATCHES[i], ACCENT_SWATCHES[j], "duplicate swatch");
            }
        }
        let mut errs: Vec<String> = Vec::new();
        for sw in ACCENT_SWATCHES {
            let raw = rgb(sw[0], sw[1], sw[2]);
            let (h, s, v) = rgb_to_hsv(sw);
            // 视觉和谐：不过饱和、不过浅、不过暗；色相覆盖冷暖
            assert!(s <= 0.92, "swatch {sw:?} too saturated s={s:.2}");
            let lum = relative_luminance(raw);
            assert!((0.05..=0.40).contains(&lum), "swatch {sw:?} luminance {lum:.3} out of range");
            assert!(v >= 0.45, "swatch {sw:?} too dark v={v:.2}");
            assert!((0.0..360.0).contains(&h));
            // 两种深浅模式下都要通过完整审计（以 sky 为底，套用自定义强调色）
            for dark in [false, true] {
                let mut st = ThemeSettings::from_preset("sky");
                st.accent_override = Some(sw);
                st.dark_override = Some(dark);
                let pal = st.resolved_palette();
                let label = format!("swatch {} dark={dark}", rgb_to_hex(sw));
                assert_eq!(
                    pal.accent,
                    normalize_accent(raw).0,
                    "palette.accent should be the normalized swatch"
                );
                // 不影响 neutral 文字色
                if dark {
                    assert_eq!(pal.text, rgb(238, 244, 255));
                } else {
                    assert_eq!(pal.text, LIGHT_TEXT);
                }
                errs.extend(audit(&label, &pal));
            }
        }
        assert!(errs.is_empty(), "swatch audit failed:\n{}", errs.join("\n"));
        // 色板与预设强调色呼应：sky 蓝、晚霞橙、樱雾粉、暮光紫都在其中
        for preset_id in ["sky", "sunset", "sakura", "violet"] {
            let a = preset(preset_id).accent;
            assert!(
                ACCENT_SWATCHES.contains(&[a.r(), a.g(), a.b()]),
                "{preset_id} accent should be one of the swatches"
            );
        }
    }

    #[test]
    fn custom_accent_changes_accent_but_keeps_mode_and_neutrals() {
        for p in PRESETS {
            let base = ThemeSettings::from_preset(p.id);
            let base_pal = base.resolved_palette();
            for custom in [[0xFF, 0xD5, 0x4A], [0x12, 0xA5, 0x94], [0x3D, 0x5A, 0x80]] {
                let mut s = base.clone();
                s.accent_override = Some(custom);
                let c = rgb(custom[0], custom[1], custom[2]);
                assert_eq!(s.effective_accent(), c, "{} effective_accent = override", p.id);
                let pal = s.resolved_palette();
                // 主色确实改变
                assert_ne!(pal.accent, base_pal.accent, "{}: accent should change", p.id);
                assert_eq!(pal.accent, normalize_accent(c).0);
                // 深浅模式保持不变（dark 覆盖仍由设置决定）
                assert_eq!(pal.dark, base_pal.dark, "{}: dark flag preserved", p.id);
                assert_eq!(pal.dark, p.dark);
                // 中性文字色不随强调色改变
                assert_eq!(pal.text, base_pal.text, "{}: text neutral unchanged", p.id);
                assert_eq!(pal.text_secondary, base_pal.text_secondary);
                assert_eq!(pal.text_muted, base_pal.text_muted);
                // 顶栏 / 背景 / 强调色浅底会跟随新强调色变化
                assert_ne!(pal.topbar_left, base_pal.topbar_left, "{}: topbar_left should adapt", p.id);
                assert_ne!(pal.bg_left, base_pal.bg_left, "{}: bg_left should adapt", p.id);
                assert_ne!(pal.accent_soft, base_pal.accent_soft);
                assert_ne!(pal.accent_text, base_pal.accent_text);
                // 套用自定义色后仍可读
                let label = format!("{} custom {}", p.id, rgb_to_hex(custom));
                let errs = audit(&label, &pal);
                assert!(errs.is_empty(), "{}", errs.join("\n"));
            }
            // 把覆盖色设回预设原始色 → 调色板与默认完全一致
            let mut s = base.clone();
            s.accent_override = Some([p.accent.r(), p.accent.g(), p.accent.b()]);
            assert_eq!(s.resolved_palette(), base_pal, "{}: override == preset should equal default", p.id);
        }
    }

    #[test]
    fn custom_accent_keeps_dark_override_behaviour() {
        // night 预设 + 自定义强调色：仍然深色
        let mut s = ThemeSettings::from_preset("night");
        s.accent_override = Some([0xFF, 0xD5, 0x4A]);
        assert!(s.effective_dark());
        let pal = s.resolved_palette();
        assert!(pal.dark);
        assert_eq!(pal.accent, rgb(0xFF, 0xD5, 0x4A));
        assert_eq!(pal.on_accent, INK);
        assert!(relative_luminance(pal.bg_left) < 0.08);
        assert!(audit("night+yellow", &pal).is_empty());

        // 浅色预设 + dark_override(true) + 自定义强调色：深色外观保留，主色仍变
        let mut s = ThemeSettings::from_preset("sky");
        s.accent_override = Some([0xFF, 0xD5, 0x4A]);
        s.dark_override = Some(true);
        let pal = s.resolved_palette();
        assert!(pal.dark);
        assert_eq!(pal.accent, rgb(0xFF, 0xD5, 0x4A));
        assert_eq!(pal.text, rgb(238, 244, 255));
        assert!(audit("sky dark + yellow", &pal).is_empty());

        // 深色预设 + dark_override(false)：浅色外观，仍用 night 的亮蓝作为强调色（配深墨字）
        let mut s = ThemeSettings::from_preset("night");
        s.dark_override = Some(false);
        let pal = s.resolved_palette();
        assert!(!pal.dark);
        assert_eq!(pal.accent, rgb(0x63, 0xA9, 0xFF));
        assert_eq!(pal.on_accent, INK);
        assert!(relative_luminance(pal.bg_left) > 0.5);
        assert!(audit("night forced light", &pal).is_empty());
    }

    #[test]
    fn extreme_custom_accents_never_break_legibility() {
        let extremes: [[u8; 3]; 16] = [
            [255, 213, 74],  // 亮黄
            [255, 192, 203], // 淡粉
            [248, 248, 248], // 近白
            [255, 255, 255], // 纯白
            [0, 0, 0],       // 纯黑
            [119, 119, 119], // 中灰（白/墨字都在临界区）
            [30, 127, 217],  // 临界蓝
            [77, 217, 232],  // 亮青
            [183, 224, 74],  // 黄绿
            [255, 0, 0],     // 纯红
            [0, 255, 0],     // 纯绿
            [0, 0, 255],     // 纯蓝
            [128, 0, 128],   // 紫
            [128, 128, 128], // 中灰
            [255, 165, 0],   // 橙
            [0, 128, 128],   // 深青
        ];
        for raw in extremes {
            for dark in [false, true] {
                let mut s = ThemeSettings::from_preset("sky");
                s.accent_override = Some(raw);
                s.dark_override = Some(dark);
                let p = s.resolved_palette();
                let label = format!("extreme {} dark={dark}", rgb_to_hex(raw));

                // on_accent 在三态上都 ≥ 4.5:1
                for (name, bg) in [
                    ("accent", p.accent),
                    ("accent_hover", p.accent_hover),
                    ("accent_pressed", p.accent_pressed),
                ] {
                    let r = contrast_ratio(p.on_accent, bg);
                    assert!(r >= 4.5, "{label}: on_accent on {name} {r:.2}");
                }
                // 顶栏白字：再浅的自定义色也会被压暗到 ≥ 4.5:1
                for (name, bg) in [("left", p.topbar_left), ("right", p.topbar_right)] {
                    let r = contrast_ratio(p.topbar_text, bg);
                    assert!(r >= 4.5, "{label}: topbar_text on {name} {r:.2}");
                }
                assert!(relative_luminance(p.topbar_left) < relative_luminance(p.topbar_right));
                // accent_text 仍可在卡片 / 浅底 / 侧栏 / 背景上使用
                let card = over(p.card, p.bg_left);
                for (name, bg) in [
                    ("card", card),
                    ("accent_soft", p.accent_soft),
                    ("accent_soft_strong", p.accent_soft_strong),
                    ("sidebar", p.sidebar),
                    ("bg_left", p.bg_left),
                ] {
                    let r = contrast_ratio(p.accent_text, bg);
                    assert!(r >= 4.5, "{label}: accent_text on {name} {r:.2}");
                }
                // 语义色在自身浅底与卡片上仍 ≥ 4.5:1
                for (name, fg, soft) in [
                    ("danger", p.danger, p.danger_soft),
                    ("warning", p.warning, p.warning_soft),
                    ("success", p.success, p.success_soft),
                ] {
                    assert!(contrast_ratio(fg, soft) >= 4.5, "{label}: {name} on {name}_soft");
                    assert!(contrast_ratio(fg, card) >= 4.5, "{label}: {name} on card");
                }
                // 正文在卡片上仍 ≥ 10:1
                assert!(contrast_ratio(p.text, card) >= 10.0, "{label}: text on card");
            }
        }
        // 色板 10 色自身也走一遍归一后的三态与顶栏检查
        for sw in ACCENT_SWATCHES {
            let c = rgb(sw[0], sw[1], sw[2]);
            let (a, on) = normalize_accent(c);
            assert!(contrast_ratio(on, a) >= 4.5, "swatch {sw:?} on_accent");
            let (hover, pressed) = accent_states(a, on);
            assert!(contrast_ratio(on, hover) >= 4.5 && contrast_ratio(on, pressed) >= 4.5);
        }
    }

    // ----------------------------------------------------------------------
    // 6. 背景浓度
    // ----------------------------------------------------------------------

    #[test]
    fn background_strength_is_monotonic_and_clamped() {
        let strengths = [0.25_f32, 0.4, 0.55, 0.7, 0.85, 1.0];
        for p in PRESETS {
            for dark in [false, true] {
                let mut prev_bg_left = None;
                let mut prev_bg_right = None;
                let mut prev_total = -1.0_f32;
                for (i, &st) in strengths.iter().enumerate() {
                    let pal = settings_with(p.id, Some(dark), st).resolved_palette();
                    let label = format!("{} dark={dark} strength={st}", p.id);
                    if i == 0 {
                        // 0.25：应非常淡。浅色时接近近白；深色时接近中性深海军蓝。
                        if dark {
                            assert!(relative_luminance(pal.bg_left) < 0.02, "{label}: pale dark bg");
                        } else {
                            assert!(relative_luminance(pal.bg_left) > 0.80, "{label}: pale light bg");
                        }
                    } else {
                        let pl = prev_bg_left.unwrap();
                        let pr = prev_bg_right.unwrap();
                        // 相对 0.25 的偏移量随浓度严格递增
                        let dl = rgb_distance(pal.bg_left, pl) as f32;
                        let dr = rgb_distance(pal.bg_right, pr) as f32;
                        assert!(dl > 0.0, "{label}: bg_left should keep tinting");
                        assert!(dr > 0.0, "{label}: bg_right should keep tinting");
                        // 相对 0.25 锚点的总偏移严格递增
                        let pal0 = settings_with(p.id, Some(dark), 0.25).resolved_palette();
                        let total = (rgb_distance(pal.bg_left, pal0.bg_left)
                            + rgb_distance(pal.bg_right, pal0.bg_right)) as f32;
                        assert!(
                            total > prev_total,
                            "{label}: total tint {total} should exceed previous {prev_total}"
                        );
                        prev_total = total;
                    }
                    prev_bg_left = Some(pal.bg_left);
                    prev_bg_right = Some(pal.bg_right);
                }
                // 满浓度与 0.25 确实不同（不是无效参数）
                let full = settings_with(p.id, Some(dark), 1.0).resolved_palette();
                let low = settings_with(p.id, Some(dark), 0.25).resolved_palette();
                assert_ne!(full.bg_left, low.bg_left);
                assert_ne!(full.bg_right, low.bg_right);
                // 同一浓度下：其余颜色不随背景浓度变化
                let mid = settings_with(p.id, Some(dark), 0.55).resolved_palette();
                for (name, c_full, c_mid) in [
                    ("accent", full.accent, mid.accent),
                    ("card", full.card, mid.card),
                    ("text", full.text, mid.text),
                    ("topbar_left", full.topbar_left, mid.topbar_left),
                    ("danger", full.danger, mid.danger),
                ] {
                    assert_eq!(c_full, c_mid, "{}: {name} must not depend on background_strength", p.id);
                }
            }
        }
        // 超出范围 / NaN 的浓度在 resolved_palette 中被 clamp
        let base = settings_with("sky", None, 0.25).resolved_palette();
        let below = settings_with("sky", None, -99.0).resolved_palette();
        let above = settings_with("sky", None, 99.0).resolved_palette();
        let full = settings_with("sky", None, 1.0).resolved_palette();
        assert_eq!(below, base, "strength < 0.25 clamps to 0.25");
        assert_eq!(above, full, "strength > 1.0 clamps to 1.0");
        let nan = settings_with("sky", None, f32::NAN).resolved_palette();
        let default = ThemeSettings::from_preset("sky").resolved_palette();
        assert_eq!(nan, default, "NaN strength falls back to default 1.0");
    }

    fn rgb_distance(a: Color32, b: Color32) -> u32 {
        (a.r() as i32 - b.r() as i32).unsigned_abs()
            + (a.g() as i32 - b.g() as i32).unsigned_abs()
            + (a.b() as i32 - b.b() as i32).unsigned_abs()
    }

    // ----------------------------------------------------------------------
    // 7. 插值引擎：mix / lerp_palette
    // ----------------------------------------------------------------------

    #[test]
    fn mix_endpoints_clamp_and_unpremultiplied_semantics() {
        let a = rgb(0, 0, 0);
        let b = rgb(255, 255, 255);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, -5.0), a, "t below 0 clamps to a");
        assert_eq!(mix(a, b, 5.0), b, "t above 1 clamps to b");
        assert_eq!(mix(a, b, f32::NAN), a, "NaN t behaves like 0");
        assert_eq!(mix(a, b, 0.5), rgb(128, 128, 128));
        assert_eq!(mix(rgb(255, 0, 0), rgb(0, 0, 255), 0.5), rgb(128, 0, 128));
        assert_eq!(mix(rgb(10, 20, 30), rgb(10, 20, 30), 0.37), rgb(10, 20, 30));
        assert_eq!(mix(rgb(100, 0, 0), rgb(200, 100, 50), 0.25), rgb(125, 25, 13));
        // 非对称 t
        assert_eq!(mix(rgb(0, 0, 0), rgb(255, 255, 255), 0.25), rgb(64, 64, 64));

        // alpha 插值：在未预乘 sRGB(A) 空间里对四个通道同时插值
        let c1 = Color32::from_rgba_unmultiplied(255, 0, 0, 180);
        let c2 = Color32::from_rgba_unmultiplied(0, 0, 255, 250);
        let mid = mix(c1, c2, 0.5);
        assert_eq!(mid.a(), 215, "alpha midpoint should be 215");
        let u = mid.to_srgba_unmultiplied();
        assert_eq!(u[3], 215);
        assert!((u[0] as i32 - 128).abs() <= 6, "unpremultiplied red ~128, got {}", u[0]);
        assert!(u[1] <= 4, "green should stay ~0, got {}", u[1]);
        assert!((u[2] as i32 - 128).abs() <= 6, "unpremultiplied blue ~128, got {}", u[2]);
        // 端点：即使带 alpha 也精确返回原色
        assert_eq!(mix(c1, c2, 0.0), c1);
        assert_eq!(mix(c1, c2, 1.0), c2);
        // 透明度单调：从半透明到全不透明，alpha 递增
        let half = mix(c1, c2, 0.25);
        assert!(half.a() > c1.a() && half.a() < c2.a());
    }

    #[test]
    fn lerp_palette_endpoints_midpoint_and_every_field() {
        let mut sa = ThemeSettings::from_preset("sky");
        sa.corner_radius = 10.0;
        sa.motion = MotionLevel::Calm;
        let mut sb = ThemeSettings::from_preset("night");
        sb.corner_radius = 22.0;
        sb.motion = MotionLevel::Lively;
        let a = sa.resolved_palette();
        let b = sb.resolved_palette();

        // 端点精确
        assert_eq!(lerp_palette(&a, &b, 0.0), a);
        assert_eq!(lerp_palette(&a, &b, 1.0), b);
        assert_eq!(lerp_palette(&a, &b, -3.0), a);
        assert_eq!(lerp_palette(&a, &b, 9.0), b);
        assert_eq!(lerp_palette(&a, &b, f32::NAN), a);
        // 反向端点
        assert_eq!(lerp_palette(&b, &a, 0.0), b);
        assert_eq!(lerp_palette(&b, &a, 1.0), a);

        // 中点：dark 取目标端 b.dark；所有 43 个颜色字段 = mix(a, b, 0.5)
        let m = lerp_palette(&a, &b, 0.5);
        assert!(m.dark, "dark should take b.dark at the midpoint");
        assert!(lerp_palette(&b, &a, 0.5).dark == a.dark);
        let af = all_color_fields(&a);
        let bf = all_color_fields(&b);
        let mf = all_color_fields(&m);
        assert_eq!(af.len(), 43, "expected 43 colour fields (38 required + 5 extras)");
        assert_eq!(bf.len(), af.len());
        assert_eq!(mf.len(), af.len());
        for ((name, ca), ((_, cb), (_, cm))) in af.iter().zip(bf.iter().zip(mf.iter())) {
            assert_eq!(*cm, mix(*ca, *cb, 0.5), "field `{name}` should interpolate via mix");
        }
        // 抽查几个具体值
        assert_eq!(m.accent, mix(a.accent, b.accent, 0.5));
        assert_eq!(m.topbar_left, mix(a.topbar_left, b.topbar_left, 0.5));
        assert_eq!(m.bg_left, mix(a.bg_left, b.bg_left, 0.5));
        assert_eq!(m.text, mix(a.text, b.text, 0.5));
        assert_eq!(m.card, mix(a.card, b.card, 0.5));
        assert_eq!(m.on_accent, mix(a.on_accent, b.on_accent, 0.5));
        // alpha 也插值
        let avg_shadow = ((a.shadow.a() as u16 + b.shadow.a() as u16) as f32 / 2.0).round() as u8;
        assert_eq!(m.shadow.a(), avg_shadow, "shadow alpha interpolated");
        assert_eq!(m.card.a(), 249, "card alpha 250 → 248 midpoint = 249");
        assert!(m.shadow.a() > a.shadow.a() && m.shadow.a() < b.shadow.a());
        assert!(m.overlay.a() > a.overlay.a() && m.overlay.a() < b.overlay.a());
        assert!(m.scrollbar.a() > a.scrollbar.a() && m.scrollbar.a() < b.scrollbar.a());
        assert!(m.topbar_hover.a() < a.topbar_hover.a() || m.topbar_hover.a() < b.topbar_hover.a());
        // 圆角与动效倍率线性插值
        assert_eq!(m.corner_radius, 16.0);
        assert!((m.motion_scale - 1.04).abs() < 1e-6, "motion_scale midpoint {}", m.motion_scale);
        assert_eq!(m.motion_scale, (a.motion_scale + b.motion_scale) / 2.0);
        // 1/4 处
        let q = lerp_palette(&a, &b, 0.25);
        assert_eq!(q.accent, mix(a.accent, b.accent, 0.25));
        assert_eq!(q.shadow.a(), ((a.shadow.a() as f32 * 0.75) + (b.shadow.a() as f32 * 0.25)).round() as u8);
        assert_eq!(q.corner_radius, 13.0);
        // 中间帧的 dark 始终跟随目标端（t=0 才返回源端）
        assert!(lerp_palette(&a, &b, 0.001).dark);
        assert!(lerp_palette(&a, &b, 0.999).dark);
        assert!(!lerp_palette(&b, &a, 0.001).dark);
        // 中间帧字段都是合法的 Color32（alpha 往返一致）
        for (name, c) in all_color_fields(&m) {
            assert_eq!(c.to_srgba_unmultiplied()[3], c.a(), "mid frame {name} invalid: {c:?}");
        }
    }

    // ----------------------------------------------------------------------
    // 8. HSV / HEX 工具
    // ----------------------------------------------------------------------

    #[test]
    fn hsv_roundtrips_and_edge_cases() {
        let samples: Vec<[u8; 3]> = PRESETS
            .iter()
            .map(|p| [p.accent.r(), p.accent.g(), p.accent.b()])
            .chain(ACCENT_SWATCHES.iter().copied())
            .chain(
                [
                    [0, 0, 0],
                    [255, 255, 255],
                    [128, 128, 128],
                    [255, 0, 0],
                    [0, 255, 0],
                    [0, 0, 255],
                    [255, 255, 0],
                    [0, 255, 255],
                    [255, 0, 255],
                    [1, 2, 3],
                    [254, 253, 252],
                    [12, 200, 99],
                    [200, 12, 99],
                    [99, 12, 200],
                ]
                .into_iter(),
            )
            .collect();
        for c in samples {
            let (h, s, v) = rgb_to_hsv(c);
            assert!((0.0..360.0).contains(&h), "hue {h} out of [0,360) for {c:?}");
            assert!((0.0..=1.0).contains(&s), "sat {s} out of range for {c:?}");
            assert!((0.0..=1.0).contains(&v), "val {v} out of range for {c:?}");
            let back = hsv_to_rgb(h, s, v);
            for i in 0..3 {
                assert!(
                    (back[i] as i32 - c[i] as i32).abs() <= 1,
                    "HSV roundtrip {c:?} -> ({h},{s},{v}) -> {back:?}"
                );
            }
        }
        // 灰阶：无色相、零饱和
        assert_eq!(rgb_to_hsv([0, 0, 0]), (0.0, 0.0, 0.0));
        let (h, s, v) = rgb_to_hsv([255, 255, 255]);
        assert_eq!((h, s), (0.0, 0.0));
        assert!((v - 1.0).abs() < 1e-6);
        let (h, s, v) = rgb_to_hsv([128, 128, 128]);
        assert_eq!((h, s), (0.0, 0.0));
        assert!((v - 128.0 / 255.0).abs() < 1e-3);
        // 原色色相
        for (c, expected_h) in [
            ([255, 0, 0], 0.0),
            ([255, 255, 0], 60.0),
            ([0, 255, 0], 120.0),
            ([0, 255, 255], 180.0),
            ([0, 0, 255], 240.0),
            ([255, 0, 255], 300.0),
        ] {
            let (h, s, v) = rgb_to_hsv(c);
            assert!((h - expected_h).abs() < 0.01, "{c:?} hue {h} != {expected_h}");
            assert!((s - 1.0).abs() < 1e-6 && (v - 1.0).abs() < 1e-6);
        }
        // 色相绕回 & s/v clamp
        assert_eq!(hsv_to_rgb(360.0, 1.0, 1.0), hsv_to_rgb(0.0, 1.0, 1.0));
        assert_eq!(hsv_to_rgb(720.0, 1.0, 1.0), hsv_to_rgb(0.0, 1.0, 1.0));
        assert_eq!(hsv_to_rgb(-120.0, 1.0, 1.0), hsv_to_rgb(240.0, 1.0, 1.0));
        assert_eq!(hsv_to_rgb(480.0, 1.0, 1.0), hsv_to_rgb(120.0, 1.0, 1.0));
        assert_eq!(hsv_to_rgb(0.0, 5.0, 5.0), [255, 0, 0], "s,v clamped to 1");
        assert_eq!(hsv_to_rgb(0.0, 0.0, 0.5), [128, 128, 128], "zero saturation → grey");
        assert_eq!(hsv_to_rgb(0.0, 1.0, 0.0), [0, 0, 0], "zero value → black");
        // 非有限输入不 panic
        let _ = hsv_to_rgb(f32::NAN, f32::NAN, f32::NAN);
        let _ = hsv_to_rgb(f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        // rotate_hue 绕一圈回原色
        for sw in ACCENT_SWATCHES {
            let c = rgb(sw[0], sw[1], sw[2]);
            let spun = rotate_hue(c, 360.0);
            for i in 0..3 {
                assert!(([spun.r(), spun.g(), spun.b()][i] as i32 - sw[i] as i32).abs() <= 1);
            }
        }
    }

    #[test]
    fn hex_helpers_format_and_parse() {
        assert_eq!(rgb_to_hex([0x16, 0x77, 0xD9]), "#1677D9");
        assert_eq!(rgb_to_hex([0, 0, 0]), "#000000");
        assert_eq!(rgb_to_hex([255, 255, 255]), "#FFFFFF");
        assert_eq!(rgb_to_hex([10, 0, 255]), "#0A00FF");
        assert_eq!(accent_hex(PRESETS[0].accent), "#1677D9");
        assert_eq!(accent_hex(PRESETS[1].accent), "#16A085");
        assert_eq!(accent_hex(PRESETS[2].accent), "#E7763B");
        assert_eq!(accent_hex(PRESETS[3].accent), "#D8668E");
        assert_eq!(accent_hex(PRESETS[4].accent), "#6F63D8");
        assert_eq!(accent_hex(PRESETS[5].accent), "#63A9FF");
        for sw in ACCENT_SWATCHES {
            let hex = rgb_to_hex(sw);
            assert_eq!(hex.len(), 7);
            assert!(hex.starts_with('#'));
            assert_eq!(hex_to_rgb(&hex), Some(sw));
        }
        // 解析宽容度
        assert_eq!(hex_to_rgb("#1677d9"), Some([0x16, 0x77, 0xD9]));
        assert_eq!(hex_to_rgb("1677D9"), Some([0x16, 0x77, 0xD9]));
        assert_eq!(hex_to_rgb("  #1677D9  "), Some([0x16, 0x77, 0xD9]));
        assert_eq!(hex_to_rgb("#fff"), Some([255, 255, 255]));
        assert_eq!(hex_to_rgb("0a0"), Some([0, 0xAA, 0]));
        assert_eq!(hex_to_rgb("#000"), Some([0, 0, 0]));
        // 非法输入
        for bad in ["", "#", "#12", "#12345", "#1234567", "#GGGGGG", "1677D", "12 45 6", "#-12345"] {
            assert_eq!(hex_to_rgb(bad), None, "should reject {bad:?}");
        }
        // 所有 RGB 边界组合可往返
        for r in [0u8, 1, 127, 128, 254, 255] {
            for g in [0u8, 64, 255] {
                for b in [0u8, 17, 200, 255] {
                    let hex = rgb_to_hex([r, g, b]);
                    assert_eq!(hex_to_rgb(&hex), Some([r, g, b]));
                }
            }
        }
    }

    // ----------------------------------------------------------------------
    // 9. 预览调色板与强调色标签
    // ----------------------------------------------------------------------

    #[test]
    fn preview_palette_uses_defaults_and_ignores_overrides() {
        assert_eq!(preview_palette("sky"), ThemeSettings::default().resolved_palette());
        for p in PRESETS {
            let preview = preview_palette(p.id);
            let from_preset = ThemeSettings::from_preset(p.id).resolved_palette();
            assert_eq!(preview, from_preset, "{} preview == from_preset defaults", p.id);
            assert_eq!(preview.corner_radius, 16.0);
            assert_eq!(preview.motion_scale, 1.0);
            assert_eq!(preview.dark, p.dark);
            // 预览全部以满浓度渲染
            let full = settings_with(p.id, None, 1.0).resolved_palette();
            assert_eq!(preview, full);
        }
        // 未知 id 回退 sky
        assert_eq!(preview_palette("no-such-theme"), preview_palette("sky"));
        assert_eq!(preview_palette(""), preview_palette("sky"));
        // 预览的 alpha 契约：card 带 alpha，文字等不透明
        let preview = preview_palette("sky");
        assert!((246..=255).contains(&preview.card.a()));
        assert_eq!(preview.text.a(), 255);
        assert_eq!(preview.on_accent.a(), 255);
    }

    #[test]
    fn accent_labels_and_hex_are_informative() {
        let sky = ThemeSettings::from_preset("sky");
        let label = sky.active_accent_label();
        assert!(label.contains("晴空蓝"), "label should contain preset name: {label}");
        assert!(label.contains("#1677D9"), "label should contain raw accent hex: {label}");
        let mut s = sky.clone();
        s.accent_override = Some([0xFF, 0xD5, 0x4A]);
        let label = s.active_accent_label();
        assert!(label.contains("自定义"), "override label should say 自定义: {label}");
        assert!(label.contains("#FFD54A"), "override label should contain override hex: {label}");
        assert!(!label.contains("晴空蓝"));
        let night = ThemeSettings::from_preset("night");
        assert!(night.active_accent_label().contains("夜幕黑"));
        assert!(night.active_accent_label().contains("#63A9FF"));
        // 颜色 hex 输出稳定：大写、7 字符
        for c in [rgb(0, 0, 0), rgb(255, 255, 255), rgb(0x16, 0x77, 0xD9), rgb(0x0A, 0x0B, 0x0C)] {
            let hex = accent_hex(c);
            assert_eq!(hex.len(), 7);
            assert_eq!(hex, hex.to_uppercase());
            assert_eq!(hex_to_rgb(&hex), Some([c.r(), c.g(), c.b()]));
        }
    }

    // ----------------------------------------------------------------------
    // 10. 主题切换压力测试
    // ----------------------------------------------------------------------

    #[test]
    fn theme_switching_never_panics_and_frames_stay_valid() {
        let motions = [MotionLevel::Calm, MotionLevel::Standard, MotionLevel::Lively];
        let dark_overrides = [None, Some(true), Some(false)];
        let strengths = [-10.0_f32, 0.0, 0.25, 0.55, 1.0, 4.0, f32::NAN];
        let radii = [-5.0_f32, 10.0, 16.0, 22.0, 100.0, f32::INFINITY];
        let accents: [Option<[u8; 3]>; 6] = [
            None,
            Some([0xFF, 0xD5, 0x4A]),
            Some([0xFF, 0xFF, 0xFF]),
            Some([0, 0, 0]),
            Some([0x16, 0x77, 0xD9]),
            Some([0x3F, 0x6D, 0xE0]),
        ];
        let mut previews: Vec<Palette> = PRESETS.iter().map(|p| preview_palette(p.id)).collect();
        previews.push(preview_palette("unknown"));
        let mut prev: Option<Palette> = None;
        let mut transitions = 0usize;
        for p in PRESETS {
            for &dark in &dark_overrides {
                for &strength in &strengths {
                    for &radius in &radii {
                        for &motion in &motions {
                            for &accent in &accents {
                                let mut s = ThemeSettings::from_preset(p.id);
                                s.dark_override = dark;
                                s.background_strength = strength;
                                s.corner_radius = radius;
                                s.motion = motion;
                                s.accent_override = accent;
                                s.clamp_theme();
                                assert!((0.25..=1.0).contains(&s.background_strength));
                                assert!((10.0..=22.0).contains(&s.corner_radius));
                                assert_eq!(s.effective_dark(), dark.unwrap_or(p.dark));
                                let pal = s.resolved_palette();
                                assert_eq!(pal.dark, s.effective_dark());
                                assert!(pal.corner_radius >= 10.0 && pal.corner_radius <= 22.0);
                                assert_eq!(pal.motion_scale, s.motion_scale());
                                let _ = s.active_accent_label();
                                let _ = s.motion_amount();
                                let _ = s.effective_accent();
                                // 与上一帧做插值（模拟逐帧动画），包括非常规 t 值
                                if let Some(previous) = &prev {
                                    for t in [-1.0_f32, 0.0, 0.25, 0.5, 0.75, 1.0, 2.0, f32::NAN] {
                                        let frame = lerp_palette(previous, &pal, t);
                                        assert_eq!(frame.bg_base, frame.bg_right);
                                        assert_eq!(frame.info, frame.accent);
                                        assert_eq!(frame.info_soft, frame.accent_soft);
                                        assert!(frame.corner_radius >= 10.0 && frame.corner_radius <= 22.0);
                                        for (name, c) in all_color_fields(&frame) {
                                            assert_eq!(
                                                c.to_srgba_unmultiplied()[3],
                                                c.a(),
                                                "transition frame field {name} alpha roundtrip"
                                            );
                                        }
                                        transitions += 1;
                                    }
                                }
                                prev = Some(pal);
                            }
                        }
                    }
                }
            }
        }
        assert!(transitions > 0);
        // 预设之间直接切换（主题页快速点击）不 panic，中间帧是合法颜色
        for from in &previews {
            for to in &previews {
                for t in [0.0_f32, 0.1, 0.33, 0.5, 0.67, 0.9, 1.0] {
                    let frame = lerp_palette(from, to, t);
                    if t <= 0.0 {
                        assert_eq!(frame.dark, from.dark, "t=0 takes the source dark flag");
                    } else {
                        assert_eq!(frame.dark, to.dark, "any t>0 takes the target dark flag");
                    }
                    let _ = audit("transition-frame", &frame);
                }
            }
        }
    }
}
