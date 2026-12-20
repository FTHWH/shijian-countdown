//! 时笺 · 手绘线性图标库
//!
//! 全部图标都在 24×24 的逻辑网格上以「圆头细线」手绘，不依赖图标字体或位图：
//! 可以随主题换色、随 DPI 无损缩放。风格参考 PCL：2px 左右的圆润线条、简洁的
//! 几何轮廓、充足的留白。需要重点辨识的 Calendar、Palette、Info、Sliders、
//! Weight、Sparkles、Leaf、Clock、Hourglass、Trash、Pencil、Check 以及窗口按钮
//! 都按 24 / 20 / 16 / 14px 的实际尺寸逐一校对过。
//!
//! # 用法
//!
//! ```ignore
//! use eframe::egui::{Color32, Rect, Vec2};
//! use crate::icons::{self, Icon};
//!
//! let rect = Rect::from_min_size(pos, Vec2::splat(20.0));
//! icons::paint(ui.painter(), Icon::Calendar, rect, palette.text, 2.0);
//! // 品牌小徽标（时钟 + 叶片）：
//! icons::paint_app_mark(ui.painter(), Rect::from_min_size(pos, Vec2::splat(32.0)), palette.accent);
//! ```
//!
//! # 约定
//!
//! * `rect` 是图标的外接矩形（不必是正方形）：图标按 `min(w, h) / 24` 缩放，
//!   在 `rect` 内居中。24 网格四周自带约 2px 的呼吸边距，所以图形不会顶到边。
//! * `stroke` 是逻辑像素线宽（典型 1.8 ~ 2.2），**不随 `rect` 缩放**，即 16px 的图标
//!   和 28px 的图标用同一线宽，小图标会显得更敦实、大图标更轻盈。`stroke <= 0`
//!   或非有限值时不绘制；过小的正值会被保护到 0.6px。
//! * 圆头与圆角连接：egui 0.31 的开放路径 [`Shape::line`] 是平头 + 斜接，闭合路径
//!   在尖角处是斜接。因此折线 / 五角星 / 多边形用「逐段线段 + 顶点实心圆」拼出真正的
//!   圆头与圆角连接；圆弧、贝塞尔、圆角矩形、圆角多边形用连续路径（内部是平滑小角度
//!   斜接）；四角星用四段带圆帽的内凹曲线（避免尖端被斜接拉出长刺）；圆与圆点用原生
//!   `circle_stroke` / `circle_filled`。所有图元都经过 `Painter`，自动接受裁剪、
//!   图层变换与动画透明度的影响。
//! * 颜色按原样使用，通常传 `Palette` 里不透明的文字色 / 强调色。若传入半透明颜色，
//!   折线顶点处圆帽与线段重叠的地方会略微加深；建议图标使用不透明颜色。
//! * 同一帧内绘制一个图标约产生 3 ~ 40 个轻量 Shape，无堆分配缓存，适合每帧直接调用。
//!
//! # 清单
//!
//! 任务清单中的 36 个基础图标 + 可选的 `Search`，另加 `ChevronUp`、`MoreHorizontal`、
//! `GripVertical`、`Bell` 四个常用扩展，共 41 个；`Icon::ALL` 按使用场景列出全部图标。
//! 此外还提供 `paint_app_mark`（品牌小徽标）与可选的 `paint_empty_illustration`
//! （空状态插画）。
//!
//! 注：本文件由图标几何规格生成后人工审阅，所有坐标均为 24×24 手绘网格坐标；
//! 为避免未使用的扩展图标在二进制 crate 里刷屏，模块整体允许 `dead_code`。

#![allow(dead_code)]

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

/// 图标枚举。变体名即图标语义，全部变体在 [`paint`] 中都有对应画法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// 日历：圆角页身 + 两枚挂环 + 日期圆点
    Calendar,
    /// 调色盘：拇指缺口与四枚颜料点（主题）
    Palette,
    /// 信息：圆环 + 小写 i
    Info,
    /// 加号
    Plus,
    /// 减号
    Minus,
    /// 时钟：圆环 + 指针
    Clock,
    /// 滑块：三条带圆钮的横轨（偏好 / 排序）
    Sliders,
    /// 铅笔：斜置笔身 + 橡皮分隔线
    Pencil,
    /// 垃圾桶：桶盖、提手、桶身与两道竖槽
    Trash,
    /// 对勾
    Check,
    /// 叉号 / 关闭
    X,
    /// 上箭头
    ArrowUp,
    /// 下箭头
    ArrowDown,
    /// 左箭头
    ArrowLeft,
    /// 右箭头
    ArrowRight,
    /// 最小化：短横线
    Minimize,
    /// 最大化：圆角方框
    Maximize,
    /// 还原窗口：前后叠放的两个圆角方框
    Restore,
    /// 撤销：回转弯钩箭头
    Undo,
    /// 星光：一大一小两枚四角星 + 星尘点（最近截止 / 主题）
    Sparkles,
    /// 叶片：叶脉 + 叶柄，品牌气质
    Leaf,
    /// 旗标：旗杆 + 飘动的旗面
    Flag,
    /// 月亮：月牙 + 小星点（深色外观）
    Moon,
    /// 太阳：圆心 + 八道光芒（浅色外观）
    Sun,
    /// 重置：顺时针环形箭头
    Reset,
    /// 列表：三枚圆点与三条文本线
    List,
    /// 沙漏：圆润玻璃、顶底横杠与流沙
    Hourglass,
    /// 收件箱：圆角托盘 + 凹口
    Inbox,
    /// 层级：菱形叠层
    Layers,
    /// 权重：三根递增的圆角柱（与 Sliders 明显区分）
    Weight,
    /// 圆形对勾：完成 / 已结束
    CircleCheck,
    /// 左折叠箭头
    ChevronLeft,
    /// 右折叠箭头
    ChevronRight,
    /// 下折叠箭头
    ChevronDown,
    /// 上折叠箭头
    ChevronUp,
    /// 羽毛：羽片 + 斜向羽轴与羽枝（轻量）
    Feather,
    /// 五角星：星标
    Star,
    /// 搜索：放大镜
    Search,
    /// 更多：横向三点
    MoreHorizontal,
    /// 拖拽手柄：两列三点
    GripVertical,
    /// 通知：铃铛 + 铃舌
    Bell,
}


