//! 「时笺」— 日程倒计时桌面应用入口。
//! 自定义无边框圆角窗口、PCL 风格蓝白布局、流畅动效与可定制主题。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod model;
mod theme;
mod widgets;

#[cfg(test)]
mod ui_tests;

use std::sync::Arc;

use eframe::egui::{
    self, FontData, FontDefinitions, FontFamily, FontId, TextStyle, ViewportBuilder,
};
use eframe::egui::style::ScrollStyle;

use app::ShiJianApp;
use widgets::{FONT_BOLD, FONT_MEDIUM, FONT_MONO_BOLD};

const APP_TITLE: &str = "时笺 · 日程倒计时";

fn main() -> eframe::Result {
    let icon = load_icon();
    let mut viewport = ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_app_id("shijian.time-note")
        .with_inner_size([1220.0, 780.0])
        .with_min_inner_size([1080.0, 720.0])
        .with_position([30.0, 10.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(true)
        .with_titlebar_shown(false)
        .with_titlebar_buttons_shown(false);
    if std::env::var("SHIJIAN_MAXIMIZED").is_ok() {
        viewport = viewport.with_maximized(true);
    }
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        vsync: true,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };

    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            setup_style(&cc.egui_ctx);
            Ok(Box::new(ShiJianApp::new(cc)))
        }),
    )
}

fn load_icon() -> Option<Arc<egui::IconData>> {
    let bytes = include_bytes!("../assets/icon.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = (image.width(), image.height());
    Some(Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }))
}

/// Bundle open-source CJK + numeric fonts so the app looks identical on every
/// Windows machine (no dependency on installed fonts).
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "shijian-regular".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansSC-Regular.otf"
        ))),
    );
    fonts.font_data.insert(
        "shijian-medium".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansSC-Medium.otf"
        ))),
    );
    fonts.font_data.insert(
        "shijian-bold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansSC-Bold.otf"
        ))),
    );
    fonts.font_data.insert(
        "shijian-mono-medium".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        "shijian-mono-bold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Bold.ttf"
        ))),
    );

    // Keep the bundled emoji fallback from the default fonts for rare glyphs.
    let emoji_fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|name| !name.starts_with("shijian-") && !name.contains("Ubuntu"))
        .collect();

    let with_fallback = |mut list: Vec<String>| -> Vec<String> {
        list.extend(emoji_fallback.iter().cloned());
        list
    };

    fonts.families.insert(
        FontFamily::Proportional,
        with_fallback(vec![
            "shijian-regular".to_owned(),
            "shijian-medium".to_owned(),
            "shijian-bold".to_owned(),
        ]),
    );
    fonts.families.insert(
        FontFamily::Name(FONT_MEDIUM.into()),
        with_fallback(vec![
            "shijian-medium".to_owned(),
            "shijian-regular".to_owned(),
            "shijian-bold".to_owned(),
        ]),
    );
    fonts.families.insert(
        FontFamily::Name(FONT_BOLD.into()),
        with_fallback(vec![
            "shijian-bold".to_owned(),
            "shijian-medium".to_owned(),
            "shijian-regular".to_owned(),
        ]),
    );
    fonts.families.insert(
        FontFamily::Monospace,
        with_fallback(vec![
            "shijian-mono-medium".to_owned(),
            "shijian-mono-bold".to_owned(),
            "shijian-regular".to_owned(),
        ]),
    );
    fonts.families.insert(
        FontFamily::Name(FONT_MONO_BOLD.into()),
        with_fallback(vec![
            "shijian-mono-bold".to_owned(),
            "shijian-mono-medium".to_owned(),
            "shijian-bold".to_owned(),
            "shijian-regular".to_owned(),
        ]),
    );

    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    // Apply to BOTH the light and dark style slots; egui picks the active one
    // from ThemePreference, and we want our spacing/scroll styling in both.
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Name(FONT_MEDIUM.into())),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        );
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.window_margin = egui::Margin::same(8);
        style.spacing.menu_margin = egui::Margin::symmetric(10, 8);
        style.interaction.tooltip_delay = 0.35;
        style.animation_time = 0.12;
        style.spacing.scroll = ScrollStyle::solid();
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.bar_inner_margin = 8.0;
        style.spacing.scroll.bar_outer_margin = 0.0;
        style.spacing.scroll.handle_min_length = 28.0;
        style.spacing.scroll.dormant_handle_opacity = 0.55;
        style.spacing.scroll.active_handle_opacity = 0.8;
        style.spacing.scroll.interact_handle_opacity = 1.0;
        style.spacing.scroll.dormant_background_opacity = 0.0;
        style.spacing.scroll.active_background_opacity = 0.0;
        style.spacing.scroll.interact_background_opacity = 0.0;
    });
}