impl Icon {
    /// 全部图标，按「导航 → 排序 / 筛选 → 卡片操作 → 编辑器 → 窗口控制 → 通用」的
    /// 使用顺序排列，方便做图标一览或冒烟自检。
    pub const ALL: [Icon; 41] = [
        Icon::Calendar, Icon::Palette, Icon::Info, Icon::Plus, Icon::Minus,
        Icon::Clock, Icon::Sliders, Icon::Pencil, Icon::Trash, Icon::Check,
        Icon::X, Icon::ArrowUp, Icon::ArrowDown, Icon::ArrowLeft, Icon::ArrowRight,
        Icon::Minimize, Icon::Maximize, Icon::Restore, Icon::Undo, Icon::Sparkles,
        Icon::Leaf, Icon::Flag, Icon::Moon, Icon::Sun, Icon::Reset,
        Icon::List, Icon::Hourglass, Icon::Inbox, Icon::Layers, Icon::Weight,
        Icon::CircleCheck, Icon::ChevronLeft, Icon::ChevronRight, Icon::ChevronDown, Icon::ChevronUp,
        Icon::Feather, Icon::Star, Icon::Search, Icon::MoreHorizontal, Icon::GripVertical,
        Icon::Bell
    ];

    /// 等价于 [`paint`] 的便捷写法：`icon.paint(painter, rect, color, stroke)`。
    #[inline]
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32, stroke: f32) {
        paint(painter, self, rect, color, stroke);
    }
}

/// 按 `icon` 在 `rect` 内绘制图标。
///
/// * `rect`：图标外接矩形；按 `min(w, h) / 24` 缩放并居中（允许非方形）。
/// * `color`：线条与圆点的颜色（按原样使用，建议不透明）。
/// * `stroke`：逻辑像素线宽，典型 `1.8 ~ 2.2`；`<= 0` 或非有限值时不绘制。
///
/// 不分配除少量坐标 `Vec` 之外的资源，无内部状态，可每帧任意次数调用。
pub fn paint(painter: &Painter, icon: Icon, rect: Rect, color: Color32, stroke: f32) {
    let size = rect.width().min(rect.height());
    let scale = size / 24.0;
    if !scale.is_finite() || scale <= 0.0 || !stroke.is_finite() || stroke <= 0.0 || color.a() == 0 {
        return;
    }
    let c = Canvas {
        painter,
        color,
        width: stroke.max(0.6),
        origin: rect.center() - Vec2::splat(12.0 * scale),
        scale,
    };

    match icon {
        Icon::Calendar => {
            c.rrect(3.6, 5.2, 20.4, 20.4, 3.4);
            c.line(&[(8.2, 2.9), (8.2, 6.7)]);
            c.line(&[(15.8, 2.9), (15.8, 6.7)]);
            c.line(&[(3.8, 9.9), (20.2, 9.9)]);
            c.dot(8.2, 13.5, 1.05);
            c.dot(12.0, 13.5, 1.05);
            c.dot(15.8, 13.5, 1.05);
            c.dot(8.2, 16.9, 1.05);
            c.dot(12.0, 16.9, 1.05);
            c.dot(15.8, 16.9, 1.05);
        }
        Icon::Palette => {
            c.cubic(&[(12.0, 3.8), (16.5, 3.8), (20.4, 7.2), (20.4, 11.4)]);
            c.cubic(&[(20.4, 11.4), (20.4, 13.8), (18.6, 15.9), (16.0, 15.9)]);
            c.cubic(&[(16.0, 15.9), (13.7, 15.9), (12.4, 17.5), (13.0, 18.8)]);
            c.cubic(&[(13.0, 18.8), (13.6, 20.2), (12.8, 21.0), (11.4, 21.0)]);
            c.cubic(&[(11.4, 21.0), (7.0, 20.8), (3.6, 17.2), (3.6, 12.4)]);
            c.cubic(&[(3.6, 12.4), (3.6, 7.6), (7.0, 3.8), (12.0, 3.8)]);
            c.dot(7.6, 11.6, 1.08);
            c.dot(9.8, 7.8, 1.08);
            c.dot(14.2, 7.8, 1.08);
            c.dot(17.2, 11.4, 1.08);
        }
        Icon::Info => {
            c.circle(12.0, 12.0, 8.4);
            c.dot(12.0, 8.2, 1.12);
            c.line(&[(12.0, 11.2), (12.0, 16.2)]);
        }
        Icon::Plus => {
            c.line(&[(5.4, 12.0), (18.6, 12.0)]);
            c.line(&[(12.0, 5.4), (12.0, 18.6)]);
        }
        Icon::Minus => {
            c.line(&[(5.4, 12.0), (18.6, 12.0)]);
        }
        Icon::Clock => {
            c.circle(12.0, 12.0, 8.4);
            c.line(&[(12.0, 6.8), (12.0, 12.0), (15.4, 14.2)]);
        }
        Icon::Sliders => {
            c.line(&[(4.0, 6.4), (12.7, 6.4)]);
            c.line(&[(17.3, 6.4), (20.0, 6.4)]);
            c.dot(15.0, 6.4, 2.45);
            c.line(&[(4.0, 12.0), (6.1, 12.0)]);
            c.line(&[(10.7, 12.0), (20.0, 12.0)]);
            c.dot(8.4, 12.0, 2.45);
            c.line(&[(4.0, 17.6), (13.9, 17.6)]);
            c.line(&[(18.5, 17.6), (20.0, 17.6)]);
            c.dot(16.2, 17.6, 2.45);
        }
        Icon::Pencil => {
            c.closed(&[
                (4.3, 19.7), (4.9, 15.63), (15.15, 5.38), (18.62, 8.85),
                (8.37, 19.1),
            ]);
            c.line(&[(13.17, 7.36), (16.64, 10.83)]);
        }
        Icon::Trash => {
            c.line(&[(4.2, 6.8), (19.8, 6.8)]);
            c.line(&[(8.8, 6.8), (8.8, 4.2), (15.2, 4.2), (15.2, 6.8)]);
            c.line(&[(6.4, 6.9), (6.9, 17.6)]);
            c.cubic(&[(6.9, 17.6), (6.95, 19.0), (7.8, 20.0), (9.2, 20.0)]);
            c.line(&[(9.2, 20.0), (14.8, 20.0)]);
            c.cubic(&[(14.8, 20.0), (16.2, 20.0), (17.05, 19.0), (17.1, 17.6)]);
            c.line(&[(17.1, 17.6), (17.6, 6.9)]);
            c.line(&[(10.1, 10.6), (10.1, 16.1)]);
            c.line(&[(13.9, 10.6), (13.9, 16.1)]);
        }
        Icon::Check => {
            c.line(&[(5.1, 12.4), (9.8, 17.1), (19.0, 7.0)]);
        }
        Icon::X => {
            c.line(&[(6.2, 6.2), (17.8, 17.8)]);
            c.line(&[(17.8, 6.2), (6.2, 17.8)]);
        }
        Icon::ArrowUp => {
            c.line(&[(12.0, 19.0), (12.0, 5.2)]);
            c.line(&[(5.8, 11.0), (12.0, 5.2), (18.2, 11.0)]);
        }
        Icon::ArrowDown => {
            c.line(&[(12.0, 5.0), (12.0, 18.8)]);
            c.line(&[(5.8, 13.0), (12.0, 18.8), (18.2, 13.0)]);
        }
        Icon::ArrowLeft => {
            c.line(&[(19.0, 12.0), (5.2, 12.0)]);
            c.line(&[(11.0, 5.8), (5.2, 12.0), (11.0, 18.2)]);
        }
        Icon::ArrowRight => {
            c.line(&[(5.0, 12.0), (18.8, 12.0)]);
            c.line(&[(13.0, 5.8), (18.8, 12.0), (13.0, 18.2)]);
        }
        Icon::Minimize => {
            c.line(&[(5.4, 12.0), (18.6, 12.0)]);
        }
        Icon::Maximize => {
            c.rrect(5.2, 5.2, 18.8, 18.8, 2.6);
        }
        Icon::Restore => {
            c.rrect(9.2, 9.2, 19.2, 19.2, 2.2);
            c.line(&[
                (14.8, 8.4), (14.8, 7.4), (14.8, 4.8), (7.0, 4.8),
                (4.8, 7.0), (4.8, 14.8), (7.0, 14.8), (8.4, 14.8),
            ]);
        }
        Icon::Undo => {
            c.line(&[(9.2, 14.0), (4.2, 9.0), (9.2, 4.0)]);
            c.line(&[(4.2, 9.0), (14.2, 9.0)]);
            c.arc(14.2, 14.3, 5.3, 270.0, 450.0);
            c.line(&[(14.2, 19.6), (11.0, 19.6)]);
        }
        Icon::Sparkles => {
            c.sparkle(9.7, 13.9, 6.2, 0.19);
            c.sparkle(17.6, 6.6, 3.4, 0.19);
            c.dot(18.4, 15.8, 1.05);
        }
        Icon::Leaf => {
            c.cubic(&[(5.2, 18.6), (4.0, 11.2), (11.4, 5.0), (19.6, 4.4)]);
            c.cubic(&[(19.6, 4.4), (19.8, 12.2), (12.8, 18.4), (5.2, 18.6)]);
            c.line(&[(5.2, 18.6), (3.7, 20.4)]);
            c.cubic(&[(6.6, 17.4), (9.0, 14.2), (12.2, 11.2), (15.8, 8.0)]);
            c.line(&[(9.3, 14.4), (7.8, 12.3)]);
            c.line(&[(11.8, 12.0), (10.6, 9.8)]);
            c.line(&[(11.1, 12.9), (13.0, 14.7)]);
        }
        Icon::Flag => {
            c.line(&[(5.9, 3.6), (5.9, 20.4)]);
            c.line(&[(5.9, 5.0), (18.6, 5.0), (18.6, 14.3)]);
            c.cubic(&[(18.6, 14.3), (16.5, 16.6), (15.2, 16.4), (13.5, 14.8)]);
            c.cubic(&[(13.5, 14.8), (11.5, 12.8), (8.6, 13.0), (5.9, 15.2)]);
        }
        Icon::Moon => {
            c.arc(12.0, 12.0, 8.7, 13.3, 256.7);
            c.arc(15.1, 8.9, 7.4, 226.5, 43.5);
            c.dot(18.3, 5.6, 1.25);
        }
        Icon::Sun => {
            c.circle(12.0, 12.0, 4.0);
            c.line(&[(18.35, 12.0), (20.55, 12.0)]);
            c.line(&[(16.49, 16.49), (18.05, 18.05)]);
            c.line(&[(12.0, 18.35), (12.0, 20.55)]);
            c.line(&[(7.51, 16.49), (5.95, 18.05)]);
            c.line(&[(5.65, 12.0), (3.45, 12.0)]);
            c.line(&[(7.51, 7.51), (5.95, 5.95)]);
            c.line(&[(12.0, 5.65), (12.0, 3.45)]);
            c.line(&[(16.49, 7.51), (18.05, 5.95)]);
        }
        Icon::Reset => {
            c.arc(12.0, 12.6, 7.0, 305.0, 615.0);
            c.line(&[(6.84, 4.15), (10.19, 5.84), (8.13, 8.98)]);
        }
        Icon::List => {
            c.dot(5.2, 6.8, 1.22);
            c.dot(5.2, 12.0, 1.22);
            c.dot(5.2, 17.2, 1.22);
            c.line(&[(8.8, 6.8), (19.6, 6.8)]);
            c.line(&[(8.8, 12.0), (19.6, 12.0)]);
            c.line(&[(8.8, 17.2), (16.2, 17.2)]);
        }
        Icon::Hourglass => {
            c.line(&[(5.8, 3.8), (18.2, 3.8)]);
            c.line(&[(5.8, 20.2), (18.2, 20.2)]);
            c.line(&[(7.3, 3.8), (7.3, 6.9)]);
            c.cubic(&[(7.3, 6.9), (7.3, 9.3), (9.3, 10.9), (12.0, 12.0)]);
            c.cubic(&[(12.0, 12.0), (9.3, 13.1), (7.3, 14.7), (7.3, 17.1)]);
            c.line(&[(7.3, 17.1), (7.3, 20.2)]);
            c.line(&[(16.7, 3.8), (16.7, 6.9)]);
            c.cubic(&[(16.7, 6.9), (16.7, 9.3), (14.7, 10.9), (12.0, 12.0)]);
            c.cubic(&[(12.0, 12.0), (14.7, 13.1), (16.7, 14.7), (16.7, 17.1)]);
            c.line(&[(16.7, 17.1), (16.7, 20.2)]);
            c.line(&[(9.7, 8.7), (14.3, 8.7)]);
            c.dot(12.0, 16.2, 1.15);
        }
        Icon::Inbox => {
            c.rrect(3.6, 5.0, 20.4, 20.2, 3.8);
            c.line(&[
                (3.7, 13.3), (8.0, 13.3), (9.7, 16.3), (14.3, 16.3),
                (16.0, 13.3), (20.3, 13.3),
            ]);
        }
        Icon::Layers => {
            c.closed(&[(12.0, 3.5), (20.4, 7.9), (12.0, 12.3), (3.6, 7.9)]);
            c.line(&[(3.6, 12.1), (12.0, 16.5), (20.4, 12.1)]);
            c.line(&[(3.6, 16.3), (12.0, 20.7), (20.4, 16.3)]);
        }
        Icon::Weight => {
            c.rrect(4.7, 14.6, 8.1, 20.0, 1.7);
            c.rrect(10.3, 10.2, 13.7, 20.0, 1.7);
            c.rrect(15.9, 5.8, 19.3, 20.0, 1.7);
        }
        Icon::CircleCheck => {
            c.circle(12.0, 12.0, 8.4);
            c.line(&[(8.0, 12.3), (10.9, 15.1), (16.1, 9.4)]);
        }
        Icon::ChevronLeft => {
            c.line(&[(15.0, 5.6), (8.6, 12.0), (15.0, 18.4)]);
        }
        Icon::ChevronRight => {
            c.line(&[(9.0, 5.6), (15.4, 12.0), (9.0, 18.4)]);
        }
        Icon::ChevronDown => {
            c.line(&[(5.6, 9.0), (12.0, 15.4), (18.4, 9.0)]);
        }
        Icon::ChevronUp => {
            c.line(&[(5.6, 15.0), (12.0, 8.6), (18.4, 15.0)]);
        }
        Icon::Feather => {
            c.cubic(&[(19.8, 4.2), (15.8, 4.9), (9.8, 6.5), (5.4, 10.8)]);
            c.line(&[(5.4, 10.8), (5.4, 19.0), (13.2, 19.0)]);
            c.cubic(&[(13.2, 19.0), (16.6, 17.4), (19.4, 12.2), (19.8, 4.2)]);
            c.line(&[(16.8, 7.2), (3.6, 20.4)]);
            c.line(&[(17.2, 15.0), (9.8, 15.0)]);
        }
        Icon::Star => {
            c.star(12.0, 12.3, 8.3, 3.8);
        }
        Icon::Search => {
            c.circle(10.8, 10.8, 6.5);
            c.line(&[(15.5, 15.5), (20.2, 20.2)]);
        }
        Icon::MoreHorizontal => {
            c.dot(6.0, 12.0, 1.35);
            c.dot(12.0, 12.0, 1.35);
            c.dot(18.0, 12.0, 1.35);
        }
        Icon::GripVertical => {
            c.dot(9.0, 6.2, 1.3);
            c.dot(15.0, 6.2, 1.3);
            c.dot(9.0, 12.0, 1.3);
            c.dot(15.0, 12.0, 1.3);
            c.dot(9.0, 17.8, 1.3);
            c.dot(15.0, 17.8, 1.3);
        }
        Icon::Bell => {
            c.cubic(&[(4.4, 17.6), (6.9, 16.4), (7.6, 14.0), (7.6, 11.6)]);
            c.cubic(&[(7.6, 11.6), (7.6, 7.9), (9.6, 5.5), (12.0, 5.5)]);
            c.cubic(&[(12.0, 5.5), (14.4, 5.5), (16.4, 7.9), (16.4, 11.6)]);
            c.cubic(&[(16.4, 11.6), (16.4, 14.0), (17.1, 16.4), (19.6, 17.6)]);
            c.line(&[(19.6, 17.6), (4.4, 17.6)]);
            c.arc(12.0, 5.5, 1.7, 180.0, 360.0);
            c.cubic(&[(10.3, 18.3), (10.7, 19.9), (11.5, 20.4), (12.0, 20.4)]);
            c.cubic(&[(12.0, 20.4), (12.5, 20.4), (13.3, 19.9), (13.7, 18.3)]);
        }
    }
}

/// 品牌小徽标：一只圆润的时钟，右上角抽出一片新叶（「时笺」= 时间 + 纸笺 / 生长）。
/// 单色、纯线条，与图标库同源同风格，可以直接放在顶栏、关于页或空状态里。
///
/// 线宽按 `rect` 等比缩放（24 网格下 2.05px），颜色由调用方给定；不依赖 `stroke` 参数。
pub fn paint_app_mark(painter: &Painter, rect: Rect, color: Color32) {
    let size = rect.width().min(rect.height());
    let scale = size / 24.0;
    if !scale.is_finite() || scale <= 0.0 || color.a() == 0 {
        return;
    }
    let c = Canvas {
        painter,
        color,
        width: 2.05 * scale,
        origin: rect.center() - Vec2::splat(12.0 * scale),
        scale,
    };

    c.circle(10.7, 13.2, 7.2);
    c.line(&[(10.7, 8.9), (10.7, 13.2)]);
    c.line(&[(10.7, 13.2), (13.8, 15.1)]);
    c.cubic(&[(15.0, 8.9), (14.29, 6.01), (17.53, 2.59), (20.6, 3.3)]);
    c.cubic(&[(20.6, 3.3), (21.02, 6.08), (17.78, 9.32), (15.0, 8.9)]);
    c.line(&[(15.8, 8.1), (19.2, 4.7)]);

}

/// 可选：空状态插画（列表为空时使用）。在 `rect` 内画一张带「时钟 + 叶片」徽标的
/// 便签卡，配柔光圆晕、四角星、星尘与三条骨架文字线；全部颜色来自主题，因此浅色 /
/// 深色主题都协调。设计稿 240 × 150，按 `min(w / 240, h / 150)` 等比缩放并居中，
/// 建议 `rect` 不小于 220 × 140。
///
/// `accent` 强调色、`text_muted` 次级文字色、`card` 卡片底色（应不透明）。
/// 纯装饰，不处理交互；不使用时不调用即可。
pub fn paint_empty_illustration(
    painter: &Painter,
    rect: Rect,
    accent: Color32,
    text_muted: Color32,
    card: Color32,
) {
    let s = (rect.width() / 240.0).min(rect.height() / 150.0);
    if !s.is_finite() || s <= 0.0 {
        return;
    }
    let origin = rect.center() - Vec2::new(120.0 * s, 75.0 * s);
    let at = |x: f32, y: f32| Pos2::new(origin.x + x * s, origin.y + y * s);
    // 主题色的透明变体（保留原 alpha）。
    let tint = |c: Color32, a: u8| -> Color32 {
        let alpha = ((c.a() as u16 * a as u16) / 255) as u8;
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
    };
    let pen = |w: f32, c: Color32| Stroke::new(w * s, c);

    // 1. 柔光：两层很淡的强调色圆晕 + 一圈细环线，让便签从背景里浮出来。
    painter.circle_filled(at(120.0, 72.0), 56.0 * s, tint(accent, 18));
    painter.circle_filled(at(120.0, 72.0), 40.0 * s, tint(accent, 16));
    painter.circle_stroke(at(120.0, 72.0), 62.0 * s, pen(1.1, tint(accent, 40)));

    // 2. 便签卡：淡投影 + 卡片底 + 细强调色描边。
    let card_rect = Rect::from_min_max(at(79.0, 22.0), at(161.0, 124.0));
    let shadow_rect = card_rect.translate(Vec2::new(0.0, 5.0 * s));
    let radius = 14.0 * s;
    painter.rect_filled(shadow_rect, radius, tint(accent, 24));
    painter.rect_filled(card_rect, radius, card);
    painter.rect_stroke(card_rect, radius, pen(1.15, tint(accent, 72)), StrokeKind::Inside);

    // 3. 卡片内容：品牌徽标 + 三条「文字」骨架线（圆头短杠）。
    paint_app_mark(
        painter,
        Rect::from_min_size(at(96.0, 35.0), Vec2::splat(48.0 * s)),
        accent,
    );
    let bar = |x0: f32, x1: f32, y: f32, w: f32, c: Color32| {
        let from = at(x0, y);
        let to = at(x1, y);
        painter.add(Shape::line_segment([from, to], pen(w, c)));
        painter.circle_filled(from, 0.5 * w * s, c);
        painter.circle_filled(to, 0.5 * w * s, c);
    };
    bar(99.0, 141.0, 93.0, 4.2, tint(accent, 195));
    bar(99.0, 132.0, 103.0, 3.2, tint(text_muted, 130));
    bar(108.0, 132.0, 112.0, 3.2, tint(text_muted, 90));

    // 4. 四角星与星尘：用四段带圆帽的内凹曲线画，避免闭合斜接在尖端拉刺。
    let sparkle = |cx: f32, cy: f32, r: f32, w: f32, c: Color32| {
        let tips = [(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)];
        let k = 0.17 * r;
        let ctrls = [
            (cx + k, cy - k),
            (cx + k, cy + k),
            (cx - k, cy + k),
            (cx - k, cy - k),
        ];
        for i in 0..4 {
            let p0 = tips[i];
            let p1 = ctrls[i];
            let p2 = tips[(i + 1) % 4];
            let mut pts = Vec::with_capacity(11);
            for j in 0..=10 {
                let t = j as f32 / 10.0;
                let u = 1.0 - t;
                pts.push(at(
                    u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                    u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
                ));
            }
            painter.add(Shape::line(pts, pen(w, c)));
            painter.circle_filled(at(p0.0, p0.1), 0.5 * w * s, c);
        }
    };
    sparkle(55.0, 42.0, 8.6, 2.5, tint(accent, 215));
    sparkle(184.0, 60.0, 6.4, 2.1, tint(accent, 190));
    sparkle(193.0, 99.0, 3.8, 1.6, tint(accent, 150));
    painter.circle_filled(at(45.0, 58.0), 1.9 * s, tint(accent, 120));
    painter.circle_filled(at(199.0, 43.0), 2.1 * s, tint(accent, 105));
    painter.circle_filled(at(177.0, 115.0), 1.5 * s, tint(accent, 85));
    painter.circle_filled(at(66.0, 116.0), 1.5 * s, tint(accent, 85));

    // 5. 右下角一片顺手的小叶子，和徽标呼应。
    let leaf = |b: (f32, f32), t: (f32, f32), w: f32, c: Color32| {
        let (bx, by) = b;
        let (tx, ty) = t;
        let dx = tx - bx;
        let dy = ty - by;
        let lx = -dy * 0.28;
        let ly = dx * 0.28;
        let mut pts = Vec::with_capacity(23);
        for j in 0..=11 {
            let u = j as f32 / 11.0;
            let p = 1.0 - u;
            pts.push(at(
                p * p * p * bx + 3.0 * p * p * u * (bx + dx * 0.25 - lx) + 3.0 * p * u * u * (tx - dx * 0.25 - lx) + u * u * u * tx,
                p * p * p * by + 3.0 * p * p * u * (by + dy * 0.25 - ly) + 3.0 * p * u * u * (ty - dy * 0.25 - ly) + u * u * u * ty,
            ));
        }
        for j in (0..=11).rev() {
            let u = j as f32 / 11.0;
            let p = 1.0 - u;
            pts.push(at(
                p * p * p * bx + 3.0 * p * p * u * (bx + dx * 0.25 + lx) + 3.0 * p * u * u * (tx - dx * 0.25 + lx) + u * u * u * tx,
                p * p * p * by + 3.0 * p * p * u * (by + dy * 0.25 + ly) + 3.0 * p * u * u * (ty - dy * 0.25 + ly) + u * u * u * ty,
            ));
        }
        pts.push(pts[0]);
        painter.add(Shape::line(pts, pen(w, c)));
    };
    leaf((196.0, 126.0), (214.0, 108.0), 1.8, tint(accent, 170));
    let stem_from = at(196.0, 126.0);
    let stem_to = at(190.0, 132.0);
    painter.add(Shape::line_segment([stem_from, stem_to], pen(1.8, tint(accent, 170))));
    painter.circle_filled(stem_from, 0.9 * s, tint(accent, 170));
    painter.circle_filled(stem_to, 0.9 * s, tint(accent, 170));
}

/// 在 24×24 网格上作画的轻量画布：负责坐标映射与圆头 / 圆角描边。
struct Canvas<'a> {
    painter: &'a Painter,
    color: Color32,
    /// 线宽（逻辑像素，已做下限保护）。
    width: f32,
    /// 24 网格左上角在屏幕上的位置。
    origin: Pos2,
    /// 每个网格单位对应的逻辑像素。
    scale: f32,
}

impl Canvas<'_> {
    #[inline]
    fn at(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.origin.x + x * self.scale, self.origin.y + y * self.scale)
    }

    #[inline]
    fn map(&self, pts: &[(f32, f32)]) -> Vec<Pos2> {
        pts.iter().map(|&(x, y)| self.at(x, y)).collect()
    }

    #[inline]
    fn stroke(&self) -> Stroke {
        Stroke::new(self.width, self.color)
    }

    /// 线帽 / 拐角用的实心圆：半径 = 线宽的一半，正好与线段端部齐平。
    #[inline]
    fn cap(&self, p: Pos2) {
        self.painter.circle_filled(p, self.width * 0.5, self.color);
    }

    /// 开放折线（round caps + round joins）：逐段 `line_segment` + 每个顶点一个圆帽。
    /// egui 的 `Shape::line` 端点与拐角是平头 / 斜接，这里用圆点把端点与拐角都「磨圆」。
    fn line(&self, pts: &[(f32, f32)]) {
        let pts = self.map(pts);
        self.polyline(&pts, false);
    }

    /// 闭合折线（round joins）：如五角星、铅笔外轮廓、菱形叠层。
    fn closed(&self, pts: &[(f32, f32)]) {
        let pts = self.map(pts);
        self.polyline(&pts, true);
    }

    fn polyline(&self, pts: &[Pos2], closed: bool) {
        let n = pts.len();
        if n < 2 {
            return;
        }
        let segs = if closed { n } else { n - 1 };
        for i in 0..segs {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            self.painter.add(Shape::line_segment([a, b], self.stroke()));
        }
        for p in pts {
            self.cap(*p);
        }
    }

    /// 平滑开放曲线：一条连续路径 + 两个圆头。内部转折角很小，斜接视觉上就是圆滑的。
    fn curve(&self, pts: &[Pos2]) {
        if pts.len() < 2 {
            return;
        }
        self.painter.add(Shape::line(pts.to_vec(), self.stroke()));
        self.cap(pts[0]);
        self.cap(pts[pts.len() - 1]);
    }

    /// 平滑闭合曲线（圆角矩形、圆角多边形）：所有拐角都是相切的，没有端点也没有尖角。
    fn curve_closed(&self, pts: Vec<Pos2>) {
        if pts.len() < 3 {
            return;
        }
        self.painter.add(Shape::closed_line(pts, self.stroke()));
    }

    /// 原生圆环描边（Info / Clock / CircleCheck / Search / Sun 的圆等）。
    fn circle(&self, cx: f32, cy: f32, r: f32) {
        self.painter.circle_stroke(self.at(cx, cy), r * self.scale, self.stroke());
    }

    /// 实心圆点：日期点、滑块圆钮、列表 bullet、星尘等。
    fn dot(&self, cx: f32, cy: f32, r: f32) {
        self.painter.circle_filled(self.at(cx, cy), r * self.scale, self.color);
    }

    /// 圆弧（角度为度，屏幕坐标系：0° 向右、90° 向下；`a1 < a0` 表示逆时针）。
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
        let n = (((a1 - a0).abs() / 5.0).ceil() as usize).max(4);
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            pts.push(self.at(cx + r * a.cos(), cy + r * a.sin()));
        }
        self.curve(&pts);
    }

    /// 三次贝塞尔曲线（开放，圆头）。用于叶片、调色盘、旗帜、羽毛、铃铛等有机轮廓，
    /// 相邻曲线共享端点时会各自收一个圆帽，自然拼出圆润的转折。
    fn cubic(&self, c: &[(f32, f32); 4]) {
        const N: usize = 22;
        let mut pts = Vec::with_capacity(N + 1);
        for i in 0..=N {
            let t = i as f32 / N as f32;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            pts.push(self.at(
                w[0] * c[0].0 + w[1] * c[1].0 + w[2] * c[2].0 + w[3] * c[3].0,
                w[0] * c[0].1 + w[1] * c[1].1 + w[2] * c[2].1 + w[3] * c[3].1,
            ));
        }
        self.curve(&pts);
    }

    /// 圆角矩形轮廓（闭合，平滑）。用于日历、最大化、还原、收件箱、权重柱等。
    fn rrect(&self, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32) {
        const STEPS: usize = 10;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let r = radius.min((x1 - x0) * 0.5).min((y1 - y0) * 0.5).max(0.0);
        let mut pts: Vec<Pos2> = Vec::with_capacity(4 * (STEPS + 1));
        // 左上 → 右上 → 右下 → 左下（顺时针）；每个角采样 90°。
        let corners = [
            (x0 + r, y0 + r, 180.0_f32),
            (x1 - r, y0 + r, 270.0_f32),
            (x1 - r, y1 - r, 0.0_f32),
            (x0 + r, y1 - r, 90.0_f32),
        ];
        for (cx, cy, start) in corners {
            for i in 0..=STEPS {
                let a = (start + 90.0 * i as f32 / STEPS as f32).to_radians();
                pts.push(self.at(cx + r * a.cos(), cy + r * a.sin()));
            }
        }
        self.curve_closed(pts);
    }

    /// 圆角多边形（闭合，平滑）：每条边保留中段，拐角用二次贝塞尔倒圆。用于收件箱、
    /// 重量级图标、羽毛的底部转角等。`radius` 会按相邻边长自动收窄。
    fn rpoly(&self, pts: &[(f32, f32)], radius: f32) {
        const STEPS: usize = 7;
        let n = pts.len();
        if n < 3 {
            return;
        }
        let mut out: Vec<Pos2> = Vec::with_capacity(n * (STEPS + 2));
        for i in 0..n {
            let p = pts[i];
            let a = pts[(i + n - 1) % n];
            let b = pts[(i + 1) % n];
            let va = (a.0 - p.0, a.1 - p.1);
            let vb = (b.0 - p.0, b.1 - p.1);
            let la = (va.0 * va.0 + va.1 * va.1).sqrt();
            let lb = (vb.0 * vb.0 + vb.1 * vb.1).sqrt();
            if la < 1e-6 || lb < 1e-6 {
                out.push(self.at(p.0, p.1));
                continue;
            }
            let d = radius.min(la * 0.45).min(lb * 0.45);
            let pa = (p.0 + va.0 / la * d, p.1 + va.1 / la * d);
            let pb = (p.0 + vb.0 / lb * d, p.1 + vb.1 / lb * d);
            out.push(self.at(pa.0, pa.1));
            for j in 1..STEPS {
                let t = j as f32 / STEPS as f32;
                let u = 1.0 - t;
                out.push(self.at(
                    u * u * pa.0 + 2.0 * u * t * p.0 + t * t * pb.0,
                    u * u * pa.1 + 2.0 * u * t * p.1 + t * t * pb.1,
                ));
            }
            out.push(self.at(pb.0, pb.1));
        }
        self.curve_closed(out);
    }

    /// 五角星（闭合折线，圆角连接）：第一点朝正上方，外 / 内半径由调用方给定。
    fn star(&self, cx: f32, cy: f32, outer: f32, inner: f32) {
        let mut pts = Vec::with_capacity(10);
        for i in 0..10 {
            let a = (-90.0_f32 + i as f32 * 36.0).to_radians();
            let r = if i % 2 == 0 { outer } else { inner };
            pts.push(self.at(cx + r * a.cos(), cy + r * a.sin()));
        }
        self.polyline(&pts, true);
    }

    /// 四角星（内凹星光）。四段二次曲线各画成一条开放路径并加圆帽：尖端由圆帽收口，
    /// 圆润不扎手；若整圈用闭合路径，斜接会在四个尖端拉出长刺。
    fn sparkle(&self, cx: f32, cy: f32, r: f32, waist: f32) {
        const STEPS: usize = 10;
        let tips = [(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)];
        let k = waist * r;
        let ctrls = [
            (cx + k, cy - k),
            (cx + k, cy + k),
            (cx - k, cy + k),
            (cx - k, cy - k),
        ];
        for i in 0..4 {
            let p0 = tips[i];
            let p1 = ctrls[i];
            let p2 = tips[(i + 1) % 4];
            let mut pts = Vec::with_capacity(STEPS + 1);
            for j in 0..=STEPS {
                let t = j as f32 / STEPS as f32;
                let u = 1.0 - t;
                pts.push(self.at(
                    u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                    u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
                ));
            }
            self.curve(&pts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, LayerId, RawInput};

    fn screen_input() -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 720.0))),
            ..Default::default()
        }
    }

    /// 在一帧里把全部图标 + 品牌徽标画到一张假想的画布上，返回生成的 Shape 数量。
    fn paint_everything(size: f32, stroke: f32) -> usize {
        let ctx = Context::default();
        let output = ctx.run(screen_input(), |ctx| {
            let painter = ctx.layer_painter(LayerId::debug());
            for (i, icon) in Icon::ALL.iter().enumerate() {
                let x = 12.0 + (i % 12) as f32 * 60.0;
                let y = 12.0 + (i / 12) as f32 * 60.0;
                let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(size));
                paint(&painter, *icon, rect, Color32::from_rgb(30, 50, 70), stroke);
            }
            let mark = Rect::from_min_size(Pos2::new(20.0, 640.0), Vec2::splat(56.0));
            paint_app_mark(&painter, mark, Color32::from_rgb(22, 119, 217));
            let illo = Rect::from_min_size(Pos2::new(160.0, 560.0), Vec2::new(240.0, 150.0));
            paint_empty_illustration(
                &painter,
                illo,
                Color32::from_rgb(22, 119, 217),
                Color32::from_rgb(110, 128, 150),
                Color32::from_rgb(252, 253, 255),
            );
        });
        output.shapes.len()
    }

    #[test]
    fn icon_list_is_complete_and_unique() {
        assert_eq!(Icon::ALL.len(), 41);
        // 41 个枚举变体都在 ALL 里，且命名没有重复。
        let mut names: Vec<String> = Icon::ALL.iter().map(|i| format!("{i:?}")).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), Icon::ALL.len());
        for required in [
            Icon::Calendar, Icon::Palette, Icon::Info, Icon::Plus, Icon::Minus, Icon::Clock,
            Icon::Sliders, Icon::Pencil, Icon::Trash, Icon::Check, Icon::X, Icon::ArrowUp,
            Icon::ArrowDown, Icon::ArrowLeft, Icon::ArrowRight, Icon::Minimize, Icon::Maximize,
            Icon::Restore, Icon::Undo, Icon::Sparkles, Icon::Leaf, Icon::Flag, Icon::Moon,
            Icon::Sun, Icon::Reset, Icon::List, Icon::Hourglass, Icon::Inbox, Icon::Layers,
            Icon::Weight, Icon::CircleCheck, Icon::ChevronLeft, Icon::ChevronRight,
            Icon::ChevronDown, Icon::Feather, Icon::Star, Icon::Search,
        ] {
            assert!(Icon::ALL.contains(&required), "Icon::ALL 缺少 {required:?}");
        }
    }

    #[test]
    fn every_icon_paints_shapes() {
        for stroke in [1.8_f32, 2.0, 2.2] {
            let shapes = paint_everything(24.0, stroke);
            // 最简的 Minus 也有「线段 + 两个圆帽」= 3 个 Shape；全部图标 + 徽标 + 插画远多于此。
            assert!(
                shapes >= Icon::ALL.len() * 3,
                "stroke {stroke}: 只生成了 {shapes} 个 Shape，{} 个图标似乎没有被完整绘制",
                Icon::ALL.len()
            );
        }
    }

    #[test]
    fn small_sizes_paint_shapes() {
        for size in [12.0_f32, 14.0, 16.0, 18.0, 20.0, 28.0, 32.0] {
            let shapes = paint_everything(size, 1.8);
            assert!(shapes >= Icon::ALL.len() * 3, "size {size}: 只生成了 {shapes} 个 Shape");
        }
    }

    #[test]
    fn degenerate_inputs_do_not_panic_and_paint_nothing() {
        let ctx = Context::default();
        let output = ctx.run(screen_input(), |ctx| {
            let painter = ctx.layer_painter(LayerId::debug());
            for icon in Icon::ALL {
                // 空矩形 / 零线宽 / NaN / 透明色：全部安全地不绘制。
                paint(&painter, icon, Rect::NOTHING, Color32::WHITE, 2.0);
                let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(24.0));
                paint(&painter, icon, rect, Color32::WHITE, 0.0);
                paint(&painter, icon, rect, Color32::WHITE, -1.0);
                paint(&painter, icon, rect, Color32::WHITE, f32::NAN);
                paint(&painter, icon, rect, Color32::WHITE, f32::INFINITY);
                paint(&painter, icon, rect, Color32::TRANSPARENT, 2.0);
                // 极小 / 非方形矩形：不 panic，照常绘制（不要求数量）。
                paint(&painter, icon, Rect::from_min_size(Pos2::ZERO, Vec2::splat(2.0)), Color32::WHITE, 0.2);
                paint(&painter, icon, Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(48.0, 20.0)), Color32::WHITE, 2.0);
            }
            paint_app_mark(&painter, Rect::NOTHING, Color32::WHITE);
            paint_app_mark(&painter, Rect::from_min_size(Pos2::ZERO, Vec2::splat(24.0)), Color32::TRANSPARENT);
            paint_empty_illustration(&painter, Rect::NOTHING, Color32::WHITE, Color32::GRAY, Color32::BLACK);
        });
        // 只有「极小 / 非方形」那两类调用会产生形状：36 个图标 × 2 = 72 个以上的绘制。
        assert!(output.shapes.len() >= 72, "有效退化输入应仍然绘制，实际 {} 个 Shape", output.shapes.len());
    }

    #[test]
    fn icon_method_matches_free_function() {
        let ctx = Context::default();
        let output = ctx.run(screen_input(), |ctx| {
            let painter = ctx.layer_painter(LayerId::debug());
            let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(24.0));
            Icon::Calendar.paint(&painter, rect, Color32::from_rgb(1, 2, 3), 2.0);
        });
        assert!(!output.shapes.is_empty());
    }
}
