//! 「时笺」应用主体：布局、首页日程、主题工坊、关于页、编辑器与动效。

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::{Datelike, NaiveDate, Timelike};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Id, Key, Order, Pos2, Rect,
    ResizeDirection, Response, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, ViewportCommand,
};
use eframe::egui::scroll_area::ScrollBarVisibility;

use crate::icons::{self, Icon};
use crate::model::{
    self, AppState, Counts, Filter, QuickDeadline, Schedule, SortMode, Urgency,
};
use crate::theme::{self, mix, MotionLevel, Palette, ThemeSettings};
use crate::widgets::*;

const APP_NAME: &str = "时笺";
const APP_VERSION: &str = "1.0.0";
const TAGLINE: &str = "把重要的事，写进时间里。";

const TOPBAR_H: f32 = 66.0;
const SHADOW_MARGIN: f32 = 12.0;
const CARD_H: f32 = 128.0;
const CARD_GAP: f32 = 12.0;
const RIGHT_GROUP_W: f32 = 224.0;
const NAV_TAB_W: f32 = 112.0;
const NAV_TAB_GAP: f32 = 6.0;

// ===========================================================================
// 页面与瞬时状态
// ===========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Theme,
    About,
}

impl Page {
    const ALL: [Page; 3] = [Page::Home, Page::Theme, Page::About];

    fn index(self) -> usize {
        match self {
            Page::Home => 0,
            Page::Theme => 1,
            Page::About => 2,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Page::Home => "日程",
            Page::Theme => "主题",
            Page::About => "关于",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Page::Home => Icon::Calendar,
            Page::Theme => Icon::Palette,
            Page::About => Icon::Info,
        }
    }
}

#[derive(Clone, Debug)]
struct EditorState {
    schedule_id: Option<u64>,
    title: String,
    note: String,
    weight: u8,
    date: NaiveDate,
    hour: u32,
    minute: u32,
    view_year: i32,
    view_month: u32,
    cal_anim: f32,
    cal_dir: f32,
    anim: f32,
    closing: bool,
    error: Option<String>,
    error_title: bool,
    shake_at: Option<f64>,
    focus_title: bool,
    title_focus_done: bool,
}

impl EditorState {
    fn new(now: i64) -> Self {
        let ts = model::quick_deadline(QuickDeadline::InOneHour, now);
        let dt = model::local_from_ts(ts);
        let date = dt.date();
        Self {
            schedule_id: None,
            title: String::new(),
            note: String::new(),
            weight: 5,
            date,
            hour: dt.hour(),
            minute: dt.minute(),
            view_year: date.year(),
            view_month: date.month(),
            cal_anim: 1.0,
            cal_dir: 0.0,
            anim: 0.0,
            closing: false,
            error: None,
            error_title: false,
            shake_at: None,
            focus_title: true,
            title_focus_done: false,
        }
    }

    fn from_schedule(s: &Schedule) -> Self {
        let dt = model::local_from_ts(s.deadline);
        let date = dt.date();
        Self {
            schedule_id: Some(s.id),
            title: s.title.clone(),
            note: s.note.clone(),
            weight: s.weight,
            date,
            hour: dt.hour(),
            minute: dt.minute(),
            view_year: date.year(),
            view_month: date.month(),
            cal_anim: 1.0,
            cal_dir: 0.0,
            anim: 0.0,
            closing: false,
            error: None,
            error_title: false,
            shake_at: None,
            focus_title: false,
            title_focus_done: true,
        }
    }

    fn deadline_ts(&self) -> Option<i64> {
        model::timestamp_from_local(self.date, self.hour, self.minute)
    }

    fn set_deadline(&mut self, ts: i64) {
        let dt = model::local_from_ts(ts);
        self.date = dt.date();
        self.hour = dt.hour();
        self.minute = dt.minute();
        self.view_year = dt.year();
        self.view_month = dt.month();
        self.cal_anim = 1.0;
        self.cal_dir = 0.0;
    }
}

#[derive(Clone, Debug)]
enum ToastAction {
    UndoDelete(Schedule, usize),
    UndoComplete(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToastTone {
    Success,
    Info,
    Danger,
}

#[derive(Clone, Debug)]
struct Toast {
    message: String,
    icon: Icon,
    tone: ToastTone,
    action_label: Option<String>,
    action: Option<ToastAction>,
    born: f64,
    remaining: f32,
}

#[derive(Clone, Debug)]
enum CardAction {
    Edit(u64),
    Weight(u64, i8),
    Complete(u64),
    Delete(u64),
}

#[derive(Clone, Copy, Debug)]
struct Layout {
    screen: Rect,
    window: Rect,
    topbar: Rect,
    sidebar: Rect,
    content: Rect,
    content_inner: Rect,
    radius: f32,
    maximized: bool,
}

// ===========================================================================
// 应用主体
// ===========================================================================

pub struct ShiJianApp {
    state: AppState,
    filter: Filter,
    page: Page,
    page_anim: f32,
    display: Palette,
    palette_ready: bool,
    now: i64,
    last_time: f64,
    animating: bool,
    tab_x: Option<f32>,
    card_y: HashMap<u64, f32>,
    card_born: HashMap<u64, f64>,
    scroll_to_top: bool,
    editor: Option<EditorState>,
    toast: Option<Toast>,
    dirty_at: Option<f64>,
    auto_shot: Option<String>,
    shot_requested: bool,
    shot_requested_at: f64,
    ephemeral: bool,
    shot_trigger: Option<String>,
    pending_shot_path: Option<String>,
    #[allow(dead_code)]
    toast_action_rect: Option<Rect>,
    #[allow(dead_code)]
    last_scroll_offset: f32,
    #[allow(dead_code)]
    debug_scroll: Option<f32>,
}

impl ShiJianApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let now = model::now_ts();
        let loaded = model::load_or_seed(now);
        let target = loaded.state.theme.resolved_palette();
        let mut app = Self {
            state: loaded.state,
            filter: Filter::Pending,
            page: Page::Home,
            page_anim: 0.0,
            display: target,
            palette_ready: true,
            now,
            last_time: 0.0,
            animating: true,
            tab_x: None,
            card_y: HashMap::new(),
            card_born: HashMap::new(),
            scroll_to_top: false,
            editor: None,
            toast: None,
            dirty_at: None,
            auto_shot: std::env::var("SHIJIAN_AUTOSHOT").ok().filter(|s| !s.is_empty()),
            shot_requested: false,
            shot_requested_at: 0.0,
            ephemeral: std::env::var("SHIJIAN_AUTOSHOT").is_ok(),
            shot_trigger: std::env::var("SHIJIAN_SHOT_TRIGGER").ok().filter(|s| !s.is_empty()),
            pending_shot_path: None,
            toast_action_rect: None,
            last_scroll_offset: 0.0,
            debug_scroll: None,
        };
        // Optional deterministic start scenes for screenshots / visual QA.
        // Compose tokens with '+': e.g. SHIJIAN_SCENE=theme+night, modal, edit+sunset.
        let mut scene_clean = false;
        if let Ok(scene) = std::env::var("SHIJIAN_SCENE") {
            for token in scene.split('+') {
                match token.trim() {
                    "home" => app.page = Page::Home,
                    "theme" => app.page = Page::Theme,
                    "about" => app.page = Page::About,
                    "modal" => app.editor = Some(EditorState::new(now)),
                    "edit" => {
                        let id = app.state.schedules.first().map(|s| s.id);
                        app.open_editor(id, 0.0);
                    }
                    "mint" | "sunset" | "sakura" | "violet" | "night" | "sky" => {
                        app.state.theme = ThemeSettings::from_preset(token.trim());
                        app.display = app.state.theme.resolved_palette();
                    }
                    "empty" => {
                        app.state.schedules.clear();
                        app.filter = Filter::Pending;
                    }
                    "completed" => app.filter = Filter::Completed,
                    "overdue" => app.filter = Filter::Overdue,
                    "clean" => scene_clean = true,
                    "scrolled" => app.debug_scroll = Some(1.0),
                    _ => {}
                }
            }
        }
        if let Some(msg) = loaded.message {
            let icon = if loaded.kind == model::LoadKind::Recovered {
                Icon::Info
            } else {
                Icon::Sparkles
            };
            app.push_toast(0.0, msg, icon, ToastTone::Info, None);
        }
        if scene_clean {
            app.toast = None;
        }
        app
    }

    fn mark_dirty(&mut self, time: f64) {
        self.dirty_at = Some(time);
    }

    fn save_now(&mut self, time: f64) {
        self.dirty_at = None;
        if self.ephemeral {
            return;
        }
        if let Err(err) = model::save_state(&self.state) {
            self.push_toast(
                time,
                format!("保存到本地失败：{err}"),
                Icon::Info,
                ToastTone::Danger,
                None,
            );
        }
    }

    fn push_toast(
        &mut self,
        time: f64,
        message: impl Into<String>,
        icon: Icon,
        tone: ToastTone,
        action: Option<(String, ToastAction)>,
    ) {
        let (action_label, action) = match action {
            Some((label, act)) => (Some(label), Some(act)),
            None => (None, None),
        };
        self.toast = Some(Toast {
            message: message.into(),
            icon,
            tone,
            action_label,
            action,
            born: time,
            remaining: 4.8,
        });
    }

    fn open_editor(&mut self, schedule_id: Option<u64>, _time: f64) {
        if let Some(id) = schedule_id {
            if let Some(s) = self.state.schedule(id) {
                self.editor = Some(EditorState::from_schedule(s));
            }
        } else {
            self.editor = Some(EditorState::new(self.now));
        }
    }

    fn go_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_anim = 0.0;
            self.animating = true;
        }
    }

    fn set_filter(&mut self, filter: Filter) {
        if self.filter != filter {
            self.filter = filter;
            self.scroll_to_top = true;
        }
    }

    fn layout_for(&self, ctx: &egui::Context) -> Layout {
        let screen = ctx.screen_rect();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let margin = if maximized { 0.0 } else { SHADOW_MARGIN };
        let window = screen.shrink(margin);
        let radius = if maximized {
            0.0
        } else {
            self.display.corner_radius.clamp(10.0, 22.0)
        };
        let topbar = Rect::from_min_size(window.min, Vec2::new(window.width(), TOPBAR_H));
        let body_top = topbar.bottom();
        let sidebar_w = (window.width() * 0.266).clamp(282.0, 324.0);
        let sidebar = Rect::from_min_max(
            Pos2::new(window.left(), body_top),
            Pos2::new(window.left() + sidebar_w, window.bottom()),
        );
        let content = Rect::from_min_max(Pos2::new(sidebar.right(), body_top), window.max);
        let pad_x = if window.width() < 1140.0 { 26.0 } else { 34.0 };
        let raw_w = (content.width() - pad_x * 2.0).max(200.0);
        let inner_w = raw_w.min(980.0);
        let left = content.left() + pad_x + (raw_w - inner_w) * 0.5;
        let content_inner = Rect::from_min_max(
            Pos2::new(left, body_top + 22.0),
            Pos2::new(left + inner_w, window.bottom()),
        );
        Layout {
            screen,
            window,
            topbar,
            sidebar,
            content,
            content_inner,
            radius,
            maximized,
        }
    }

    fn modal_rect(&self, layout: &Layout) -> Rect {
        let width = 900.0_f32.min(layout.window.width() - 72.0);
        let height = 622.0_f32.min(layout.window.height() - 56.0);
        Rect::from_center_size(layout.window.center(), Vec2::new(width, height))
    }

    // -----------------------------------------------------------------------
    // 键盘与保存
    // -----------------------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &egui::Context, time: f64) {
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let key_n = ctx.input(|i| i.key_pressed(Key::N));
        let ctrl_n = ctx.input(|i| i.modifiers.command && i.key_pressed(Key::N));
        let ctrl_enter = ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Enter));
        let key_1 = ctx.input(|i| i.key_pressed(Key::Num1));
        let key_2 = ctx.input(|i| i.key_pressed(Key::Num2));

        if esc {
            if let Some(ed) = self.editor.as_mut() {
                if !ed.closing {
                    ed.closing = true;
                    self.animating = true;
                }
            }
            release_editor_focus(ctx);
        }

        let editor_open = self.editor.as_ref().is_some_and(|e| !e.closing);
        if editor_open {
            if ctrl_enter {
                self.try_save_editor(time);
            }
            return;
        }
        if self.editor.is_some() {
            return;
        }

        let typing = ctx.wants_keyboard_input();
        if !typing && (key_n || ctrl_n) {
            self.open_editor(None, time);
            return;
        }
        if !typing && self.page == Page::Home {
            if key_1 && self.state.sort_mode != SortMode::Date {
                self.state.set_sort_mode(SortMode::Date);
                self.mark_dirty(time);
            } else if key_2 && self.state.sort_mode != SortMode::Weight {
                self.state.set_sort_mode(SortMode::Weight);
                self.mark_dirty(time);
            }
        }
    }

    fn try_save_editor(&mut self, time: f64) {
        let Some(ed) = self.editor.as_ref() else {
            return;
        };
        if ed.closing {
            return;
        }
        let title = ed.title.trim().to_string();
        if title.is_empty() {
            if let Some(ed) = self.editor.as_mut() {
                ed.error = Some("给这条日程起个名字吧。".to_string());
                ed.error_title = true;
                ed.shake_at = Some(time);
                ed.closing = false;
                ed.focus_title = true;
                ed.title_focus_done = false;
            }
            self.animating = true;
            return;
        }
        let Some(deadline) = ed.deadline_ts() else {
            if let Some(ed) = self.editor.as_mut() {
                ed.error = Some("这个截止时间似乎不太对，请重新选择。".to_string());
                ed.error_title = false;
                ed.shake_at = Some(time);
            }
            self.animating = true;
            return;
        };
        let note = ed.note.trim().to_string();
        let weight = model::clamp_weight(ed.weight);
        let schedule_id = ed.schedule_id;
        let was_new = schedule_id.is_none();

        if let Some(id) = schedule_id {
            if self.state.update_schedule(id, &title, &note, deadline, weight) {
                // If the edited item no longer belongs to the current narrow filter,
                // bring the user back to the full pending view so it does not vanish.
                if self.filter != Filter::Pending && self.filter != Filter::Completed {
                    let still = self
                        .state
                        .schedule(id)
                        .is_some_and(|s| self.filter.matches(s, self.now));
                    if !still {
                        self.filter = Filter::Pending;
                        self.scroll_to_top = true;
                    }
                }
                self.push_toast(
                    time,
                    format!("已保存「{}」", title),
                    Icon::Check,
                    ToastTone::Success,
                    None,
                );
            } else {
                self.push_toast(
                    time,
                    "这条日程似乎已经不在了。",
                    Icon::Info,
                    ToastTone::Danger,
                    None,
                );
            }
        } else {
            self.state
                .add_schedule(&title, &note, deadline, weight, self.now);
            self.filter = Filter::Pending;
            self.scroll_to_top = true;
            self.push_toast(
                time,
                format!("已添加「{}」，开始倒计时吧。", title),
                Icon::Check,
                ToastTone::Success,
                None,
            );
        }
        self.editor = None;
        self.save_now(time);
        if was_new {
            self.animating = true;
        }
    }

    fn handle_card_action(&mut self, action: CardAction, time: f64) {
        match action {
            CardAction::Edit(id) => self.open_editor(Some(id), time),
            CardAction::Weight(id, delta) => {
                if let Some(s) = self.state.schedule(id) {
                    let new_w = model::clamp_weight((s.weight as i16 + delta as i16).clamp(1, 10) as u8);
                    if new_w != s.weight {
                        self.state.set_weight(id, new_w);
                        self.mark_dirty(time);
                        self.animating = true;
                    }
                }
            }
            CardAction::Complete(id) => {
                let Some(title) = self.state.schedule(id).map(|s| s.title.clone()) else {
                    return;
                };
                if let Some(now_done) = self.state.toggle_completed(id, self.now) {
                    if now_done {
                        self.push_toast(
                            time,
                            format!("已完成「{}」，做得很好。", title),
                            Icon::CircleCheck,
                            ToastTone::Success,
                            Some(("撤销".to_string(), ToastAction::UndoComplete(id))),
                        );
                    } else {
                        self.push_toast(
                            time,
                            format!("「{}」已恢复为待办。", title),
                            Icon::Undo,
                            ToastTone::Info,
                            None,
                        );
                    }
                    self.save_now(time);
                    self.animating = true;
                }
            }
            CardAction::Delete(id) => {
                if let Some((removed, index)) = self.state.delete_schedule(id) {
                    let title = removed.title.clone();
                    self.push_toast(
                        time,
                        format!("已删除「{}」", title),
                        Icon::Trash,
                        ToastTone::Danger,
                        Some(("撤销".to_string(), ToastAction::UndoDelete(removed, index))),
                    );
                    self.save_now(time);
                    self.animating = true;
                }
            }
        }
    }

    fn run_toast_action(&mut self, action: ToastAction, time: f64) {
        match action {
            ToastAction::UndoDelete(schedule, index) => {
                let title = schedule.title.clone();
                self.state.restore_schedule(schedule, index);
                self.push_toast(
                    time,
                    format!("已恢复「{}」", title),
                    Icon::Undo,
                    ToastTone::Info,
                    None,
                );
                self.save_now(time);
                self.animating = true;
            }
            ToastAction::UndoComplete(id) => {
                let Some(s) = self.state.schedule(id) else {
                    return;
                };
                if s.completed_at.is_some() {
                    let title = s.title.clone();
                    self.state.toggle_completed(id, self.now);
                    self.push_toast(
                        time,
                        format!("「{}」已恢复为待办。", title),
                        Icon::Undo,
                        ToastTone::Info,
                        None,
                    );
                    self.save_now(time);
                    self.animating = true;
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 主循环
    // -----------------------------------------------------------------------

    fn apply_visuals(&self, ctx: &egui::Context, pal: &Palette) {
        let mut v = if pal.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.dark_mode = pal.dark;
        v.override_text_color = None;
        v.window_fill = pal.tooltip_bg;
        v.window_stroke = Stroke::new(1.0_f32, with_alpha(pal.tooltip_text, 26));
        v.menu_corner_radius = cr(10.0);
        v.window_corner_radius = cr(10.0);
        v.popup_shadow = egui::epaint::Shadow {
            offset: [0, 5],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 8, 20, 80),
        };
        v.window_shadow = egui::epaint::Shadow {
            offset: [0, 5],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 8, 20, 80),
        };
        v.panel_fill = Color32::TRANSPARENT;
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.faint_bg_color = pal.input_bg;
        v.selection.bg_fill = with_alpha(pal.accent, 72);
        v.selection.stroke = Stroke::new(1.0_f32, pal.accent_text);
        v.hyperlink_color = pal.accent_text;
        v.text_cursor.stroke = Stroke::new(1.6_f32, pal.accent_text);
        v.text_cursor.preview = false;
        // Scrollbars (and anything using inactive bg fill for drag handles).
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text);
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, pal.text);
        v.widgets.inactive.bg_fill = pal.scrollbar;
        v.widgets.hovered.bg_fill = mix(pal.scrollbar, pal.accent, 0.55);
        v.widgets.active.bg_fill = pal.accent;
        v.widgets.inactive.weak_bg_fill = pal.scrollbar;
        v.widgets.hovered.weak_bg_fill = mix(pal.scrollbar, pal.accent, 0.55);
        v.widgets.active.weak_bg_fill = pal.accent;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.divider);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.card_border);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent_pressed);
        ctx.set_theme(if pal.dark {
            egui::ThemePreference::Dark
        } else {
            egui::ThemePreference::Light
        });
        ctx.set_visuals(v);
    }
}

impl ShiJianApp {
    /// The whole per-frame pipeline, independent of eframe's `Frame`, so the
    /// egui-based interaction tests can drive it headlessly via `Context::run`.
    pub(crate) fn update_inner(&mut self, ctx: &egui::Context) {
        let time = ctx.input(|i| i.time);
        let dt = if self.last_time <= 0.0 {
            1.0 / 60.0
        } else {
            (time - self.last_time).clamp(0.0, 0.12) as f32
        };
        self.last_time = time;
        self.now = model::now_ts();

        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.ephemeral {
                let _ = model::save_state(&self.state);
            }
        }

        // Smoothly approach the target palette every frame.
        let target = self.state.theme.resolved_palette();
        self.animating = false;
        if !self.palette_ready {
            self.display = target.clone();
            self.palette_ready = true;
        } else if palette_distance(&self.display, &target) > 0.0015 {
            let k = 1.0 - (-dt * 9.5).exp();
            self.display = theme::lerp_palette(&self.display, &target, k.clamp(0.0, 1.0));
            self.animating = true;
        } else {
            self.display = target;
        }
        let pal = self.display.clone();

        // Page transition.
        if self.page_anim < 1.0 {
            let speed = 0.30 * self.state.theme.motion_scale();
            self.page_anim = (self.page_anim + dt / speed.max(0.12)).min(1.0);
            self.animating = true;
        }

        // Editor enter/exit animation + calendar month fade.
        let motion_scale = self.state.theme.motion_scale();
        let mut remove_editor = false;
        if let Some(ed) = self.editor.as_mut() {
            let goal = if ed.closing { 0.0 } else { 1.0 };
            let k = 1.0 - (-dt * 17.0).exp();
            ed.anim += (goal - ed.anim) * k;
            if ed.closing && ed.anim < 0.035 {
                ed.anim = 0.0;
                remove_editor = true;
            }
            if ed.cal_anim < 1.0 {
                ed.cal_anim = (ed.cal_anim + dt / (0.22 * motion_scale).max(0.08)).min(1.0);
            }
            self.animating = true;
        }
        if remove_editor {
            self.editor = None;
            self.animating = true;
        }

        // Toast lifetime.
        if self.toast.is_some() {
            self.animating = true;
        }

        self.handle_shortcuts(ctx, time);
        self.apply_visuals(ctx, &pal);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                self.draw_root(ui, &pal, time, dt);
            });

        if self.toast.is_some() || self.editor.is_some() {
            self.animating = true;
        }
        self.handle_auto_shot(ctx);

        // Debounced save for sliders and sort changes.
        if let Some(at) = self.dirty_at {
            if self.ephemeral {
                self.dirty_at = None;
            } else if time - at > 0.32 {
                self.save_now(time);
            } else {
                self.animating = true;
            }
        }

        if self.animating {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            // Idle: still refresh fast enough that the second hand stays crisp.
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}

impl eframe::App for ShiJianApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_inner(ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if !self.ephemeral {
            let _ = model::save_state(&self.state);
        }
    }
}

impl ShiJianApp {
    /// Headless screenshot support used for visual QA:
    /// `SHIJIAN_AUTOSHOT=<png path> SHIJIAN_SCENE=<scene> shijian.exe`
    /// requests an eframe viewport screenshot once the entry animations have
    /// settled, writes it to disk, and closes the app.
    fn handle_auto_shot(&mut self, ctx: &egui::Context) {
        let time = ctx.input(|i| i.time);
        let mut captured: Option<std::sync::Arc<egui::ColorImage>> = None;
        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    captured = Some(image.clone());
                }
            }
        });
        if let Some(image) = captured {
            let path = self
                .pending_shot_path
                .take()
                .or_else(|| self.auto_shot.clone());
            let Some(path) = path else {
                return;
            };
            let [w, h] = image.size;
            let mut buf: Vec<u8> = Vec::with_capacity(w * h * 4);
            for px in &image.pixels {
                buf.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
            }
            if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                let _ = rgba.save(&path);
            }
            if self.auto_shot.is_some() {
                self.auto_shot = None;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            return;
        }
        // Trigger-file mode: keep the app alive; each frame, if the trigger file
        // contains a path, capture one screenshot to that path and consume the
        // trigger. Used by the automated UI smoke test.
        if self.auto_shot.is_none() {
            if let Some(trigger) = self.shot_trigger.clone() {
                if self.pending_shot_path.is_none() {
                    let trigger_path = std::path::Path::new(&trigger);
                    if trigger_path.exists() {
                        if let Ok(target) = std::fs::read_to_string(trigger_path) {
                            let target = target.trim().to_string();
                            let _ = std::fs::remove_file(trigger_path);
                            if !target.is_empty() {
                                self.pending_shot_path = Some(target);
                                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                                self.animating = true;
                            }
                        }
                    }
                }
            }
            return;
        }
        let editor_ready = self.editor.as_ref().is_none_or(|e| e.anim > 0.86);
        if !self.shot_requested && time > 1.55 && self.page_anim > 0.995 && editor_ready {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            self.shot_requested = true;
            self.shot_requested_at = time;
            self.animating = true;
        } else if self.shot_requested && time > self.shot_requested_at + 5.0 {
            self.auto_shot = None;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

fn palette_distance(a: &Palette, b: &Palette) -> f32 {
    if a.dark != b.dark {
        return 1.0;
    }
    let cols = [
        (a.bg_left, b.bg_left),
        (a.bg_right, b.bg_right),
        (a.accent, b.accent),
        (a.topbar_left, b.topbar_left),
        (a.topbar_right, b.topbar_right),
        (a.card, b.card),
        (a.card_hover, b.card_hover),
        (a.sidebar, b.sidebar),
        (a.text, b.text),
        (a.text_secondary, b.text_secondary),
        (a.accent_soft, b.accent_soft),
        (a.danger, b.danger),
        (a.success, b.success),
        (a.warning, b.warning),
    ];
    let mut diff = (a.corner_radius - b.corner_radius).abs() * 2.0;
    for (x, y) in cols {
        diff = diff.max((x.r() as f32 - y.r() as f32).abs());
        diff = diff.max((x.g() as f32 - y.g() as f32).abs());
        diff = diff.max((x.b() as f32 - y.b() as f32).abs());
        diff = diff.max((x.a() as f32 - y.a() as f32).abs());
    }
    diff / 255.0
}

// ===========================================================================
// 根布局、顶栏与窗口边缘
// ===========================================================================

impl ShiJianApp {
    fn draw_root(&mut self, ui: &mut Ui, pal: &Palette, time: f64, dt: f32) {
        let ctx = ui.ctx().clone();
        let layout = self.layout_for(&ctx);
        let painter = ui.painter().clone();

        // Floating window shadow, kept inside the transparent 12px margin.
        if !layout.maximized {
            let shadow = if pal.dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 130)
            } else {
                Color32::from_rgba_unmultiplied(10, 32, 68, 68)
            };
            paint_soft_shadow(
                &painter,
                layout.window,
                layout.radius,
                shadow,
                5.0,
                20.0,
            );
        }

        // Right gradient panel: base fill handles the rounded bottom-right corner,
        // the animated mesh is kept clear of that corner so nothing leaks outside.
        let bottom_r = layout.radius;
        painter.rect_filled(
            layout.content,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 0,
                se: bottom_r.round() as u8,
            },
            pal.bg_right,
        );
        let mesh_rect = Rect::from_min_max(
            layout.content.min,
            Pos2::new(layout.content.right() - bottom_r, layout.content.bottom()),
        );
        paint_content_background(&painter, mesh_rect, pal, time as f32);

        // Left sidebar.
        painter.rect_filled(
            layout.sidebar,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: bottom_r.round() as u8,
                se: 0,
            },
            pal.sidebar,
        );
        painter.line_segment(
            [
                Pos2::new(layout.sidebar.right(), layout.topbar.bottom() + 1.0),
                Pos2::new(
                    layout.sidebar.right(),
                    layout.window.bottom() - bottom_r - 1.0,
                ),
            ],
            Stroke::new(1.0_f32, pal.divider),
        );

        let allow = self.page_anim > 0.94 && self.editor.is_none();
        let ease = ease_out_cubic(self.page_anim);
        let motion_amt = self.state.theme.motion_amount();

        // Sidebar content (cross-fades between pages).
        {
            let mut side_ui =
                ui.new_child(UiBuilder::new().id_salt("sidebar_ui").max_rect(layout.sidebar));
            side_ui.set_clip_rect(layout.sidebar.intersect(side_ui.clip_rect()));
            side_ui.set_opacity(ease);
            match self.page {
                Page::Home => self.draw_sidebar_home(&mut side_ui, pal, &layout, allow),
                Page::Theme => self.draw_sidebar_theme(&mut side_ui, pal, &layout, allow),
                Page::About => self.draw_sidebar_about(&mut side_ui, pal, &layout, allow),
            }
        }

        // Right page content (fades in with a small upward slide).
        {
            let mut content_ui = ui.new_child(
                UiBuilder::new()
                    .id_salt("content_ui")
                    .max_rect(layout.content),
            );
            content_ui.set_clip_rect(layout.content.intersect(content_ui.clip_rect()));
            content_ui.set_opacity(ease);
            let offset = (1.0 - ease) * 10.0 * motion_amt;
            match self.page {
                Page::Home => self.draw_home(&mut content_ui, pal, &layout, time, dt, allow, offset),
                Page::Theme => {
                    self.draw_theme_page(&mut content_ui, pal, &layout, time, dt, allow, offset)
                }
                Page::About => {
                    self.draw_about_page(&mut content_ui, pal, &layout, allow, offset)
                }
            }
        }

        // Top bar painted last so it caps the sidebar/content seam cleanly.
        self.draw_topbar(ui, &ctx, pal, &layout, dt, allow);

        // Invisible window edge handles for resizing the borderless window.
        if self.editor.is_none() {
            self.draw_resize_handles(ui, &ctx, &layout);
        }

        // Toast first, then modal (never both visible at once).
        if self.editor.is_none() && self.toast.is_some() {
            self.draw_toast(&ctx, pal, &layout, time, dt);
        }
        if self.editor.is_some() {
            self.draw_editor(&ctx, pal, &layout, time, dt);
        }
    }

    fn draw_topbar(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        pal: &Palette,
        layout: &Layout,
        dt: f32,
        allow: bool,
    ) {
        let p = ui.painter().clone();
        let tb = layout.topbar;

        // Rounded only at the top: paint a taller rounded shape through a clip rect.
        {
            let tp = p.with_clip_rect(tb.intersect(p.clip_rect()));
            let extended = Rect::from_min_max(tb.min, Pos2::new(tb.right(), tb.bottom() + layout.radius + 4.0));
            let mid_color = mix(
                mix(pal.topbar_left, pal.topbar_right, 0.56),
                Color32::WHITE,
                0.07,
            );
            paint_rounded_h_stops(
                &tp,
                extended,
                layout.radius,
                &[pal.topbar_left, mid_color, pal.topbar_right],
            );
        }
        // Very subtle bottom sheen inside the bar.
        p.line_segment(
            [
                Pos2::new(tb.left() + 20.0, tb.bottom() - 0.5),
                Pos2::new(tb.right() - 20.0, tb.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, with_alpha(pal.topbar_text, 16)),
        );

        // Drag anywhere on the bar (interactive children registered later win hits).
        let drag = ui.interact(tb, Id::new("titlebar_drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!layout.maximized));
        }
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // ---- Brand block ----------------------------------------------------
        let logo_rect = Rect::from_min_size(
            Pos2::new(tb.left() + 20.0, tb.center().y - 20.0),
            Vec2::new(176.0, 40.0),
        );
        let logo_id = Id::new("topbar_logo");
        let logo_resp = ui.interact(logo_rect, logo_id, Sense::click());
        let logo_resp = if allow {
            logo_resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            logo_resp
        };
        let lh = ctx.animate_bool_with_time(
            logo_id.with("hover"),
            logo_resp.hovered() && allow,
            0.14,
        );
        let mark_center = Pos2::new(tb.left() + 41.0, tb.center().y);
        let mark_rect = Rect::from_center_size(mark_center, Vec2::splat(32.0));
        p.rect_filled(
            mark_rect,
            cr(9.5),
            with_alpha(pal.topbar_text, (34.0 + 18.0 * lh).round() as u8),
        );
        p.rect_stroke(
            mark_rect,
            cr(9.5),
            Stroke::new(1.0_f32, with_alpha(pal.topbar_text, 26)),
            StrokeKind::Inside,
        );
        icons::paint_app_mark(&p, mark_rect.shrink(5.5), pal.topbar_text);
        p.text(
            Pos2::new(tb.left() + 65.0, tb.center().y - 1.0),
            Align2::LEFT_CENTER,
            APP_NAME,
            bold(23.5),
            pal.topbar_text,
        );
        let mut tx = tb.left() + 119.0;
        for ch in "TIME NOTE".chars() {
            let s = ch.to_string();
            p.text(
                Pos2::new(tx, tb.center().y + 1.5),
                Align2::LEFT_CENTER,
                &s,
                medium(8.5),
                with_alpha(pal.topbar_text, 150),
            );
            tx += text_width(&p, &s, medium(8.5)) + 1.15;
        }
        if logo_resp.clicked() && allow {
            self.go_page(Page::Home);
        }

        // ---- Center navigation tabs ----------------------------------------
        let total_w = NAV_TAB_W * 3.0 + NAV_TAB_GAP * 2.0;
        let nav_left = tb.center().x - total_w * 0.5;
        let tab_y = tb.center().y - 21.0;
        let target_x = nav_left + self.page.index() as f32 * (NAV_TAB_W + NAV_TAB_GAP);
        let cur_x = self.tab_x.unwrap_or(target_x);
        let k = 1.0 - (-dt * 16.0).exp();
        let mut new_x = cur_x + (target_x - cur_x) * k;
        if (new_x - target_x).abs() < 0.08 {
            new_x = target_x;
        } else {
            self.animating = true;
        }
        self.tab_x = Some(new_x);

        let pill_rect = Rect::from_min_size(Pos2::new(new_x, tab_y), Vec2::new(NAV_TAB_W, 42.0));
        paint_soft_shadow(
            &p,
            pill_rect,
            21.0,
            Color32::from_rgba_unmultiplied(3, 24, 54, 58),
            3.0,
            12.0,
        );
        let active_pill = if pal.dark {
            mix(pal.sidebar, pal.card, 0.55)
        } else {
            Color32::from_rgb(250, 253, 255)
        };
        p.rect_filled(pill_rect, cr(21.0), active_pill);
        p.rect_stroke(
            pill_rect,
            cr(21.0),
            Stroke::new(
                1.0_f32,
                if pal.dark {
                    with_alpha(pal.topbar_text, 30)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 210)
                },
            ),
            StrokeKind::Inside,
        );

        for (i, page) in Page::ALL.iter().enumerate() {
            let rect = Rect::from_min_size(
                Pos2::new(nav_left + i as f32 * (NAV_TAB_W + NAV_TAB_GAP), tab_y),
                Vec2::new(NAV_TAB_W, 42.0),
            );
            let id = Id::new(("nav_tab", i));
            let is_active = self.page == *page;
            let resp = ui.interact(rect, id, Sense::click());
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let act = ctx.animate_bool_with_time(id.with("active"), is_active, 0.16);
            let hov = ctx.animate_bool_with_time(
                id.with("hover"),
                resp.hovered() && allow && !is_active,
                0.14,
            );
            if hov > 0.01 {
                p.rect_filled(rect, cr(21.0), fade(pal.topbar_hover, hov));
            }
            let color = mix(pal.topbar_text, pal.accent_text, act);
            let f = medium(14.0);
            let tw = text_width(&p, page.label(), f.clone());
            let gw = 19.0 + 7.0 + tw;
            let sx = rect.center().x - gw * 0.5;
            icons::paint(
                &p,
                page.icon(),
                Rect::from_center_size(Pos2::new(sx + 9.5, rect.center().y - 0.5), Vec2::splat(19.0)),
                color,
                1.9,
            );
            p.text(
                Pos2::new(sx + 26.0, rect.center().y - 0.5),
                Align2::LEFT_CENTER,
                page.label(),
                f,
                color,
            );
            if resp.clicked() && allow && !is_active {
                self.go_page(*page);
            }
        }

        // ---- Window controls ------------------------------------------------
        let close_center = Pos2::new(tb.right() - 31.0, tb.center().y);
        let max_center = close_center - Vec2::new(44.0, 0.0);
        let min_center = max_center - Vec2::new(44.0, 0.0);
        let buttons = [
            (min_center, Icon::Minimize, 0u8),
            (
                max_center,
                if layout.maximized {
                    Icon::Restore
                } else {
                    Icon::Maximize
                },
                1u8,
            ),
            (close_center, Icon::X, 2u8),
        ];
        for (center, icon, which) in buttons {
            let rect = Rect::from_center_size(center, Vec2::new(38.0, 32.0));
            let id = Id::new(("window_btn", which));
            let resp = ui.interact(rect, id, Sense::click());
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let hov = ctx.animate_bool_with_time(id.with("hover"), resp.hovered(), 0.12);
            let pressed = resp.is_pointer_button_down_on();
            if hov > 0.01 {
                let fill = if which == 2 {
                    let base = Color32::from_rgb(228, 76, 80);
                    fade(base, if pressed { 1.0 } else { hov })
                } else if pressed {
                    fade(pal.topbar_pressed, hov)
                } else {
                    fade(pal.topbar_hover, hov)
                };
                p.rect_filled(rect, cr(9.0), fill);
            }
            icons::paint(
                &p,
                icon,
                Rect::from_center_size(center - Vec2::new(0.0, 0.5), Vec2::splat(if which == 2 { 15.5 } else { 16.5 })),
                pal.topbar_text,
                1.85,
            );
            if resp.clicked() && allow {
                match which {
                    0 => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    1 => ctx.send_viewport_cmd(ViewportCommand::Maximized(!layout.maximized)),
                    _ => {
                        if !self.ephemeral {
                            let _ = model::save_state(&self.state);
                        }
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
        }
    }

    fn draw_resize_handles(&mut self, ui: &mut Ui, ctx: &egui::Context, layout: &Layout) {
        if layout.maximized {
            return;
        }
        let w = layout.window;
        let edge = 9.0;
        let corner = 18.0;
        let zones: [(Rect, ResizeDirection, CursorIcon); 8] = [
            (
                Rect::from_min_max(
                    Pos2::new(w.left() - edge, w.top() + corner),
                    Pos2::new(w.left() + edge, w.bottom() - corner),
                ),
                ResizeDirection::West,
                CursorIcon::ResizeHorizontal,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(w.right() - edge, w.top() + corner),
                    Pos2::new(w.right() + edge, w.bottom() - corner),
                ),
                ResizeDirection::East,
                CursorIcon::ResizeHorizontal,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(w.left() + corner, w.top() - edge),
                    Pos2::new(w.right() - corner, w.top() + edge),
                ),
                ResizeDirection::North,
                CursorIcon::ResizeVertical,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(w.left() + corner, w.bottom() - edge),
                    Pos2::new(w.right() - corner, w.bottom() + edge),
                ),
                ResizeDirection::South,
                CursorIcon::ResizeVertical,
            ),
            (
                Rect::from_min_max(w.min - Vec2::splat(edge), Pos2::new(w.left() + corner, w.top() + corner)),
                ResizeDirection::NorthWest,
                CursorIcon::ResizeNwSe,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(w.right() - corner, w.top() - edge),
                    Pos2::new(w.right() + edge, w.top() + corner),
                ),
                ResizeDirection::NorthEast,
                CursorIcon::ResizeNeSw,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(w.left() - edge, w.bottom() - corner),
                    Pos2::new(w.left() + corner, w.bottom() + edge),
                ),
                ResizeDirection::SouthWest,
                CursorIcon::ResizeNeSw,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(w.right() - corner, w.bottom() - corner),
                    w.max + Vec2::splat(edge),
                ),
                ResizeDirection::SouthEast,
                CursorIcon::ResizeNwSe,
            ),
        ];
        for (i, (rect, dir, cursor)) in zones.into_iter().enumerate() {
            let id = Id::new(("resize_zone", i));
            let resp = ui.interact(rect, id, Sense::drag()).on_hover_cursor(cursor);
            if resp.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }
}

// ===========================================================================
// 首页侧栏
// ===========================================================================

impl ShiJianApp {
    fn draw_sidebar_home(&mut self, ui: &mut Ui, pal: &Palette, layout: &Layout, allow: bool) {
        let p = ui.painter().clone();
        let left = layout.sidebar.left() + 28.0;
        let right = layout.sidebar.right() - 26.0;
        let now = self.now;
        let counts = self.state.counts(now);
        let local = model::local_from_ts(now);
        let mut y = layout.sidebar.top() + 18.0;

        // Eyebrow row.
        let eyebrow_y = y + 8.0;
        icons::paint(
            &p,
            Icon::Sparkles,
            Rect::from_center_size(Pos2::new(left + 7.0, eyebrow_y), Vec2::splat(14.0)),
            pal.accent_text,
            1.55,
        );
        p.text(
            Pos2::new(left + 19.0, eyebrow_y),
            Align2::LEFT_CENTER,
            "今日概览",
            medium(11.5),
            pal.text_secondary,
        );
        let date_txt = format!(
            "{}月{}日 {}",
            local.month(),
            local.day(),
            model::weekday_cn(local.date())
        );
        p.text(
            Pos2::new(right, eyebrow_y),
            Align2::RIGHT_CENTER,
            date_txt,
            medium(11.5),
            pal.text_muted,
        );
        y += 28.0;

        // Greeting.
        let greet = model::greeting(now);
        p.text(
            Pos2::new(left, y + 15.0),
            Align2::LEFT_CENTER,
            greet,
            bold(23.0),
            pal.text,
        );
        y += 37.0;
        let summary = if counts.pending == 0 {
            "今天没有待办，享受此刻的从容。".to_string()
        } else if counts.overdue > 0 {
            format!("有 {} 件日程已超时，先处理最要紧的。", counts.overdue)
        } else {
            format!("今天有 {} 件待办在等你，一步一步来。", counts.pending)
        };
        let summary = ellipsize(&p, &summary, regular(12.0), right - left);
        p.text(
            Pos2::new(left, y + 8.0),
            Align2::LEFT_CENTER,
            summary,
            regular(12.0),
            pal.text_secondary,
        );
        y += 26.0;

        // Nearest-deadline hero timer.
        let hero_y = y + 10.0;
        let hero = Rect::from_min_size(Pos2::new(left, hero_y), Vec2::new(right - left, 198.0));
        self.draw_hero(ui, &p, hero, pal, counts, now);
        y = hero.bottom() + 22.0;

        // Section label.
        p.text(
            Pos2::new(left, y + 8.0),
            Align2::LEFT_CENTER,
            "日程视图",
            medium(11.5),
            pal.text_secondary,
        );
        y += 24.0;

        // Filter rows.
        let filters: [(Filter, &'static str, Icon, usize); 4] = [
            (Filter::Pending, "全部待办", Icon::List, counts.pending),
            (Filter::Soon, "即将到期", Icon::Clock, counts.soon),
            (Filter::Overdue, "已逾期", Icon::Flag, counts.overdue),
            (Filter::Completed, "已完成", Icon::CircleCheck, counts.completed),
        ];
        let row_left = layout.sidebar.left() + 8.0;
        let row_right = layout.sidebar.right() - 10.0;
        for (i, (filter, label, icon, count)) in filters.into_iter().enumerate() {
            let row_top = y + i as f32 * 44.0;
            let hit = Rect::from_min_max(
                Pos2::new(row_left, row_top),
                Pos2::new(row_right, row_top + 42.0),
            );
            let id = Id::new(("filter_row", i));
            let resp = ui.interact(hit, id, if allow { Sense::click() } else { Sense::hover() });
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let is_sel = self.filter == filter;
            let sel = ui.ctx().animate_bool_with_time(id.with("sel"), is_sel, 0.18);
            let hov = ui.ctx().animate_bool_with_time(
                id.with("hov"),
                resp.hovered() && allow && !is_sel,
                0.14,
            );
            if sel > 0.01 {
                p.rect_filled(hit, cr(11.0), fade(pal.accent_soft, sel));
                let bar_h = 20.0 * sel;
                let bar = Rect::from_min_size(
                    Pos2::new(layout.sidebar.left() + 1.5, row_top + 21.0 - bar_h * 0.5),
                    Vec2::new(3.0, bar_h.max(0.01)),
                );
                p.rect_filled(bar, cr(1.5), fade(pal.accent, sel));
            } else if hov > 0.01 {
                p.rect_filled(hit, cr(11.0), fade(pal.accent_soft, 0.55 * hov));
            }
            let active = sel.max(hov * 0.6);
            let icon_col = mix(pal.text_secondary, pal.accent_text, active);
            icons::paint(
                &p,
                icon,
                Rect::from_center_size(Pos2::new(left + 15.0, row_top + 21.0), Vec2::splat(18.0)),
                icon_col,
                1.85,
            );
            let txt_col = mix(pal.text, pal.accent_text, active);
            p.text(
                Pos2::new(left + 36.0, row_top + 20.5),
                Align2::LEFT_CENTER,
                label,
                medium(13.5),
                txt_col,
            );
            let count_str = count.to_string();
            let cw = text_width(&p, &count_str, medium(11.5)) + 16.0;
            let badge = Rect::from_min_size(
                Pos2::new(row_right - 11.0 - cw, row_top + 10.0),
                Vec2::new(cw, 22.0),
            );
            paint_pill(
                &p,
                badge,
                mix(pal.track, pal.accent, sel),
                &count_str,
                medium(11.5),
                mix(pal.text_secondary, pal.on_accent, sel),
            );
            if resp.clicked() && allow && !is_sel {
                self.set_filter(filter);
            }
        }

        // Primary CTA pinned to the bottom, PCL-style outlined button.
        let cta = Rect::from_min_size(
            Pos2::new(left, layout.sidebar.bottom() - 78.0),
            Vec2::new(right - left, 48.0),
        );
        self.draw_create_cta(ui, &p, cta, pal, allow);
        p.text(
            Pos2::new((left + right) * 0.5, layout.sidebar.bottom() - 16.0),
            Align2::CENTER_CENTER,
            "按 N 快速新建 · 数据仅保存在本机",
            regular(10.5),
            pal.text_muted,
        );
    }

    fn draw_create_cta(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        pal: &Palette,
        allow: bool,
    ) {
        let id = Id::new("create_schedule_cta");
        let resp = ui.interact(rect, id, if allow { Sense::click() } else { Sense::hover() });
        let resp = if allow {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        };
        let resp = if allow {
            hover_tip(resp, "新建一条日程（快捷键 N）", pal)
        } else {
            resp
        };
        let hov = ui
            .ctx()
            .animate_bool_with_time(id.with("hov"), resp.hovered() && allow, 0.16);
        let pressed = resp.is_pointer_button_down_on();
        if hov > 0.01 {
            paint_soft_shadow(
                p,
                rect,
                12.0,
                with_alpha(pal.accent, (52.0 * hov) as u8),
                5.0,
                16.0,
            );
        }
        let fill = if pressed {
            mix(mix(pal.sidebar, pal.accent_hover, hov), pal.accent_pressed, 0.5)
        } else {
            mix(pal.sidebar, pal.accent, hov)
        };
        let border = mix(pal.accent, pal.accent_hover, hov);
        let fg = mix(pal.accent_text, pal.on_accent, hov);
        p.rect_filled(rect, cr(12.0), fill);
        p.rect_stroke(rect, cr(12.0), Stroke::new(1.5_f32, border), StrokeKind::Inside);
        let f = medium(14.0);
        let label = "新建日程";
        let tw = text_width(p, label, f.clone());
        let gw = 18.0 + 7.0 + tw;
        let sx = rect.center().x - gw * 0.5;
        icons::paint(
            p,
            Icon::Plus,
            Rect::from_center_size(Pos2::new(sx + 9.0, rect.center().y - 0.5), Vec2::splat(17.0)),
            fg,
            2.0,
        );
        p.text(
            Pos2::new(sx + 25.0, rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            label,
            f,
            fg,
        );
        if resp.clicked() && allow {
            let time = ui.ctx().input(|i| i.time);
            self.open_editor(None, time);
        }
    }

    fn draw_hero(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        rect: Rect,
        pal: &Palette,
        counts: Counts,
        now: i64,
    ) {
        let radius = (pal.corner_radius - 1.0).clamp(9.0, 21.0);
        let col_a = pal.accent_soft;
        let col_b = mix(pal.accent_soft, pal.card, 0.50);
        paint_soft_shadow(p, rect, radius, fade(pal.shadow, 0.85), 5.0, 18.0);
        paint_rounded_h_stops(p, rect, radius, &[col_a, col_b]);
        p.rect_stroke(
            rect,
            cr(radius),
            Stroke::new(1.0_f32, with_alpha(pal.accent, 48)),
            StrokeKind::Inside,
        );

        // Quiet decorative rings, kept well inside the rounded outline.
        let clip = p.with_clip_rect(rect.shrink(2.0).intersect(p.clip_rect()));
        let rc = Pos2::new(rect.right() - 60.0, rect.top() + 47.0);
        clip.circle_stroke(rc, 42.0, Stroke::new(1.0_f32, with_alpha(pal.accent, 26)));
        clip.circle_stroke(rc, 28.0, Stroke::new(1.0_f32, with_alpha(pal.accent, 20)));
        clip.circle_filled(rc + Vec2::new(-5.0, 7.0), 4.5, with_alpha(pal.accent, 30));
        clip.circle_filled(rc + Vec2::new(18.0, -16.0), 2.5, with_alpha(pal.accent, 38));

        let Some(id) = counts.nearest else {
            let center_x = rect.center().x;
            clip.circle_filled(
                Pos2::new(center_x, rect.top() + 58.0),
                29.0,
                with_alpha(pal.card, 200),
            );
            icons::paint(
                p,
                Icon::Hourglass,
                Rect::from_center_size(Pos2::new(center_x, rect.top() + 58.0), Vec2::splat(25.0)),
                pal.accent_text,
                1.8,
            );
            p.text(
                Pos2::new(center_x, rect.top() + 108.0),
                Align2::CENTER_CENTER,
                "暂时没有待办",
                bold(16.0),
                pal.text,
            );
            p.text(
                Pos2::new(center_x, rect.top() + 134.0),
                Align2::CENTER_CENTER,
                "给自己留一点空白，",
                regular(12.0),
                pal.text_secondary,
            );
            p.text(
                Pos2::new(center_x, rect.top() + 152.0),
                Align2::CENTER_CENTER,
                "或写下一件期待的事。",
                regular(12.0),
                pal.text_secondary,
            );
            return;
        };
        let Some(s) = self.state.schedule(id).cloned() else {
            return;
        };
        let urgency = s.urgency(now);
        let (_soft, fg, label) = status_style(pal, urgency);
        let x = rect.left() + 20.0;
        let inner_w = rect.width() - 40.0;

        // Top row.
        icons::paint(
            p,
            Icon::Sparkles,
            Rect::from_center_size(Pos2::new(x + 7.0, rect.top() + 24.0), Vec2::splat(14.0)),
            pal.accent_text,
            1.55,
        );
        p.text(
            Pos2::new(x + 19.0, rect.top() + 24.0),
            Align2::LEFT_CENTER,
            "最近截止",
            medium(11.5),
            pal.accent_text,
        );
        let pill_f = medium(10.5);
        let pw = text_width(p, label, pill_f.clone()) + 18.0;
        let pill_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 18.0 - pw, rect.top() + 13.0),
            Vec2::new(pw, 22.0),
        );
        p.rect_filled(pill_rect, cr(11.0), pal.card);
        p.rect_stroke(
            pill_rect,
            cr(11.0),
            Stroke::new(1.0_f32, with_alpha(fg, 34)),
            StrokeKind::Inside,
        );
        p.text(pill_rect.center() - Vec2::new(0.0, 0.5), Align2::CENTER_CENTER, label, pill_f, fg);

        // Title and deadline.
        let title = ellipsize(p, &s.title, bold(17.0), inner_w);
        p.text(
            Pos2::new(x, rect.top() + 51.0),
            Align2::LEFT_CENTER,
            title,
            bold(17.0),
            pal.text,
        );
        icons::paint(
            p,
            Icon::Clock,
            Rect::from_center_size(Pos2::new(x + 7.0, rect.top() + 77.0), Vec2::splat(13.5)),
            pal.text_secondary,
            1.7,
        );
        let dl = ellipsize(
            p,
            &model::format_deadline(s.deadline, now),
            regular(12.0),
            inner_w - 20.0,
        );
        p.text(
            Pos2::new(x + 19.0, rect.top() + 77.0),
            Align2::LEFT_CENTER,
            dl,
            regular(12.0),
            pal.text_secondary,
        );

        // Four-column timer.
        let r = model::remaining_parts(s.deadline, now);
        let timer_col = if r.overdue { pal.danger } else { pal.accent_text };
        let cell_w = inner_w / 4.0;
        let vals = [
            format!("{:02}", r.days),
            format!("{:02}", r.hours),
            format!("{:02}", r.minutes),
            format!("{:02}", r.seconds),
        ];
        let units = ["天", "时", "分", "秒"];
        for i in 0..4 {
            let cx = x + cell_w * (i as f32 + 0.5);
            p.text(
                Pos2::new(cx, rect.top() + 110.0),
                Align2::CENTER_CENTER,
                &vals[i],
                mono_bold(24.0),
                timer_col,
            );
            p.text(
                Pos2::new(cx, rect.top() + 131.5),
                Align2::CENTER_CENTER,
                units[i],
                regular(10.5),
                pal.text_secondary,
            );
        }

        // Remaining-time progress.
        let total = (s.deadline - s.created_at).max(1) as f32;
        let raw = ((s.deadline - now) as f32 / total).clamp(0.0, 1.0);
        let frac = ui.ctx().animate_value_with_time(
            Id::new(("hero_frac", s.id)),
            raw,
            0.55 * self.state.theme.motion_scale(),
        );
        let track = Rect::from_min_size(Pos2::new(x, rect.top() + 152.0), Vec2::new(inner_w, 5.0));
        p.rect_filled(track, cr(2.5), with_alpha(pal.accent, 38));
        let fill_w = track.width() * frac;
        if fill_w > 0.5 {
            p.rect_filled(
                Rect::from_min_size(track.min, Vec2::new(fill_w.max(4.0), track.height())),
                cr(2.5),
                if r.overdue { pal.danger } else { pal.accent },
            );
        }
        let pct = ((1.0 - raw) * 100.0).round() as i32;
        p.text(
            Pos2::new(x, rect.top() + 173.0),
            Align2::LEFT_CENTER,
            format!("已走过 {}%", pct),
            regular(10.5),
            pal.text_secondary,
        );
        let rel = ellipsize(
            p,
            &model::relative_summary(s.deadline, now),
            regular(10.5),
            inner_w * 0.65,
        );
        p.text(
            Pos2::new(x + inner_w, rect.top() + 173.0),
            Align2::RIGHT_CENTER,
            rel,
            regular(10.5),
            pal.text_secondary,
        );
    }
}

// ===========================================================================
// 首页主内容：标题、排序切换、卡片列表、空状态
// ===========================================================================

impl ShiJianApp {
    fn home_header_text(&self) -> (String, String) {
        let now = self.now;
        let c = self.state.counts(now);
        let title = match self.filter {
            Filter::Pending => "全部待办",
            Filter::Soon => "即将到期",
            Filter::Overdue => "已逾期",
            Filter::Completed => "已完成",
        };
        let subtitle = match self.filter {
            Filter::Pending => {
                if c.pending == 0 {
                    "把重要的事写下来，时间会替你记住。".to_string()
                } else if let Some(s) = c.nearest.and_then(|id| self.state.schedule(id)) {
                    format!(
                        "共 {} 条待办 · 最近一项{}",
                        c.pending,
                        model::relative_summary(s.deadline, now)
                    )
                } else {
                    format!("共 {} 条待办", c.pending)
                }
            }
            Filter::Soon => {
                if c.soon == 0 {
                    "未来 24 小时没有到期日程，节奏刚刚好。".to_string()
                } else {
                    format!("24 小时内即将到期 · 共 {} 条", c.soon)
                }
            }
            Filter::Overdue => {
                if c.overdue == 0 {
                    "没有逾期日程，节奏刚刚好。".to_string()
                } else {
                    format!("共 {} 条已超时 · 先处理最要紧的那一件", c.overdue)
                }
            }
            Filter::Completed => {
                if c.completed == 0 {
                    "完成的事项，会安静地收在这里。".to_string()
                } else {
                    format!("已经完成 {} 条 · 每一步都算数", c.completed)
                }
            }
        };
        (title.to_string(), subtitle)
    }

    fn draw_home(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        layout: &Layout,
        time: f64,
        dt: f32,
        allow: bool,
        offset: f32,
    ) {
        let p = ui.painter().clone();
        let inner = layout.content_inner;
        let header_top = inner.top() + offset + 26.0;
        let (title, subtitle) = self.home_header_text();
        p.text(
            Pos2::new(inner.left(), header_top + 15.0),
            Align2::LEFT_CENTER,
            title,
            bold(26.0),
            pal.text,
        );
        let sub = ellipsize(&p, &subtitle, regular(12.5), inner.width() - 272.0);
        p.text(
            Pos2::new(inner.left(), header_top + 44.0),
            Align2::LEFT_CENTER,
            sub,
            regular(12.5),
            pal.text_secondary,
        );

        // Sort control on the right of the header.
        let sort_rect = Rect::from_min_size(
            Pos2::new(inner.right() - 254.0, header_top + 2.0),
            Vec2::new(254.0, 44.0),
        );
        self.draw_sort_control(ui, sort_rect, pal, allow, time);

        let list_top = inner.top() + offset + 92.0;
        let list_rect = Rect::from_min_max(
            Pos2::new(inner.left(), list_top),
            Pos2::new(inner.right(), layout.content.bottom() - 18.0),
        );
        // Computed after the sort control so a click takes effect this very frame.
        let ids = self.state.visible_ids(self.filter, self.now);
        if ids.is_empty() {
            self.draw_empty_state(ui, pal, list_rect, allow);
        } else {
            self.draw_schedule_list(ui, list_rect, &ids, pal, allow, time, dt);
        }
    }

    fn draw_sort_control(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        pal: &Palette,
        allow: bool,
        time: f64,
    ) {
        let p = ui.painter().clone();
        paint_surface(
            &p,
            rect,
            14.0,
            pal.card,
            pal.card_border,
            fade(pal.shadow, 0.72),
            4.0,
            14.0,
            1.0,
        );
        let seg_w = 95.0;
        let seg_h = 34.0;
        let seg_y = rect.center().y - seg_h * 0.5;
        let seg1 = Rect::from_min_size(Pos2::new(rect.left() + 5.0, seg_y), Vec2::new(seg_w, seg_h));
        let seg2 = Rect::from_min_size(
            Pos2::new(seg1.right() + 3.0, seg_y),
            Vec2::new(seg_w, seg_h),
        );
        let selected_idx = match self.state.sort_mode {
            SortMode::Date => 0,
            SortMode::Weight => 1,
        };
        let target_x = if selected_idx == 0 {
            seg1.left()
        } else {
            seg2.left()
        };
        let motion = self.state.theme.motion_scale();
        let pill_x = ui
            .ctx()
            .animate_value_with_time(Id::new("sort_pill_x"), target_x, 0.22 * motion);
        let pill = Rect::from_min_size(Pos2::new(pill_x, seg_y), Vec2::new(seg_w, seg_h));
        p.rect_filled(pill, cr(10.5), pal.accent_soft);

        let modes = [
            (SortMode::Date, "截止时间", Icon::Calendar),
            (SortMode::Weight, "权重", Icon::Sliders),
        ];
        for (i, (mode, label, icon)) in modes.into_iter().enumerate() {
            let seg = if i == 0 { seg1 } else { seg2 };
            let id = Id::new(("sort_seg", i));
            let resp = ui.interact(seg, id, if allow { Sense::click() } else { Sense::hover() });
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let is_sel = self.state.sort_mode == mode;
            let hov = ui
                .ctx()
                .animate_bool_with_time(id.with("hov"), resp.hovered() && allow && !is_sel, 0.13);
            if hov > 0.01 {
                p.rect_filled(seg, cr(10.5), fade(pal.accent_soft, 0.55 * hov));
            }
            let col = mix(pal.text_secondary, pal.accent_text, if is_sel { 1.0 } else { hov * 0.55 });
            let f = medium(12.5);
            let tw = text_width(&p, label, f.clone());
            let gw = 15.0 + 5.0 + tw;
            let sx = seg.center().x - gw * 0.5;
            icons::paint(
                &p,
                icon,
                Rect::from_center_size(Pos2::new(sx + 7.5, seg.center().y - 0.5), Vec2::splat(15.0)),
                col,
                1.75,
            );
            p.text(
                Pos2::new(sx + 20.0, seg.center().y - 0.5),
                Align2::LEFT_CENTER,
                label,
                f,
                col,
            );
            if resp.clicked() && allow {
                if is_sel {
                    self.state.toggle_sort_direction();
                } else {
                    self.state.set_sort_mode(mode);
                }
                self.mark_dirty(time);
            }
        }

        // Divider + direction toggle.
        let divider_x = seg2.right() + 7.0;
        p.line_segment(
            [
                Pos2::new(divider_x, seg_y + 9.0),
                Pos2::new(divider_x, seg_y + seg_h - 9.0),
            ],
            Stroke::new(1.0_f32, pal.divider),
        );
        let dir_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 22.5, rect.center().y),
            Vec2::splat(34.0),
        );
        let dir_id = Id::new("sort_direction");
        let dir_resp = ui.interact(
            dir_rect,
            dir_id,
            if allow { Sense::click() } else { Sense::hover() },
        );
        let dir_resp = if allow {
            dir_resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            dir_resp
        };
        let order_word = sort_order_word(self.state.sort_mode, self.state.sort_desc);
        let tip = format!("切换排序方向（当前：{order_word}）");
        let dir_resp = if allow {
            hover_tip(dir_resp, tip, pal)
        } else {
            dir_resp
        };
        let dh = ui
            .ctx()
            .animate_bool_with_time(dir_id.with("hov"), dir_resp.hovered() && allow, 0.13);
        if dh > 0.01 {
            p.rect_filled(dir_rect, cr(10.0), fade(pal.accent_soft, dh));
        }
        let dir_col = mix(pal.text_secondary, pal.accent_text, dh);
        let up = ui.ctx().animate_bool_with_time(
            Id::new("sort_arrow_up"),
            !self.state.sort_desc,
            0.18 * motion,
        );
        if up > 0.01 {
            icons::paint(
                &p,
                Icon::ArrowUp,
                Rect::from_center_size(
                    dir_rect.center() + Vec2::new(0.0, (1.0 - up) * 3.0 - 0.5),
                    Vec2::splat(16.0),
                ),
                fade(dir_col, up),
                2.0,
            );
        }
        if up < 0.99 {
            icons::paint(
                &p,
                Icon::ArrowDown,
                Rect::from_center_size(
                    dir_rect.center() + Vec2::new(0.0, -up * 3.0 - 0.5),
                    Vec2::splat(16.0),
                ),
                fade(dir_col, 1.0 - up),
                2.0,
            );
        }
        if dir_resp.clicked() && allow {
            self.state.toggle_sort_direction();
            self.mark_dirty(time);
        }
    }

    fn draw_schedule_list(
        &mut self,
        ui: &mut Ui,
        list_rect: Rect,
        ids: &[u64],
        pal: &Palette,
        allow: bool,
        time: f64,
        dt: f32,
    ) {
        let motion = self.state.theme.motion_scale();
        let motion_amt = self.state.theme.motion_amount();
        let keep: HashSet<u64> = ids.iter().copied().collect();
        self.card_y.retain(|id, _| keep.contains(id));
        self.card_born.retain(|id, _| keep.contains(id));
        let reset_scroll = self.scroll_to_top;
        self.scroll_to_top = false;
        let scrolling = self.editor.is_none();

        let mut area = ScrollArea::vertical()
            .id_salt("home_list_scroll")
            .auto_shrink([false, false])
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
            .enable_scrolling(scrolling)
            .drag_to_scroll(false)
            .animated(false);
        if reset_scroll {
            area = area.vertical_scroll_offset(0.0);
        }

        // ScrollArea lays itself out from its parent Ui's cursor, so give it a
        // dedicated child Ui anchored exactly at the list rectangle (otherwise
        // the cards would start at the top-left of the whole content region and
        // cover the page header).
        let mut list_ui =
            ui.new_child(UiBuilder::new().id_salt("home_list_area").max_rect(list_rect));
        list_ui.set_clip_rect(list_rect.intersect(list_ui.clip_rect()));
        let action = area
            .show_viewport(&mut list_ui, |ui, _viewport| {
                let width = ui.available_width();
                let step = CARD_H + CARD_GAP;
                let total_h = ids.len() as f32 * step - CARD_GAP + 8.0;
                let (content_rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, total_h), Sense::hover());

                let mut chosen: Option<CardAction> = None;
                let mut any_motion = false;
                for (idx, id) in ids.iter().enumerate() {
                    let Some(sched) = self.state.schedule(*id).cloned() else {
                        continue;
                    };
                    let target_y = idx as f32 * step;
                    let first = !self.card_y.contains_key(id);
                    if first {
                        self.card_y
                            .insert(*id, target_y + 20.0 * motion_amt);
                        self.card_born.insert(*id, time);
                    }
                    let cur = self.card_y.get(id).copied().unwrap_or(target_y);
                    let factor = 1.0 - (-dt * 11.5 / motion.max(0.45)).exp();
                    let mut new_y = cur + (target_y - cur) * factor;
                    if (new_y - target_y).abs() < 0.15 {
                        new_y = target_y;
                    }
                    if (new_y - target_y).abs() > 0.05 {
                        any_motion = true;
                    }
                    self.card_y.insert(*id, new_y);
                    let born = self.card_born.get(id).copied().unwrap_or(time);
                    let age = ((time - born) as f32 / (0.32 * motion).max(0.10)).clamp(0.0, 1.0);
                    let appear = ease_out_cubic(age);
                    if appear < 0.999 {
                        any_motion = true;
                    }
                    let rect = Rect::from_min_size(
                        Pos2::new(content_rect.left(), content_rect.top() + new_y),
                        Vec2::new(width, CARD_H),
                    );
                    let card_action = self.draw_schedule_card(
                        ui, rect, &sched, pal, allow, time, appear, motion,
                    );
                    if chosen.is_none() {
                        chosen = card_action;
                    }
                }
                self.animating |= any_motion;
                chosen
            })
            .inner;

        if let Some(action) = action {
            self.handle_card_action(action, time);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_schedule_card(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        sched: &Schedule,
        pal: &Palette,
        allow: bool,
        time: f64,
        appear: f32,
        motion: f32,
    ) -> Option<CardAction> {
        let mut cp = ui.painter().clone();
        cp.multiply_opacity(appear);
        let now = self.now;
        let urgency = sched.urgency(now);
        let ctx = ui.ctx().clone();

        // Whole-card click opens the editor; small controls registered below win
        // the hit test when the pointer is over them.
        let card_id = Id::new(("card", sched.id));
        let base = ui.interact(
            rect,
            card_id,
            if allow { Sense::click() } else { Sense::hover() },
        );
        let base = if allow {
            base.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            base
        };
        let hovered = base.hovered() && allow;
        let hover = ctx.animate_bool_with_time(card_id.with("hover"), hovered, 0.16 * motion);
        let mut result = if base.clicked() && allow {
            Some(CardAction::Edit(sched.id))
        } else {
            None
        };

        // Card surface.
        let radius = (pal.corner_radius - 2.0).clamp(8.0, 20.0);
        let fill = mix(pal.card, pal.card_hover, hover);
        let border = mix(pal.card_border, pal.accent, 0.48 * hover);
        let shadow_alpha = ((pal.shadow.a() as f32) * (0.58 + 0.58 * hover)).min(255.0) as u8;
        let shadow_col = Color32::from_rgba_unmultiplied(
            pal.shadow.r(),
            pal.shadow.g(),
            pal.shadow.b(),
            shadow_alpha,
        );
        paint_soft_shadow(
            &cp,
            rect,
            radius,
            shadow_col,
            4.0 + 3.0 * hover,
            13.0 + 8.0 * hover,
        );
        cp.rect_filled(rect, cr(radius), fill);
        cp.rect_stroke(
            rect,
            cr(radius),
            Stroke::new(1.0 + 0.25 * hover, border),
            StrokeKind::Inside,
        );
        // Tiny accent bar on hover for a hint of life.
        if hover > 0.01 {
            let bar = Rect::from_min_size(
                Pos2::new(rect.left() + 0.8, rect.center().y - 16.0 - 4.0 * hover),
                Vec2::new(3.0, 32.0 + 8.0 * hover),
            );
            cp.rect_filled(bar, cr(1.5), fade(pal.accent, 0.85 * hover));
        }

        let (soft, status_fg, status_label) = status_style(pal, urgency);
        let status_col = match urgency {
            Urgency::Completed => pal.success,
            Urgency::Overdue => pal.danger,
            Urgency::Soon => pal.warning,
            Urgency::Upcoming => pal.accent,
        };
        let status_text_col = match urgency {
            Urgency::Upcoming => pal.accent_text,
            Urgency::Overdue => pal.danger,
            Urgency::Soon => pal.warning,
            Urgency::Completed => pal.success,
        };

        // ---- Urgency ring ---------------------------------------------------
        let ring_center = Pos2::new(rect.left() + 22.0 + 27.0, rect.top() + 62.0);
        let track_col = mix(fill, status_col, 0.17);
        cp.circle_stroke(ring_center, 27.0, Stroke::new(5.0_f32, track_col));
        let total = (sched.deadline - sched.created_at).max(1) as f32;
        let raw_frac = if sched.is_completed() {
            1.0
        } else {
            (((sched.deadline - now) as f32) / total).clamp(0.0, 1.0)
        };
        let frac = ctx.animate_value_with_time(card_id.with("ring"), raw_frac, 0.55 * motion);
        if frac > 0.004 {
            let sweep = frac * std::f32::consts::TAU;
            let start = -std::f32::consts::FRAC_PI_2;
            let steps = ((sweep * 28.0).ceil() as usize).max(8);
            let mut pts = Vec::with_capacity(steps + 1);
            for k in 0..=steps {
                let a = start + sweep * (k as f32 / steps as f32);
                pts.push(ring_center + Vec2::new(a.cos(), a.sin()) * 27.0);
            }
            cp.add(Shape::line(pts, Stroke::new(5.0_f32, status_col)));
            let p0 = ring_center + Vec2::new(start.cos(), start.sin()) * 27.0;
            let p1 = ring_center + Vec2::new((start + sweep).cos(), (start + sweep).sin()) * 27.0;
            cp.circle_filled(p0, 2.5, status_col);
            cp.circle_filled(p1, 2.5, status_col);
        }
        let ring_text = if sched.is_completed() {
            "完成".to_string()
        } else {
            model::ring_label(sched.deadline, now)
        };
        cp.text(
            ring_center - Vec2::new(0.0, 0.5),
            Align2::CENTER_CENTER,
            ring_text,
            bold(12.5),
            mix(status_text_col, pal.text, 0.10),
        );

        // ---- Middle column --------------------------------------------------
        let mid_x = rect.left() + 22.0 + 54.0 + 18.0;
        let rg_right = rect.right() - 22.0;
        let rg_left = rg_right - RIGHT_GROUP_W;
        let mid_right = rg_left - 16.0;
        let mid_w = (mid_right - mid_x).max(120.0);

        let pill_f = medium(10.5);
        let pill_w = text_width(&cp, status_label, pill_f.clone()) + 18.0;
        let title_f = bold(17.0);
        let title = ellipsize(&cp, &sched.title, title_f.clone(), (mid_w - pill_w - 10.0).max(40.0));
        let title_w = text_width(&cp, &title, title_f.clone());
        cp.text(
            Pos2::new(mid_x, rect.top() + 30.0),
            Align2::LEFT_CENTER,
            &title,
            title_f,
            pal.text,
        );
        let pill_rect = Rect::from_min_size(
            Pos2::new(mid_x + title_w + 9.0, rect.top() + 19.0),
            Vec2::new(pill_w, 22.0),
        );
        if pill_rect.right() <= mid_right + 1.0 {
            paint_pill(&cp, pill_rect, soft, status_label, pill_f, status_fg);
        }

        if !sched.note.trim().is_empty() {
            let note = ellipsize(&cp, sched.note.trim(), regular(12.0), mid_w);
            cp.text(
                Pos2::new(mid_x, rect.top() + 54.0),
                Align2::LEFT_CENTER,
                note,
                regular(12.0),
                pal.text_secondary,
            );
        }
        let deadline_text = if sched.is_completed() {
            model::format_completed(sched.completed_at.unwrap_or(sched.deadline))
        } else {
            model::format_deadline(sched.deadline, now)
        };
        let deadline_icon = if sched.is_completed() {
            Icon::CircleCheck
        } else {
            Icon::Clock
        };
        icons::paint(
            &cp,
            deadline_icon,
            Rect::from_center_size(Pos2::new(mid_x + 7.0, rect.top() + 80.0), Vec2::splat(14.0)),
            pal.text_muted,
            1.7,
        );
        let deadline_text = ellipsize(&cp, &deadline_text, regular(12.0), mid_w - 21.0);
        cp.text(
            Pos2::new(mid_x + 20.0, rect.top() + 80.0),
            Align2::LEFT_CENTER,
            deadline_text,
            regular(12.0),
            pal.text_secondary,
        );

        // ---- Right column: countdown + weight + actions ----------------------
        if sched.is_completed() {
            let label = model::format_completed(sched.completed_at.unwrap_or(sched.deadline));
            let label = ellipsize(&cp, &label, medium(10.5), RIGHT_GROUP_W);
            cp.text(
                Pos2::new(rg_right, rect.top() + 21.0),
                Align2::RIGHT_CENTER,
                label,
                medium(10.5),
                pal.text_muted,
            );
            cp.text(
                Pos2::new(rg_right, rect.top() + 46.0),
                Align2::RIGHT_CENTER,
                "已完成",
                bold(19.0),
                pal.success,
            );
        } else {
            let r = model::remaining_parts(sched.deadline, now);
            let (label, label_col) = if r.overdue {
                ("已超时", pal.danger)
            } else if matches!(urgency, Urgency::Soon) {
                ("距离截止", pal.warning)
            } else {
                ("距离截止", pal.text_muted)
            };
            cp.text(
                Pos2::new(rg_right, rect.top() + 21.0),
                Align2::RIGHT_CENTER,
                label,
                medium(10.5),
                label_col,
            );
            let value = compact_countdown_from_parts(&r);
            let size = if r.days >= 100 {
                15.5
            } else if r.days >= 10 {
                18.5
            } else {
                21.0
            };
            cp.text(
                Pos2::new(rg_right, rect.top() + 46.0),
                Align2::RIGHT_CENTER,
                value,
                mono_bold(size),
                status_text_col,
            );
        }

        // Weight stepper: [−] [权重 n] [+]
        let cy = rect.top() + 96.0;
        let minus_rect = Rect::from_center_size(Pos2::new(rg_left + 13.0, cy), Vec2::splat(26.0));
        let pill_w = 68.0;
        let weight_pill = Rect::from_min_size(Pos2::new(rg_left + 28.0, cy - 14.0), Vec2::new(pill_w, 28.0));
        let plus_rect = Rect::from_center_size(Pos2::new(rg_left + 28.0 + pill_w + 2.0 + 13.0, cy), Vec2::splat(26.0));

        let minus_resp = ui.interact(
            minus_rect,
            Id::new(("weight_minus", sched.id)),
            if allow { Sense::click() } else { Sense::hover() },
        );
        let minus_resp = if allow {
            minus_resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            minus_resp
        };
        let can_minus = sched.weight > 1;
        let minus_resp = if allow && can_minus {
            hover_tip(minus_resp, "降低权重", pal)
        } else {
            minus_resp
        };
        let mh = ctx.animate_bool_with_time(
            Id::new(("weight_minus", sched.id)).with("hov"),
            minus_resp.hovered() && allow && can_minus,
            0.12,
        );
        if mh > 0.01 {
            cp.rect_filled(minus_rect, cr(8.0), fade(pal.accent_soft, mh));
        }
        let mcol = mix(
            mix(pal.text_secondary, pal.accent_text, mh),
            pal.text_muted,
            if can_minus { 0.0 } else { 0.55 },
        );
        icons::paint(
            &cp,
            Icon::Minus,
            Rect::from_center_size(minus_rect.center() - Vec2::new(0.0, 0.5), Vec2::splat(14.0)),
            mcol,
            2.0,
        );
        if minus_resp.clicked() && allow && can_minus && result.is_none() {
            result = Some(CardAction::Weight(sched.id, -1));
        }

        // Weight pill.
        cp.rect_filled(weight_pill, cr(9.0), mix(fill, pal.accent_soft, 0.70));
        cp.rect_stroke(
            weight_pill,
            cr(9.0),
            Stroke::new(1.0_f32, with_alpha(pal.accent, 40)),
            StrokeKind::Inside,
        );
        cp.text(
            Pos2::new(weight_pill.left() + 9.0, cy - 0.5),
            Align2::LEFT_CENTER,
            "权重",
            regular(10.5),
            pal.text_secondary,
        );
        cp.text(
            Pos2::new(weight_pill.right() - 10.0, cy - 0.5),
            Align2::RIGHT_CENTER,
            format!("{:02}", sched.weight),
            mono_bold(13.5),
            pal.accent_text,
        );
        let wp_resp = ui.interact(
            weight_pill,
            Id::new(("weight_pill", sched.id)),
            Sense::hover(),
        );
        let _ = hover_tip(
            wp_resp,
            format!("权重 {} / 10 · {}", sched.weight, model::weight_label(sched.weight)),
            pal,
        );

        let plus_resp = ui.interact(
            plus_rect,
            Id::new(("weight_plus", sched.id)),
            if allow { Sense::click() } else { Sense::hover() },
        );
        let plus_resp = if allow {
            plus_resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            plus_resp
        };
        let can_plus = sched.weight < 10;
        let plus_resp = if allow && can_plus {
            hover_tip(plus_resp, "提高权重", pal)
        } else {
            plus_resp
        };
        let ph = ctx.animate_bool_with_time(
            Id::new(("weight_plus", sched.id)).with("hov"),
            plus_resp.hovered() && allow && can_plus,
            0.12,
        );
        if ph > 0.01 {
            cp.rect_filled(plus_rect, cr(8.0), fade(pal.accent_soft, ph));
        }
        let pcol = mix(
            mix(pal.text_secondary, pal.accent_text, ph),
            pal.text_muted,
            if can_plus { 0.0 } else { 0.55 },
        );
        icons::paint(
            &cp,
            Icon::Plus,
            Rect::from_center_size(plus_rect.center() - Vec2::new(0.0, 0.5), Vec2::splat(14.0)),
            pcol,
            2.0,
        );
        if plus_resp.clicked() && allow && can_plus && result.is_none() {
            result = Some(CardAction::Weight(sched.id, 1));
        }

        // Action icons: edit / complete-or-restore / delete.
        let actions_start = rg_right - 92.0;
        let action_defs = [
            (
                0usize,
                Icon::Pencil,
                "编辑日程",
                pal.accent_soft,
                pal.accent_text,
                CardAction::Edit(sched.id),
            ),
            (
                1usize,
                if sched.is_completed() {
                    Icon::Undo
                } else {
                    Icon::Check
                },
                if sched.is_completed() {
                    "恢复为待办"
                } else {
                    "标记为已完成"
                },
                pal.success_soft,
                pal.success,
                CardAction::Complete(sched.id),
            ),
            (
                2usize,
                Icon::Trash,
                "删除日程",
                pal.danger_soft,
                pal.danger,
                CardAction::Delete(sched.id),
            ),
        ];
        for (slot, icon, tip, hover_bg, hover_fg, action) in action_defs {
            let center = Pos2::new(actions_start + 14.0 + slot as f32 * 32.0, cy);
            let ar = Rect::from_center_size(center, Vec2::splat(28.0));
            let aid = Id::new(("card_action", sched.id, slot));
            let ar_resp = ui.interact(ar, aid, if allow { Sense::click() } else { Sense::hover() });
            let ar_resp = if allow {
                ar_resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                ar_resp
            };
            let ar_resp = if allow {
                hover_tip(ar_resp, tip, pal)
            } else {
                ar_resp
            };
            let ah = ctx.animate_bool_with_time(aid.with("hov"), ar_resp.hovered() && allow, 0.12);
            if ah > 0.01 {
                cp.rect_filled(ar, cr(8.0), fade(hover_bg, ah));
            }
            let acol = mix(pal.text_muted, hover_fg, ah.max(0.0));
            icons::paint(
                &cp,
                icon,
                Rect::from_center_size(center - Vec2::new(0.0, 0.5), Vec2::splat(16.0)),
                acol,
                1.8,
            );
            if ar_resp.clicked() && allow && result.is_none() {
                result = Some(action);
            }
        }

        // Keep `time` referenced (reserved for future pulse effects).
        let _ = time;
        result
    }

    fn draw_empty_state(&mut self, ui: &mut Ui, pal: &Palette, rect: Rect, allow: bool) {
        let p = ui.painter().clone();
        let (title, sub, button, icon, act_filter, act_new) = match self.filter {
            Filter::Pending => (
                "日程表空空的",
                "把下一件期待的事，写进时间里吧。",
                "新建第一条日程",
                Icon::Plus,
                None,
                true,
            ),
            Filter::Soon => (
                "未来 24 小时很从容",
                "暂时没有即将到期的日程，可以看看更远的安排。",
                "查看全部待办",
                Icon::List,
                Some(Filter::Pending),
                false,
            ),
            Filter::Overdue => (
                "没有逾期日程",
                "节奏刚刚好，继续保持这份从容。",
                "查看全部待办",
                Icon::List,
                Some(Filter::Pending),
                false,
            ),
            Filter::Completed => (
                "还没有已完成的事项",
                "完成一条日程后，它会安静地收在这里。",
                "查看全部待办",
                Icon::List,
                Some(Filter::Pending),
                false,
            ),
        };
        let total_h = 312.0;
        let top = (rect.center().y - total_h * 0.5).max(rect.top() + 4.0);
        let cx = rect.center().x;
        icons::paint_empty_illustration(
            &p,
            Rect::from_min_size(Pos2::new(cx - 120.0, top), Vec2::new(240.0, 150.0)),
            pal.accent,
            pal.text_muted,
            pal.card_hover,
        );
        p.text(
            Pos2::new(cx, top + 182.0),
            Align2::CENTER_CENTER,
            title,
            bold(20.0),
            pal.text,
        );
        let sub = ellipsize(&p, sub, regular(12.5), rect.width().min(480.0));
        p.text(
            Pos2::new(cx, top + 210.0),
            Align2::CENTER_CENTER,
            sub,
            regular(12.5),
            pal.text_secondary,
        );
        let bw = 178.0;
        let btn = Rect::from_center_size(Pos2::new(cx, top + 262.0), Vec2::new(bw, 42.0));
        let id = Id::new("empty_state_btn");
        let resp = ui.interact(btn, id, if allow { Sense::click() } else { Sense::hover() });
        let resp = if allow {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        };
        let hov = ui
            .ctx()
            .animate_bool_with_time(id.with("hov"), resp.hovered() && allow, 0.15);
        if hov > 0.01 {
            paint_soft_shadow(
                &p,
                btn,
                11.0,
                with_alpha(pal.accent, (58.0 * hov) as u8),
                4.0,
                14.0,
            );
        }
        let fill = mix(pal.accent, pal.accent_hover, hov);
        p.rect_filled(btn, cr(11.0), fill);
        let f = medium(13.5);
        let tw = text_width(&p, button, f.clone());
        let gw = 16.0 + 7.0 + tw;
        let sx = btn.center().x - gw * 0.5;
        icons::paint(
            &p,
            icon,
            Rect::from_center_size(Pos2::new(sx + 8.0, btn.center().y - 0.5), Vec2::splat(16.0)),
            pal.on_accent,
            1.9,
        );
        p.text(
            Pos2::new(sx + 23.0, btn.center().y - 0.5),
            Align2::LEFT_CENTER,
            button,
            f,
            pal.on_accent,
        );
        if resp.clicked() && allow {
            let time = ui.ctx().input(|i| i.time);
            if act_new {
                self.open_editor(None, time);
            } else if let Some(f) = act_filter {
                self.set_filter(f);
            }
        }
    }
}

// ===========================================================================
// 小型纯函数
// ===========================================================================

fn status_style(pal: &Palette, urgency: Urgency) -> (Color32, Color32, &'static str) {
    match urgency {
        Urgency::Completed => (pal.success_soft, pal.success, "已完成"),
        Urgency::Overdue => (pal.danger_soft, pal.danger, "已逾期"),
        Urgency::Soon => (pal.warning_soft, pal.warning, "即将截止"),
        Urgency::Upcoming => (pal.accent_soft, pal.accent_text, "进行中"),
    }
}

fn compact_countdown_from_parts(r: &model::Remaining) -> String {
    if r.days > 0 {
        format!(
            "{:02}天 {:02}:{:02}:{:02}",
            r.days, r.hours, r.minutes, r.seconds
        )
    } else {
        format!("{:02}:{:02}:{:02}", r.hours, r.minutes, r.seconds)
    }
}

fn sort_order_word(mode: SortMode, desc: bool) -> &'static str {
    match (mode, desc) {
        (SortMode::Date, false) => "由近到远",
        (SortMode::Date, true) => "由远到近",
        (SortMode::Weight, true) => "由高到低",
        (SortMode::Weight, false) => "由低到高",
    }
}

fn hover_tip(resp: Response, text: impl Into<String>, pal: &Palette) -> Response {
    let text = text.into();
    let color = pal.tooltip_text;
    resp.on_hover_ui(move |ui| {
        ui.style_mut().visuals.override_text_color = Some(color);
        ui.label(RichText::new(text).font(regular(12.0)).color(color));
    })
}

// ===========================================================================
// 主题工坊
// ===========================================================================

const THEME_CARD1_H: f32 = 318.0;
const THEME_CARD2_H: f32 = 210.0;
const THEME_CARD3_H: f32 = 282.0;

impl ShiJianApp {
    fn apply_preset(&mut self, id: &str, time: f64) {
        let keep_strength = self.state.theme.background_strength;
        let keep_radius = self.state.theme.corner_radius;
        let keep_motion = self.state.theme.motion;
        let mut next = ThemeSettings::from_preset(id);
        next.background_strength = keep_strength;
        next.corner_radius = keep_radius;
        next.motion = keep_motion;
        next.clamp_theme();
        self.state.theme = next;
        self.mark_dirty(time);
        self.animating = true;
    }

    fn reset_theme(&mut self, time: f64) {
        self.state.theme = ThemeSettings::default();
        self.mark_dirty(time);
        self.animating = true;
        self.push_toast(
            time,
            "已恢复默认主题「晴空蓝」。",
            Icon::Reset,
            ToastTone::Info,
            None,
        );
    }

    fn draw_sidebar_theme(&mut self, ui: &mut Ui, pal: &Palette, layout: &Layout, allow: bool) {
        let p = ui.painter().clone();
        let left = layout.sidebar.left() + 28.0;
        let right = layout.sidebar.right() - 26.0;
        let top = layout.sidebar.top();
        let now = ui.ctx().input(|i| i.time);

        // Eyebrow.
        icons::paint(
            &p,
            Icon::Palette,
            Rect::from_center_size(Pos2::new(left + 7.0, top + 28.0), Vec2::splat(15.0)),
            pal.accent_text,
            1.6,
        );
        p.text(
            Pos2::new(left + 20.0, top + 28.0),
            Align2::LEFT_CENTER,
            "主题工坊",
            medium(11.5),
            pal.text_secondary,
        );
        p.text(
            Pos2::new(right, top + 28.0),
            Align2::RIGHT_CENTER,
            "实时预览",
            medium(11.5),
            pal.text_muted,
        );

        // Heading.
        p.text(
            Pos2::new(left, top + 59.0),
            Align2::LEFT_CENTER,
            "让时笺，长成",
            bold(22.0),
            pal.text,
        );
        p.text(
            Pos2::new(left, top + 89.0),
            Align2::LEFT_CENTER,
            "你喜欢的样子。",
            bold(22.0),
            pal.text,
        );
        let sub = ellipsize(
            &p,
            "所有修改即时生效，并自动保存在本机。",
            regular(12.0),
            right - left,
        );
        p.text(
            Pos2::new(left, top + 118.0),
            Align2::LEFT_CENTER,
            sub,
            regular(12.0),
            pal.text_secondary,
        );

        // Live mini window preview.
        let preview = Rect::from_min_size(Pos2::new(left, top + 144.0), Vec2::new(right - left, 234.0));
        self.draw_theme_preview(&p, preview, pal);

        // Current theme summary.
        let info_y = preview.bottom() + 26.0;
        let t = &self.state.theme;
        let preset = theme::preset(&t.preset);
        p.circle_filled(Pos2::new(left + 6.0, info_y), 6.0, pal.accent);
        p.circle_stroke(
            Pos2::new(left + 6.0, info_y),
            10.0,
            Stroke::new(1.0_f32, with_alpha(pal.accent, 56)),
        );
        let name = if t.accent_override.is_some() {
            format!("{} · 自定义", preset.name)
        } else {
            preset.name.to_string()
        };
        p.text(
            Pos2::new(left + 22.0, info_y),
            Align2::LEFT_CENTER,
            ellipsize(&p, &name, bold(16.5), right - left - 88.0),
            bold(16.5),
            pal.text,
        );
        let dark = t.effective_dark();
        let mode_label = if dark { "深色" } else { "浅色" };
        let badge_f = medium(10.5);
        let bw = text_width(&p, mode_label, badge_f.clone()) + 34.0;
        let badge = Rect::from_min_size(Pos2::new(right - bw, info_y - 12.0), Vec2::new(bw, 24.0));
        p.rect_filled(badge, cr(12.0), pal.card);
        p.rect_stroke(badge, cr(12.0), Stroke::new(1.0_f32, pal.card_border), StrokeKind::Inside);
        icons::paint(
            &p,
            if dark { Icon::Moon } else { Icon::Sun },
            Rect::from_center_size(Pos2::new(badge.left() + 13.0, badge.center().y - 0.5), Vec2::splat(13.0)),
            pal.accent_text,
            1.6,
        );
        p.text(
            Pos2::new(badge.left() + 23.0, badge.center().y - 0.5),
            Align2::LEFT_CENTER,
            mode_label,
            badge_f,
            pal.text_secondary,
        );

        let hex = theme::accent_hex(t.effective_accent());
        p.text(
            Pos2::new(left, info_y + 27.0),
            Align2::LEFT_CENTER,
            hex,
            mono_bold(11.0),
            pal.text_secondary,
        );
        let detail = format!(
            "圆角 {:.0} px · {}动效",
            t.corner_radius,
            motion_label(t.motion)
        );
        p.text(
            Pos2::new(right, info_y + 27.0),
            Align2::RIGHT_CENTER,
            detail,
            regular(10.5),
            pal.text_muted,
        );

        // Reset button (PCL-style outlined).
        let btn = Rect::from_min_size(
            Pos2::new(left, layout.sidebar.bottom() - 78.0),
            Vec2::new(right - left, 42.0),
        );
        let id = Id::new("theme_reset_btn");
        let resp = ui.interact(btn, id, if allow { Sense::click() } else { Sense::hover() });
        let resp = if allow {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        };
        let hov = ui
            .ctx()
            .animate_bool_with_time(id.with("hov"), resp.hovered() && allow, 0.15);
        if hov > 0.01 {
            p.rect_filled(btn, cr(11.0), fade(pal.accent_soft, hov));
        }
        p.rect_stroke(
            btn,
            cr(11.0),
            Stroke::new(1.3_f32, mix(pal.card_border, pal.accent, 0.35 + 0.55 * hov)),
            StrokeKind::Inside,
        );
        let f = medium(12.5);
        let label = "恢复默认主题";
        let tw = text_width(&p, label, f.clone());
        let gw = 15.0 + 6.0 + tw;
        let sx = btn.center().x - gw * 0.5;
        icons::paint(
            &p,
            Icon::Reset,
            Rect::from_center_size(Pos2::new(sx + 7.5, btn.center().y - 0.5), Vec2::splat(15.0)),
            mix(pal.text_secondary, pal.accent_text, hov),
            1.75,
        );
        p.text(
            Pos2::new(sx + 21.0, btn.center().y - 0.5),
            Align2::LEFT_CENTER,
            label,
            f,
            mix(pal.text_secondary, pal.accent_text, hov),
        );
        if resp.clicked() && allow {
            self.reset_theme(now);
        }
        p.text(
            Pos2::new((left + right) * 0.5, layout.sidebar.bottom() - 20.0),
            Align2::CENTER_CENTER,
            "切换时颜色会平滑过渡，不会生硬跳变。",
            regular(10.5),
            pal.text_muted,
        );
    }

    /// A miniature, live version of the app drawn entirely with the current
    /// (already interpolated) palette.
    fn draw_theme_preview(&self, p: &egui::Painter, rect: Rect, pal: &Palette) {
        let rad = 16.0;
        paint_soft_shadow(p, rect, rad, fade(pal.shadow, 0.95), 6.0, 22.0);
        p.rect_filled(rect, cr(rad), pal.card);
        p.rect_stroke(rect, cr(rad), Stroke::new(1.0_f32, pal.card_border), StrokeKind::Inside);

        let m = rect.shrink(14.0);
        let mr = 12.0;
        let top_h = 28.0;
        // Base content gradient (rounded bottom-right corner handled by our helper).
        paint_rounded_h_stops(p, m, mr, &[pal.bg_left, pal.bg_right]);
        let top = Rect::from_min_size(m.min, Vec2::new(m.width(), top_h));
        let side_w = 68.0;
        let side = Rect::from_min_max(
            Pos2::new(m.left(), m.top() + top_h),
            Pos2::new(m.left() + side_w, m.bottom()),
        );
        // Sidebar (rounded at the window's bottom-left).
        p.rect_filled(
            side,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 10,
                se: 0,
            },
            pal.sidebar,
        );
        p.line_segment(
            [Pos2::new(side.right(), side.top()), Pos2::new(side.right(), m.bottom() - 6.0)],
            Stroke::new(1.0_f32, pal.divider),
        );
        // Mini topbar.
        {
            let tp = p.with_clip_rect(top.intersect(p.clip_rect()));
            let ext = Rect::from_min_max(top.min, Pos2::new(top.right(), top.bottom() + mr + 2.0));
            paint_rounded_h_stops(
                &tp,
                ext,
                mr,
                &[
                    pal.topbar_left,
                    mix(mix(pal.topbar_left, pal.topbar_right, 0.55), Color32::WHITE, 0.07),
                    pal.topbar_right,
                ],
            );
        }
        icons::paint_app_mark(
            p,
            Rect::from_center_size(Pos2::new(top.left() + 14.0, top.center().y - 0.5), Vec2::splat(14.0)),
            pal.topbar_text,
        );
        p.text(
            Pos2::new(top.left() + 25.0, top.center().y - 0.5),
            Align2::LEFT_CENTER,
            "时笺",
            bold(9.0),
            pal.topbar_text,
        );
        // Mini nav pill.
        let pill = Rect::from_min_size(
            Pos2::new(top.center().x - 18.0, top.center().y - 8.0),
            Vec2::new(36.0, 16.0),
        );
        let mini_pill = if pal.dark {
            mix(pal.sidebar, pal.card, 0.55)
        } else {
            Color32::from_rgb(250, 253, 255)
        };
        let mini_pill_ink = if pal.dark { pal.accent_text } else { pal.accent };
        p.rect_filled(pill, cr(8.0), mini_pill);
        p.circle_filled(Pos2::new(pill.center().x - 6.0, pill.center().y), 2.2, mini_pill_ink);
        p.rect_filled(
            Rect::from_min_size(Pos2::new(pill.center().x - 1.0, pill.center().y - 2.0), Vec2::new(13.0, 4.0)),
            cr(2.0),
            mini_pill_ink,
        );
        // Tiny window controls.
        for i in 0..3 {
            p.circle_filled(
                Pos2::new(top.right() - 11.0 - i as f32 * 8.0, top.center().y),
                1.4,
                with_alpha(pal.topbar_text, 170),
            );
        }

        // Sidebar hint content.
        let sx = side.left() + 10.0;
        let sw = side.width() - 20.0;
        p.rect_filled(
            Rect::from_min_size(Pos2::new(sx, side.top() + 12.0), Vec2::new(32.0, 5.0)),
            cr(2.5),
            pal.text,
        );
        p.rect_filled(
            Rect::from_min_size(Pos2::new(sx, side.top() + 22.0), Vec2::new(44.0, 3.5)),
            cr(1.75),
            with_alpha(pal.text_secondary, 120),
        );
        // Mini hero.
        let hero = Rect::from_min_size(Pos2::new(sx, side.top() + 34.0), Vec2::new(sw, 58.0));
        paint_rounded_h_stops(p, hero, 7.0, &[pal.accent_soft, mix(pal.accent_soft, pal.card, 0.5)]);
        p.circle_filled(Pos2::new(hero.left() + 10.0, hero.top() + 11.0), 2.5, pal.accent);
        p.rect_filled(
            Rect::from_min_size(Pos2::new(hero.left() + 16.0, hero.top() + 8.5), Vec2::new(22.0, 4.0)),
            cr(2.0),
            pal.accent_text,
        );
        p.text(
            Pos2::new(hero.center().x, hero.top() + 29.0),
            Align2::CENTER_CENTER,
            "02:14:36",
            mono_bold(11.0),
            pal.accent_text,
        );
        let bar = Rect::from_min_size(Pos2::new(hero.left() + 10.0, hero.bottom() - 12.0), Vec2::new(sw - 20.0, 3.0));
        p.rect_filled(bar, cr(1.5), with_alpha(pal.accent, 42));
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(bar.width() * 0.58, bar.height())),
            cr(1.5),
            pal.accent,
        );
        // Mini filter rows.
        for i in 0..3 {
            let ry = hero.bottom() + 10.0 + i as f32 * 16.0;
            if i == 0 {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(sx - 4.0, ry - 4.0), Vec2::new(sw + 8.0, 14.0)),
                    cr(4.0),
                    pal.accent_soft,
                );
            }
            p.circle_stroke(
                Pos2::new(sx + 5.0, ry + 3.0),
                3.0,
                Stroke::new(1.3_f32, if i == 0 { pal.accent_text } else { pal.text_secondary }),
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(sx + 13.0, ry + 1.0), Vec2::new(if i == 0 { 28.0 } else { 22.0 }, 4.0)),
                cr(2.0),
                if i == 0 { pal.accent_text } else { with_alpha(pal.text_secondary, 150) },
            );
        }
        // Mini CTA.
        let cta = Rect::from_min_size(Pos2::new(sx, side.bottom() - 25.0), Vec2::new(sw, 16.0));
        p.rect_filled(cta, cr(5.0), pal.sidebar);
        p.rect_stroke(cta, cr(5.0), Stroke::new(1.1_f32, pal.accent), StrokeKind::Inside);
        p.text(cta.center() - Vec2::new(0.0, 0.3), Align2::CENTER_CENTER, "＋ 新建日程", medium(7.0), pal.accent_text);

        // Content area: title, mini sort control and two mini cards.
        let cx = side.right() + 12.0;
        let right = m.right() - 12.0;
        let cw = (right - cx).max(60.0);
        p.text(
            Pos2::new(cx, top.bottom() + 15.0),
            Align2::LEFT_CENTER,
            "全部待办",
            bold(10.5),
            pal.text,
        );
        p.rect_filled(
            Rect::from_min_size(Pos2::new(cx, top.bottom() + 24.0), Vec2::new(38.0, 3.5)),
            cr(1.75),
            with_alpha(pal.text_secondary, 120),
        );
        let mini_sort = Rect::from_min_size(Pos2::new(right - 44.0, top.bottom() + 8.0), Vec2::new(44.0, 17.0));
        paint_surface(
            p,
            mini_sort,
            5.0,
            pal.card,
            pal.card_border,
            fade(pal.shadow, 0.5),
            1.5,
            5.0,
            1.0,
        );
        p.rect_filled(
            Rect::from_min_size(Pos2::new(mini_sort.left() + 2.5, mini_sort.top() + 2.5), Vec2::new(19.0, 12.0)),
            cr(3.5),
            pal.accent_soft,
        );
        p.circle_filled(Pos2::new(mini_sort.left() + 8.0, mini_sort.center().y), 2.0, pal.accent);
        p.circle_filled(Pos2::new(mini_sort.left() + 30.0, mini_sort.center().y), 2.0, pal.text_muted);
        for i in 0..2 {
            let card = Rect::from_min_size(
                Pos2::new(cx, top.bottom() + 36.0 + i as f32 * 47.0),
                Vec2::new(cw, 41.0),
            );
            paint_soft_shadow(p, card, 7.0, fade(pal.shadow, 0.65), 2.0, 7.0);
            p.rect_filled(card, cr(7.0), pal.card);
            p.rect_stroke(card, cr(7.0), Stroke::new(1.0_f32, pal.card_border), StrokeKind::Inside);
            let rc = Pos2::new(card.left() + 15.0, card.center().y);
            p.circle_stroke(rc, 7.2, Stroke::new(2.2_f32, pal.track));
            let sweep = if i == 0 { 4.2_f32 } else { 1.6_f32 };
            let start = -std::f32::consts::FRAC_PI_2;
            let pts: Vec<Pos2> = (0..=10)
                .map(|k| {
                    let a = start + sweep * (k as f32 / 10.0);
                    rc + Vec2::new(a.cos(), a.sin()) * 7.2
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(2.2_f32, pal.accent)));
            p.rect_filled(
                Rect::from_min_size(Pos2::new(card.left() + 29.0, card.top() + 12.0), Vec2::new(cw * 0.42, 4.5)),
                cr(2.25),
                pal.text,
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(card.left() + 29.0, card.top() + 22.0), Vec2::new(cw * 0.58, 3.5)),
                cr(1.75),
                with_alpha(pal.text_secondary, 120),
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(card.left() + 29.0, card.top() + 30.0), Vec2::new(cw * 0.28, 3.0)),
                cr(1.5),
                with_alpha(pal.text_muted, 105),
            );
            let timer = if i == 0 { "00:42:18" } else { "02:14:36" };
            p.text(
                Pos2::new(card.right() - 8.0, card.center().y - 1.0),
                Align2::RIGHT_CENTER,
                timer,
                mono_bold(8.0),
                pal.accent_text,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_theme_page(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        layout: &Layout,
        time: f64,
        _dt: f32,
        allow: bool,
        offset: f32,
    ) {
        let p = ui.painter().clone();
        let inner = layout.content_inner;
        let header_top = inner.top() + offset + 26.0;
        p.text(
            Pos2::new(inner.left(), header_top + 15.0),
            Align2::LEFT_CENTER,
            "个性化主题",
            bold(26.0),
            pal.text,
        );
        p.text(
            Pos2::new(inner.left(), header_top + 44.0),
            Align2::LEFT_CENTER,
            "调出属于你的色彩与节奏，所有改动都会即时生效。",
            regular(12.5),
            pal.text_secondary,
        );
        // Save hint.
        let saving = self.dirty_at.is_some();
        let hint = if saving { "正在保存…" } else { "已自动保存" };
        let hf = medium(11.0);
        let hw = text_width(&p, hint, hf.clone()) + 38.0;
        let hint_rect = Rect::from_min_size(
            Pos2::new(inner.right() - hw, header_top + 8.0),
            Vec2::new(hw, 30.0),
        );
        p.rect_filled(hint_rect, cr(15.0), fade(pal.card, 0.82));
        p.rect_stroke(hint_rect, cr(15.0), Stroke::new(1.0_f32, pal.card_border), StrokeKind::Inside);
        let dot_col = if saving { pal.warning } else { pal.success };
        p.circle_filled(Pos2::new(hint_rect.left() + 15.0, hint_rect.center().y), 4.0, dot_col);
        p.text(
            Pos2::new(hint_rect.left() + 25.0, hint_rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            hint,
            hf,
            pal.text_secondary,
        );

        let scroll_rect = Rect::from_min_max(
            Pos2::new(inner.left(), inner.top() + offset + 92.0),
            Pos2::new(inner.right(), layout.content.bottom() - 18.0),
        );
        let mut scroll_ui =
            ui.new_child(UiBuilder::new().id_salt("theme_scroll_area").max_rect(scroll_rect));
        scroll_ui.set_clip_rect(scroll_rect.intersect(scroll_ui.clip_rect()));
        let mut area = ScrollArea::vertical()
            .id_salt("theme_scroll")
            .auto_shrink([false, false])
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
            .enable_scrolling(self.editor.is_none())
            .drag_to_scroll(false);
        if let Some(flag) = self.debug_scroll {
            area = area.vertical_scroll_offset(330.0 * flag);
        }
        let out = area.show_viewport(&mut scroll_ui, |ui, _viewport| {
                let w = ui.available_width();
                let total_h = THEME_CARD1_H + 14.0 + THEME_CARD2_H + 14.0 + THEME_CARD3_H + 16.0 + 30.0 + 8.0;
                let (content, _) = ui.allocate_exact_size(Vec2::new(w, total_h), Sense::hover());
                let x = content.left();
                let mut y = content.top();
                self.draw_preset_card(
                    ui,
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, THEME_CARD1_H)),
                    pal,
                    allow,
                    time,
                );
                y += THEME_CARD1_H + 14.0;
                self.draw_accent_card(
                    ui,
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, THEME_CARD2_H)),
                    pal,
                    allow,
                    time,
                );
                y += THEME_CARD2_H + 14.0;
                self.draw_details_card(
                    ui,
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, THEME_CARD3_H)),
                    pal,
                    allow,
                    time,
                );
                y += THEME_CARD3_H + 16.0;
                p.text(
                    Pos2::new(x + w * 0.5, y + 12.0),
                    Align2::CENTER_CENTER,
                    format!("时笺 v{} · 主题设置会自动保存在本机", APP_VERSION),
                    regular(10.5),
                    pal.text_muted,
                );
            });
        self.last_scroll_offset = out.state.offset.y;
    }

    fn draw_preset_card(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        pal: &Palette,
        allow: bool,
        time: f64,
    ) {
        let p = ui.painter().clone();
        let rad = (pal.corner_radius - 1.0).clamp(11.0, 20.0);
        paint_surface(
            &p,
            rect,
            rad,
            pal.card,
            pal.card_border,
            fade(pal.shadow, 0.72),
            5.0,
            16.0,
            1.0,
        );
        let left = rect.left() + 24.0;
        let inner_w = rect.width() - 48.0;
        p.text(
            Pos2::new(left, rect.top() + 25.0),
            Align2::LEFT_CENTER,
            "选择一款主题",
            bold(17.0),
            pal.text,
        );
        p.text(
            Pos2::new(left, rect.top() + 50.0),
            Align2::LEFT_CENTER,
            "六种气质，一键切换；颜色会平滑过渡到新的风格。",
            regular(12.0),
            pal.text_secondary,
        );
        // Small count chip on the right.
        let chip = Rect::from_min_size(
            Pos2::new(rect.right() - 24.0 - 62.0, rect.top() + 17.0),
            Vec2::new(62.0, 24.0),
        );
        paint_pill(&p, chip, pal.accent_soft, "6 款预设", medium(10.5), pal.accent_text);

        let cols = 3usize;
        let gap = 14.0;
        let card_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let card_h = 104.0;
        let grid_top = rect.top() + 74.0;
        let active_accent = self.state.theme.effective_accent();
        let mut apply_id: Option<&'static str> = None;
        for (i, preset) in theme::PRESETS.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let pr = Rect::from_min_size(
                Pos2::new(left + col as f32 * (card_w + gap), grid_top + row as f32 * (card_h + gap)),
                Vec2::new(card_w, card_h),
            );
            let pv = theme::preview_palette(preset.id);
            let id = Id::new(("preset_card", i));
            let selected = self.state.theme.preset == preset.id;
            let resp = ui.interact(pr, id, if allow { Sense::click() } else { Sense::hover() });
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let hov = ui
                .ctx()
                .animate_bool_with_time(id.with("hov"), resp.hovered() && allow, 0.14);
            let shadow_alpha = ((pv.shadow.a() as f32) * (0.62 + 0.55 * hov)).min(255.0) as u8;
            paint_soft_shadow(
                &p,
                pr,
                rad,
                Color32::from_rgba_unmultiplied(pv.shadow.r(), pv.shadow.g(), pv.shadow.b(), shadow_alpha),
                3.0 + 3.0 * hov,
                13.0 + 8.0 * hov,
            );
            p.rect_filled(pr, cr(rad), pv.card);

            // Mini gradient preview, rounded at the top only.
            let top_h = 54.0;
            let top = Rect::from_min_size(pr.min, Vec2::new(pr.width(), top_h));
            {
                let tp = p.with_clip_rect(top.intersect(p.clip_rect()));
                let ext = Rect::from_min_max(top.min, Pos2::new(top.right(), top.bottom() + rad + 2.0));
                let mid = mix(mix(pv.bg_left, pv.bg_right, 0.52), Color32::WHITE, if pv.dark { 0.0 } else { 0.08 });
                paint_rounded_h_stops(&tp, ext, rad, &[pv.bg_left, mid, pv.bg_right]);
            }
            // Mini app window.
            let mw = Rect::from_min_size(Pos2::new(pr.left() + 14.0, pr.top() + 11.0), Vec2::new(64.0, 33.0));
            paint_soft_shadow(&p, mw, 7.0, with_alpha(Color32::from_rgb(4, 20, 42), 40), 2.0, 7.0);
            p.rect_filled(mw, cr(7.0), pv.card);
            {
                let tp = p.with_clip_rect(mw.intersect(p.clip_rect()));
                let ext = Rect::from_min_max(mw.min, Pos2::new(mw.right(), mw.top() + 7.0 + 8.0));
                paint_rounded_h_stops(&tp, ext, 7.0, &[pv.topbar_left, pv.topbar_right]);
            }
            p.circle_filled(Pos2::new(mw.left() + 7.0, mw.top() + 12.0), 2.2, pv.accent);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(mw.left() + 12.0, mw.top() + 10.0), Vec2::new(28.0, 4.0)),
                cr(2.0),
                pv.text,
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(mw.left() + 12.0, mw.top() + 19.0), Vec2::new(38.0, 3.0)),
                cr(1.5),
                with_alpha(pv.text_secondary, 150),
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(mw.left() + 12.0, mw.top() + 25.0), Vec2::new(22.0, 3.0)),
                cr(1.5),
                with_alpha(pv.text_muted, 110),
            );
            // Clock medallion on the right.
            let cc = Pos2::new(pr.right() - 35.0, pr.top() + 27.0);
            p.circle_stroke(cc, 22.0, Stroke::new(1.0_f32, with_alpha(pv.accent, 58)));
            p.circle_filled(cc, 15.0, pv.accent);
            icons::paint(
                &p,
                Icon::Clock,
                Rect::from_center_size(cc - Vec2::new(0.0, 0.5), Vec2::splat(17.0)),
                pv.on_accent,
                1.75,
            );
            p.circle_filled(cc + Vec2::new(22.0, -16.0), 2.2, with_alpha(pv.accent, 170));
            p.circle_filled(cc + Vec2::new(-25.0, 17.0), 1.7, with_alpha(pv.accent, 120));

            // Text block at the bottom.
            p.text(
                Pos2::new(pr.left() + 14.0, pr.top() + 71.0),
                Align2::LEFT_CENTER,
                preset.name,
                bold(14.0),
                pv.text,
            );
            let tag = ellipsize(&p, preset.tagline, regular(10.5), pr.width() - 58.0);
            p.text(
                Pos2::new(pr.left() + 14.0, pr.top() + 90.0),
                Align2::LEFT_CENTER,
                tag,
                regular(10.5),
                pv.text_secondary,
            );
            let chk = Pos2::new(pr.right() - 24.0, pr.top() + 72.0);
            if selected {
                p.circle_filled(chk, 9.5, pv.accent);
                icons::paint(
                    &p,
                    Icon::Check,
                    Rect::from_center_size(chk, Vec2::splat(11.5)),
                    pv.on_accent,
                    2.1,
                );
            } else {
                p.circle_stroke(chk, 8.0, Stroke::new(1.3_f32, with_alpha(pv.text_muted, 120)));
            }

            // Border: selected ring in the preset's own accent.
            let (border, bw) = if selected {
                (pv.accent, 2.0)
            } else if hov > 0.01 {
                (mix(pv.card_border, pv.accent, 0.55 * hov), 1.2 + 0.2 * hov)
            } else {
                (pv.card_border, 1.0)
            };
            p.rect_stroke(pr, cr(rad), Stroke::new(bw, border), StrokeKind::Inside);
            // A tiny "custom" indicator if this preset is selected with a custom accent.
            if selected && self.state.theme.accent_override.is_some() {
                let dot = Pos2::new(pr.left() + 14.0 + text_width(&p, preset.name, bold(14.0)) + 8.0, pr.top() + 71.0);
                p.circle_filled(dot, 3.0, active_accent);
            }
            if resp.clicked() && allow {
                apply_id = Some(preset.id);
            }
        }
        if let Some(id) = apply_id {
            let selected = self.state.theme.preset == id;
            let customized = self.state.theme.accent_override.is_some()
                || self.state.theme.dark_override.is_some();
            if !selected || customized {
                self.apply_preset(id, time);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_accent_card(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        pal: &Palette,
        allow: bool,
        time: f64,
    ) {
        let p = ui.painter().clone();
        let rad = (pal.corner_radius - 1.0).clamp(11.0, 20.0);
        paint_surface(
            &p,
            rect,
            rad,
            pal.card,
            pal.card_border,
            fade(pal.shadow, 0.72),
            5.0,
            16.0,
            1.0,
        );
        let left = rect.left() + 24.0;
        let right = rect.right() - 24.0;
        let inner_w = right - left;
        p.text(
            Pos2::new(left, rect.top() + 25.0),
            Align2::LEFT_CENTER,
            "定制强调色",
            bold(17.0),
            pal.text,
        );
        p.text(
            Pos2::new(left, rect.top() + 50.0),
            Align2::LEFT_CENTER,
            "点选喜欢的色板，或拖动色相与饱和度，让整个界面跟着你变。",
            regular(12.0),
            pal.text_secondary,
        );

        let theme_state = &self.state.theme;
        let raw = theme_state.effective_accent();
        let raw_rgb = [raw.r(), raw.g(), raw.b()];
        let (cur_h, cur_s, cur_v) = theme::rgb_to_hsv(raw_rgb);

        // Swatch row.
        let swatch_cy = rect.top() + 90.0;
        let swatch_d = 30.0;
        let swatch_gap = 10.0;
        let mut pick_swatch: Option<[u8; 3]> = None;
        for (i, rgb) in theme::ACCENT_SWATCHES.iter().copied().enumerate() {
            let cx = left + swatch_d * 0.5 + i as f32 * (swatch_d + swatch_gap);
            let hit = Rect::from_center_size(Pos2::new(cx, swatch_cy), Vec2::splat(36.0));
            let id = Id::new(("accent_swatch", i));
            let resp = ui.interact(hit, id, if allow { Sense::click() } else { Sense::hover() });
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let hov = ui
                .ctx()
                .animate_bool_with_time(id.with("hov"), resp.hovered() && allow, 0.12);
            let selected = rgb == raw_rgb;
            let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            if selected {
                p.circle_stroke(Pos2::new(cx, swatch_cy), 18.5, Stroke::new(2.0_f32, pal.accent_text));
                p.circle_stroke(Pos2::new(cx, swatch_cy), 16.0, Stroke::new(1.0_f32, pal.card));
            } else if hov > 0.01 {
                p.circle_stroke(
                    Pos2::new(cx, swatch_cy),
                    17.5 + hov * 1.5,
                    Stroke::new(1.6_f32, fade(pal.text_secondary, 0.55 * hov)),
                );
            }
            p.circle_filled(Pos2::new(cx, swatch_cy), swatch_d * 0.5, col);
            if selected {
                let lum = theme::relative_luminance(col);
                icons::paint(
                    &p,
                    Icon::Check,
                    Rect::from_center_size(Pos2::new(cx, swatch_cy), Vec2::splat(14.0)),
                    if lum > 0.45 { Color32::from_rgb(16, 32, 54) } else { Color32::WHITE },
                    2.2,
                );
            }
            if resp.clicked() && allow {
                pick_swatch = Some(rgb);
            }
        }
        if let Some(rgb) = pick_swatch {
            self.state.theme.accent_override = Some(rgb);
            self.mark_dirty(time);
            self.animating = true;
        }

        // Current colour block on the right.
        let rb_left = (left + 428.0).min(right - 190.0);
        p.text(
            Pos2::new(rb_left, swatch_cy - 12.0),
            Align2::LEFT_CENTER,
            "当前强调色",
            regular(10.5),
            pal.text_muted,
        );
        p.circle_filled(Pos2::new(rb_left + 6.0, swatch_cy + 8.0), 6.0, pal.accent);
        p.circle_stroke(
            Pos2::new(rb_left + 6.0, swatch_cy + 8.0),
            9.5,
            Stroke::new(1.0_f32, with_alpha(pal.accent, 60)),
        );
        p.text(
            Pos2::new(rb_left + 21.0, swatch_cy + 7.5),
            Align2::LEFT_CENTER,
            theme::accent_hex(raw).to_uppercase(),
            mono_bold(12.5),
            pal.text,
        );
        if let Some(over) = self.state.theme.accent_override {
            // "Restore preset accent" chip.
            let label = "恢复预设色";
            let f = medium(10.5);
            let w = text_width(&p, label, f.clone()) + 32.0;
            let btn = Rect::from_min_size(Pos2::new(right - w, swatch_cy + 26.0), Vec2::new(w, 24.0));
            let id = Id::new("accent_reset_chip");
            let resp = ui.interact(btn, id, if allow { Sense::click() } else { Sense::hover() });
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let hov = ui
                .ctx()
                .animate_bool_with_time(id.with("hov"), resp.hovered() && allow, 0.12);
            p.rect_filled(btn, cr(12.0), mix(pal.accent_soft, pal.accent_soft_strong, hov));
            p.rect_stroke(btn, cr(12.0), Stroke::new(1.0_f32, with_alpha(pal.accent, 42)), StrokeKind::Inside);
            icons::paint(
                &p,
                Icon::Undo,
                Rect::from_center_size(Pos2::new(btn.left() + 13.0, btn.center().y - 0.5), Vec2::splat(12.0)),
                pal.accent_text,
                1.6,
            );
            p.text(
                Pos2::new(btn.left() + 23.0, btn.center().y - 0.5),
                Align2::LEFT_CENTER,
                label,
                f,
                pal.accent_text,
            );
            if resp.clicked() && allow {
                self.state.theme.accent_override = None;
                self.mark_dirty(time);
                self.animating = true;
            }
            let _ = over;
        } else {
            let preset_name = theme::preset(&self.state.theme.preset).name;
            p.text(
                Pos2::new(right, swatch_cy + 27.0),
                Align2::RIGHT_CENTER,
                format!("跟随「{}」", preset_name),
                regular(10.5),
                pal.text_muted,
            );
        }

        // Hue & saturation sliders.
        let gap = 26.0;
        let col_w = (inner_w - gap) * 0.5;
        let slider_cy = rect.top() + 157.0;
        let label_y = rect.top() + 130.0;

        // ----- Hue -----
        let hx = left;
        let h_label = "色相";
        let h_val = format!("{:.0}°", cur_h.round());
        p.text(Pos2::new(hx, label_y), Align2::LEFT_CENTER, h_label, medium(12.0), pal.text);
        p.text(
            Pos2::new(hx + col_w, label_y),
            Align2::RIGHT_CENTER,
            &h_val,
            mono_bold(11.5),
            pal.text_secondary,
        );
        let hue_stops: Vec<Color32> = (0..=12)
            .map(|i| {
                let h = i as f32 / 12.0 * 360.0;
                let rgb = theme::hsv_to_rgb(h, cur_s.clamp(0.45, 0.95), cur_v.clamp(0.55, 0.92));
                Color32::from_rgb(rgb[0], rgb[1], rgb[2])
            })
            .collect();
        let h_rect = Rect::from_min_size(Pos2::new(hx, slider_cy - 13.0), Vec2::new(col_w, 26.0));
        let h_changed = drag_slider(
            ui,
            h_rect,
            Id::new("theme_hue_slider"),
            (cur_h / 360.0).clamp(0.0, 1.0),
            0.0,
            1.0,
            SliderTrack::Gradient(&hue_stops),
            None,
            pal.card_hover,
            mix(pal.accent, pal.card, 0.15),
            pal.accent,
            allow,
        );
        if let Some(t) = h_changed {
            let nh = t * 360.0;
            let rgb = theme::hsv_to_rgb(nh, cur_s.clamp(0.18, 1.0), cur_v.clamp(0.32, 0.94));
            if Some(rgb) != self.state.theme.accent_override {
                self.state.theme.accent_override = Some(rgb);
                self.mark_dirty(time);
                self.animating = true;
            }
        }

        // ----- Saturation -----
        let sx = left + col_w + gap;
        let s_val01 = ((cur_s - 0.12) / 0.88).clamp(0.0, 1.0);
        let s_val = format!("{:.0}%", (cur_s * 100.0).round());
        p.text(Pos2::new(sx, label_y), Align2::LEFT_CENTER, "饱和度", medium(12.0), pal.text);
        p.text(
            Pos2::new(sx + col_w, label_y),
            Align2::RIGHT_CENTER,
            &s_val,
            mono_bold(11.5),
            pal.text_secondary,
        );
        let sat_stops: Vec<Color32> = (0..=6)
            .map(|i| {
                let s = lerp(0.10, 1.0, i as f32 / 6.0);
                let rgb = theme::hsv_to_rgb(cur_h, s, cur_v.clamp(0.45, 0.94));
                Color32::from_rgb(rgb[0], rgb[1], rgb[2])
            })
            .collect();
        let s_rect = Rect::from_min_size(Pos2::new(sx, slider_cy - 13.0), Vec2::new(col_w, 26.0));
        let s_changed = drag_slider(
            ui,
            s_rect,
            Id::new("theme_sat_slider"),
            s_val01,
            0.0,
            1.0,
            SliderTrack::Gradient(&sat_stops),
            None,
            pal.card_hover,
            mix(pal.accent, pal.card, 0.15),
            pal.accent,
            allow,
        );
        if let Some(t) = s_changed {
            let ns = lerp(0.12, 1.0, t);
            let rgb = theme::hsv_to_rgb(cur_h, ns, cur_v.clamp(0.32, 0.94));
            if Some(rgb) != self.state.theme.accent_override {
                self.state.theme.accent_override = Some(rgb);
                self.mark_dirty(time);
                self.animating = true;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_details_card(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        pal: &Palette,
        allow: bool,
        time: f64,
    ) {
        let p = ui.painter().clone();
        let rad = (pal.corner_radius - 1.0).clamp(11.0, 20.0);
        paint_surface(
            &p,
            rect,
            rad,
            pal.card,
            pal.card_border,
            fade(pal.shadow, 0.72),
            5.0,
            16.0,
            1.0,
        );
        let left = rect.left() + 24.0;
        let right = rect.right() - 24.0;
        let inner_w = right - left;
        p.text(
            Pos2::new(left, rect.top() + 25.0),
            Align2::LEFT_CENTER,
            "界面与动效",
            bold(17.0),
            pal.text,
        );
        p.text(
            Pos2::new(left, rect.top() + 50.0),
            Align2::LEFT_CENTER,
            "控制背景的呼吸感、卡片圆角与动画节奏，找到最舒服的手感。",
            regular(12.0),
            pal.text_secondary,
        );

        let gap = 28.0;
        let col_w = (inner_w - gap) * 0.5;
        let motion = self.state.theme.motion_scale();

        // ---- Background strength ----
        let strength = self.state.theme.background_strength;
        p.text(Pos2::new(left, rect.top() + 88.0), Align2::LEFT_CENTER, "背景浓度", medium(12.0), pal.text);
        p.text(
            Pos2::new(left + col_w, rect.top() + 88.0),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", strength * 100.0),
            mono_bold(11.5),
            pal.text_secondary,
        );
        let strength_rect = Rect::from_min_size(Pos2::new(left, rect.top() + 101.0), Vec2::new(col_w, 26.0));
        let st = (strength - 0.25) / 0.75;
        let changed = drag_slider(
            ui,
            strength_rect,
            Id::new("theme_strength_slider"),
            st,
            0.0,
            1.0,
            SliderTrack::Solid(pal.track),
            Some(pal.accent),
            pal.card_hover,
            pal.accent,
            pal.accent,
            allow,
        );
        if let Some(t) = changed {
            self.state.theme.background_strength = 0.25 + t * 0.75;
            self.state.theme.clamp_theme();
            self.mark_dirty(time);
            self.animating = true;
        }
        p.text(
            Pos2::new(left, rect.top() + 144.0),
            Align2::LEFT_CENTER,
            "越浓越有氛围，越淡越显清爽。",
            regular(10.5),
            pal.text_muted,
        );

        // ---- Corner radius ----
        let rx = left + col_w + gap;
        let radius_value = self.state.theme.corner_radius;
        p.text(Pos2::new(rx, rect.top() + 88.0), Align2::LEFT_CENTER, "界面圆角", medium(12.0), pal.text);
        p.text(
            Pos2::new(rx + col_w, rect.top() + 88.0),
            Align2::RIGHT_CENTER,
            format!("{:.0} px", radius_value),
            mono_bold(11.5),
            pal.text_secondary,
        );
        let radius_rect = Rect::from_min_size(Pos2::new(rx, rect.top() + 101.0), Vec2::new(col_w, 26.0));
        let rt = (radius_value - 10.0) / 12.0;
        let changed = drag_slider(
            ui,
            radius_rect,
            Id::new("theme_radius_slider"),
            rt,
            0.0,
            1.0,
            SliderTrack::Solid(pal.track),
            Some(pal.accent),
            pal.card_hover,
            pal.accent,
            pal.accent,
            allow,
        );
        if let Some(t) = changed {
            self.state.theme.corner_radius = 10.0 + t * 12.0;
            self.state.theme.clamp_theme();
            self.mark_dirty(time);
            self.animating = true;
        }
        p.text(
            Pos2::new(rx, rect.top() + 144.0),
            Align2::LEFT_CENTER,
            "改变卡片、弹窗与焦点块的圆润程度。",
            regular(10.5),
            pal.text_muted,
        );

        // Divider.
        p.line_segment(
            [
                Pos2::new(left, rect.top() + 166.0),
                Pos2::new(right, rect.top() + 166.0),
            ],
            Stroke::new(1.0_f32, pal.divider),
        );

        // ---- Motion segmented control ----
        p.text(Pos2::new(left, rect.top() + 189.0), Align2::LEFT_CENTER, "动效节奏", medium(12.0), pal.text);
        let seg_container = Rect::from_min_size(Pos2::new(left, rect.top() + 203.0), Vec2::new(col_w, 36.0));
        p.rect_filled(seg_container, cr(11.0), pal.track);
        p.rect_stroke(seg_container, cr(11.0), Stroke::new(1.0_f32, pal.divider), StrokeKind::Inside);
        let seg_w = (seg_container.width() - 6.0) / 3.0;
        let seg_y = seg_container.top() + 3.0;
        let opts = [
            (MotionLevel::Calm, "舒缓"),
            (MotionLevel::Standard, "标准"),
            (MotionLevel::Lively, "轻快"),
        ];
        let sel_idx = match self.state.theme.motion {
            MotionLevel::Calm => 0,
            MotionLevel::Standard => 1,
            MotionLevel::Lively => 2,
        };
        let pill_x = ui.ctx().animate_value_with_time(
            Id::new("motion_pill_x"),
            left + 3.0 + sel_idx as f32 * seg_w,
            0.2 * motion,
        );
        let pill = Rect::from_min_size(Pos2::new(pill_x, seg_y), Vec2::new(seg_w, 30.0));
        paint_soft_shadow(&p, pill, 8.0, with_alpha(Color32::from_rgb(8, 26, 52), 28), 2.0, 6.0);
        p.rect_filled(pill, cr(8.0), pal.accent_soft);
        let mut chosen_motion: Option<MotionLevel> = None;
        for (i, (level, label)) in opts.into_iter().enumerate() {
            let seg = Rect::from_min_size(
                Pos2::new(left + 3.0 + i as f32 * seg_w, seg_y),
                Vec2::new(seg_w, 30.0),
            );
            let id = Id::new(("motion_seg", i));
            let resp = ui.interact(seg, id, if allow { Sense::click() } else { Sense::hover() });
            let resp = if allow {
                resp.on_hover_cursor(CursorIcon::PointingHand)
            } else {
                resp
            };
            let is_sel = sel_idx == i;
            let hov = ui
                .ctx()
                .animate_bool_with_time(id.with("hov"), resp.hovered() && allow && !is_sel, 0.12);
            let col = if is_sel {
                pal.accent_text
            } else {
                mix(pal.text_secondary, pal.accent_text, 0.65 * hov)
            };
            p.text(
                seg.center() - Vec2::new(0.0, 0.5),
                Align2::CENTER_CENTER,
                label,
                if is_sel { medium(12.5) } else { regular(12.5) },
                col,
            );
            if resp.clicked() && allow && !is_sel {
                chosen_motion = Some(level);
            }
        }
        if let Some(level) = chosen_motion {
            self.state.theme.motion = level;
            self.mark_dirty(time);
            self.animating = true;
        }
        p.text(
            Pos2::new(left, rect.top() + 254.0),
            Align2::LEFT_CENTER,
            "影响页面切换、卡片重排与悬停反馈的速度。",
            regular(10.5),
            pal.text_muted,
        );

        // ---- Dark appearance toggle ----
        let dx = left + col_w + gap;
        let is_dark = self.state.theme.effective_dark();
        p.text(Pos2::new(dx, rect.top() + 189.0), Align2::LEFT_CENTER, "深色外观", medium(12.0), pal.text);
        // Toggle on the right of the column.
        let toggle = Rect::from_min_size(
            Pos2::new(dx + col_w - 48.0, rect.top() + 176.0),
            Vec2::new(48.0, 28.0),
        );
        let hit = toggle.expand2(Vec2::new(4.0, 4.0));
        let tid = Id::new("dark_mode_toggle");
        let resp = ui.interact(hit, tid, if allow { Sense::click() } else { Sense::hover() });
        let resp = if allow {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        };
        let t = ui
            .ctx()
            .animate_bool_with_time(tid.with("on"), is_dark, 0.2 * motion);
        let track = mix(pal.track, pal.accent, t);
        p.rect_filled(toggle, cr(14.0), track);
        p.rect_stroke(
            toggle,
            cr(14.0),
            Stroke::new(1.0_f32, mix(pal.divider, pal.accent, t * 0.6)),
            StrokeKind::Inside,
        );
        let knob_c = Pos2::new(lerp(toggle.left() + 14.0, toggle.right() - 14.0, t), toggle.center().y);
        p.circle_filled(knob_c + Vec2::new(0.0, 1.5), 10.5, Color32::from_rgba_unmultiplied(0, 10, 26, 46));
        p.circle_filled(knob_c, 10.0, Color32::from_rgb(252, 253, 255));
        // Tiny sun disc / moon glyph in the knob (a simple disc reads more
        // clearly at 12px than a multi-ray sun, which can look like a gear).
        if t > 0.5 {
            icons::paint(
                &p,
                Icon::Moon,
                Rect::from_center_size(knob_c, Vec2::splat(13.0)),
                pal.accent_text,
                1.75,
            );
        } else {
            p.circle_filled(knob_c, 3.8, pal.accent);
            p.circle_stroke(knob_c, 5.2, Stroke::new(1.0_f32, with_alpha(pal.accent, 90)));
        }
        if resp.clicked() && allow {
            let target = !is_dark;
            let preset_dark = theme::preset(&self.state.theme.preset).dark;
            self.state.theme.dark_override = if target == preset_dark { None } else { Some(target) };
            self.mark_dirty(time);
            self.animating = true;
        }
        let note = if is_dark {
            "当前使用深色外观，夜色里也清晰舒适。"
        } else {
            "给当前主题换上一层夜色，颜色会平滑过渡。"
        };
        let note = ellipsize(&p, note, regular(10.5), col_w);
        p.text(
            Pos2::new(dx, rect.top() + 226.0),
            Align2::LEFT_CENTER,
            note,
            regular(10.5),
            pal.text_muted,
        );
        if is_dark {
            let preset_name = theme::preset(&self.state.theme.preset).name;
            p.text(
                Pos2::new(dx, rect.top() + 246.0),
                Align2::LEFT_CENTER,
                format!("已在「{}」上叠加夜色。", preset_name),
                regular(10.5),
                pal.text_muted,
            );
        }
    }
}

fn motion_label(level: MotionLevel) -> &'static str {
    match level {
        MotionLevel::Calm => "舒缓",
        MotionLevel::Standard => "标准",
        MotionLevel::Lively => "轻快",
    }
}

// ===========================================================================
// 关于时笺
// ===========================================================================

const ABOUT_HERO_H: f32 = 186.0;
const ABOUT_FEATURE_H: f32 = 276.0;
const ABOUT_KEYS_H: f32 = 180.0;
const ABOUT_DATA_H: f32 = 228.0;

impl ShiJianApp {
    fn draw_sidebar_about(&mut self, ui: &mut Ui, pal: &Palette, layout: &Layout, _allow: bool) {
        let p = ui.painter().clone();
        let left = layout.sidebar.left() + 28.0;
        let right = layout.sidebar.right() - 26.0;
        let top = layout.sidebar.top();

        icons::paint(
            &p,
            Icon::Leaf,
            Rect::from_center_size(Pos2::new(left + 7.0, top + 28.0), Vec2::splat(15.0)),
            pal.accent_text,
            1.6,
        );
        p.text(
            Pos2::new(left + 20.0, top + 28.0),
            Align2::LEFT_CENTER,
            "关于时笺",
            medium(11.5),
            pal.text_secondary,
        );
        p.text(
            Pos2::new(right, top + 28.0),
            Align2::RIGHT_CENTER,
            format!("v{}", APP_VERSION),
            mono_bold(11.0),
            pal.text_muted,
        );

        // Brand emblem + name.
        let em = Rect::from_min_size(Pos2::new(left, top + 54.0), Vec2::splat(68.0));
        paint_soft_shadow(&p, em, 19.0, fade(pal.accent, 0.30), 6.0, 18.0);
        paint_rounded_h_stops(&p, em, 19.0, &[pal.accent_soft, mix(pal.accent_soft, pal.card, 0.42)]);
        p.rect_stroke(em, cr(19.0), Stroke::new(1.2_f32, with_alpha(pal.accent, 58)), StrokeKind::Inside);
        icons::paint_app_mark(&p, em.shrink(13.0), pal.accent_text);

        p.text(
            Pos2::new(left + 84.0, top + 74.0),
            Align2::LEFT_CENTER,
            APP_NAME,
            bold(27.0),
            pal.text,
        );
        let mut tx = left + 85.0;
        for ch in "TIME NOTE".chars() {
            let s = ch.to_string();
            p.text(
                Pos2::new(tx, top + 97.0),
                Align2::LEFT_CENTER,
                &s,
                medium(8.5),
                pal.text_muted,
            );
            tx += text_width(&p, &s, medium(8.5)) + 1.15;
        }
        let tag = ellipsize(&p, TAGLINE, medium(12.0), right - (left + 84.0));
        p.text(
            Pos2::new(left + 84.0, top + 118.0),
            Align2::LEFT_CENTER,
            tag,
            medium(12.0),
            pal.accent_text,
        );

        let desc_y = top + 150.0;
        let desc = "一款安静、专注的桌面日程倒计时。\n没有账号，没有云端，只有你和你的时间。";
        draw_wrapped(&p, Pos2::new(left, desc_y), desc, regular(12.5), pal.text_secondary, right - left);

        p.line_segment(
            [
                Pos2::new(left, top + 224.0),
                Pos2::new(right, top + 224.0),
            ],
            Stroke::new(1.0_f32, pal.divider),
        );
        p.text(
            Pos2::new(left, top + 247.0),
            Align2::LEFT_CENTER,
            "我们相信",
            medium(11.5),
            pal.text_secondary,
        );
        let beliefs = [
            ("01", "清楚", "每一条日程，都有看得见的倒计时。"),
            ("02", "从容", "分清轻重缓急，把注意力留给重要的事。"),
            ("03", "悦己", "让主题跟着心情换季，颜色也会温柔过渡。"),
        ];
        for (i, (num, title, text)) in beliefs.into_iter().enumerate() {
            let y = top + 272.0 + i as f32 * 68.0;
            p.text(
                Pos2::new(left, y + 8.0),
                Align2::LEFT_CENTER,
                num,
                mono_bold(11.0),
                pal.accent_text,
            );
            let dot = Pos2::new(left + 28.0, y + 8.0);
            p.circle_filled(dot, 1.8, with_alpha(pal.accent, 150));
            p.text(
                Pos2::new(left + 39.0, y + 8.0),
                Align2::LEFT_CENTER,
                title,
                bold(14.0),
                pal.text,
            );
            draw_wrapped(
                &p,
                Pos2::new(left + 39.0, y + 22.0),
                text,
                regular(11.5),
                pal.text_secondary,
                right - (left + 39.0),
            );
        }

        p.text(
            Pos2::new((left + right) * 0.5, layout.sidebar.bottom() - 20.0),
            Align2::CENTER_CENTER,
            "用 Rust 与 egui 制作 · 设计致意 PCL",
            regular(10.5),
            pal.text_muted,
        );
    }

    fn draw_about_page(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        layout: &Layout,
        allow: bool,
        offset: f32,
    ) {
        let p = ui.painter().clone();
        let inner = layout.content_inner;
        let time = ui.ctx().input(|i| i.time);
        let header_top = inner.top() + offset + 26.0;
        p.text(
            Pos2::new(inner.left(), header_top + 15.0),
            Align2::LEFT_CENTER,
            "关于时笺",
            bold(26.0),
            pal.text,
        );
        p.text(
            Pos2::new(inner.left(), header_top + 44.0),
            Align2::LEFT_CENTER,
            "一枚安静、专注的桌面日程倒计时。",
            regular(12.5),
            pal.text_secondary,
        );
        let ver_f = medium(11.0);
        let ver_txt = format!("v{}", APP_VERSION);
        let vw = text_width(&p, &ver_txt, ver_f.clone()) + 48.0;
        let ver_chip = Rect::from_min_size(
            Pos2::new(inner.right() - vw, header_top + 8.0),
            Vec2::new(vw, 30.0),
        );
        p.rect_filled(ver_chip, cr(15.0), fade(pal.card, 0.85));
        p.rect_stroke(ver_chip, cr(15.0), Stroke::new(1.0_f32, pal.card_border), StrokeKind::Inside);
        icons::paint(
            &p,
            Icon::Leaf,
            Rect::from_center_size(Pos2::new(ver_chip.left() + 17.0, ver_chip.center().y - 0.5), Vec2::splat(13.0)),
            pal.accent_text,
            1.65,
        );
        p.text(
            Pos2::new(ver_chip.left() + 27.0, ver_chip.center().y - 0.5),
            Align2::LEFT_CENTER,
            &ver_txt,
            ver_f,
            pal.text_secondary,
        );

        let scroll_rect = Rect::from_min_max(
            Pos2::new(inner.left(), inner.top() + offset + 92.0),
            Pos2::new(inner.right(), layout.content.bottom() - 18.0),
        );
        let mut scroll_ui =
            ui.new_child(UiBuilder::new().id_salt("about_scroll_area").max_rect(scroll_rect));
        scroll_ui.set_clip_rect(scroll_rect.intersect(scroll_ui.clip_rect()));
        let mut open_data = false;
        let mut area = ScrollArea::vertical()
            .id_salt("about_scroll")
            .auto_shrink([false, false])
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
            .enable_scrolling(self.editor.is_none())
            .drag_to_scroll(false);
        if let Some(flag) = self.debug_scroll {
            area = area.vertical_scroll_offset(390.0 * flag);
        }
        area.show_viewport(&mut scroll_ui, |ui, _viewport| {
                let w = ui.available_width();
                let total_h = ABOUT_HERO_H
                    + 14.0
                    + ABOUT_FEATURE_H
                    + 14.0
                    + ABOUT_KEYS_H
                    + 14.0
                    + ABOUT_DATA_H
                    + 16.0
                    + 30.0
                    + 8.0;
                let (content, _) = ui.allocate_exact_size(Vec2::new(w, total_h), Sense::hover());
                let x = content.left();
                let mut y = content.top();
                let cp = ui.painter().clone();

                // ---- Hero banner --------------------------------------------
                let hero = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, ABOUT_HERO_H));
                let rad = pal.corner_radius.clamp(10.0, 22.0);
                paint_soft_shadow(&cp, hero, rad, with_alpha(pal.accent, 46), 7.0, 24.0);
                let mid = mix(
                    mix(pal.topbar_left, pal.topbar_right, 0.54),
                    Color32::WHITE,
                    0.08,
                );
                paint_rounded_h_stops(&cp, hero, rad, &[pal.topbar_left, mid, pal.topbar_right]);
                {
                    let hp = cp.with_clip_rect(hero.shrink(1.0).intersect(cp.clip_rect()));
                    let cc = Pos2::new(hero.right() - 130.0, hero.center().y - 2.0);
                    hp.circle_filled(cc, 78.0, with_alpha(pal.topbar_text, 22));
                    hp.circle_stroke(cc, 84.0, Stroke::new(1.2_f32, with_alpha(pal.topbar_text, 48)));
                    hp.circle_stroke(cc, 68.0, Stroke::new(1.0_f32, with_alpha(pal.topbar_text, 36)));
                    icons::paint_app_mark(
                        &cp,
                        Rect::from_center_size(cc, Vec2::splat(88.0)),
                        pal.topbar_text,
                    );
                    icons::paint(
                        &cp,
                        Icon::Sparkles,
                        Rect::from_center_size(cc + Vec2::new(-70.0, -52.0), Vec2::splat(19.0)),
                        with_alpha(pal.topbar_text, 205),
                        1.9,
                    );
                    icons::paint(
                        &cp,
                        Icon::Sparkles,
                        Rect::from_center_size(cc + Vec2::new(64.0, 48.0), Vec2::splat(15.0)),
                        with_alpha(pal.topbar_text, 160),
                        1.8,
                    );
                    hp.circle_filled(cc + Vec2::new(80.0, -38.0), 3.0, with_alpha(pal.topbar_text, 120));
                    hp.circle_filled(cc + Vec2::new(-53.0, 54.0), 2.4, with_alpha(pal.topbar_text, 100));
                }
                let bx = hero.left() + 34.0;
                let pill = Rect::from_min_size(Pos2::new(bx, hero.top() + 27.0), Vec2::new(148.0, 24.0));
                cp.rect_filled(pill, cr(12.0), with_alpha(pal.topbar_text, 32));
                cp.rect_stroke(
                    pill,
                    cr(12.0),
                    Stroke::new(1.0_f32, with_alpha(pal.topbar_text, 46)),
                    StrokeKind::Inside,
                );
                cp.text(
                    pill.center() - Vec2::new(0.0, 0.5),
                    Align2::CENTER_CENTER,
                    format!("TIME NOTE · v{}", APP_VERSION),
                    medium(10.0),
                    pal.topbar_text,
                );
                cp.text(
                    Pos2::new(bx, hero.top() + 77.0),
                    Align2::LEFT_CENTER,
                    TAGLINE,
                    bold(27.0),
                    pal.topbar_text,
                );
                let para = "时笺把日程、倒计时与一点点美感，放在同一张桌面上。\n愿你在每一次抬眼的瞬间，都能看见时间的方向。";
                draw_wrapped(
                    &cp,
                    Pos2::new(bx, hero.top() + 108.0),
                    para,
                    regular(13.0),
                    with_alpha(pal.topbar_text, 240),
                    (hero.width() - 360.0).clamp(300.0, 500.0),
                );
                y += ABOUT_HERO_H + 14.0;

                // ---- Feature card -------------------------------------------
                let fr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, ABOUT_FEATURE_H));
                paint_surface(
                    &cp,
                    fr,
                    (pal.corner_radius - 1.0).clamp(11.0, 20.0),
                    pal.card,
                    pal.card_border,
                    fade(pal.shadow, 0.72),
                    5.0,
                    16.0,
                    1.0,
                );
                let lx = fr.left() + 24.0;
                let ir = fr.right() - 24.0;
                let iw = ir - lx;
                cp.text(
                    Pos2::new(lx, fr.top() + 25.0),
                    Align2::LEFT_CENTER,
                    "小处用心",
                    bold(17.0),
                    pal.text,
                );
                cp.text(
                    Pos2::new(lx, fr.top() + 50.0),
                    Align2::LEFT_CENTER,
                    "它不喧哗，但每一处都替你多想了一步。",
                    regular(12.0),
                    pal.text_secondary,
                );
                let features = [
                    (
                        Icon::Calendar,
                        "一目了然的倒计时",
                        "侧栏主计时器随时提醒最近截止。",
                    ),
                    (
                        Icon::Weight,
                        "权重与两种排序",
                        "1–10 权重，一键切换截止或权重排序。",
                    ),
                    (
                        Icon::Palette,
                        "会呼吸的主题",
                        "六套预设与自由配色，颜色平滑过渡。",
                    ),
                    (
                        Icon::Inbox,
                        "只属于这台电脑",
                        "本地 JSON 保存，无需账号，也不上传。",
                    ),
                ];
                let fgap = 12.0;
                let tile_w = (iw - fgap) * 0.5;
                let tile_h = 82.0;
                for (i, (icon, title, desc)) in features.into_iter().enumerate() {
                    let col = i % 2;
                    let row = i / 2;
                    let tile = Rect::from_min_size(
                        Pos2::new(lx + col as f32 * (tile_w + fgap), fr.top() + 72.0 + row as f32 * (tile_h + fgap)),
                        Vec2::new(tile_w, tile_h),
                    );
                    cp.rect_filled(tile, cr(12.0), mix(pal.card_hover, pal.accent_soft, 0.42));
                    cp.rect_stroke(tile, cr(12.0), Stroke::new(1.0_f32, pal.divider), StrokeKind::Inside);
                    let ic = Rect::from_min_size(Pos2::new(tile.left() + 14.0, tile.center().y - 17.0), Vec2::splat(34.0));
                    cp.rect_filled(ic, cr(10.0), mix(pal.card, pal.accent_soft, 0.35));
                    cp.rect_stroke(ic, cr(10.0), Stroke::new(1.0_f32, with_alpha(pal.accent, 32)), StrokeKind::Inside);
                    icons::paint(
                        &cp,
                        icon,
                        Rect::from_center_size(ic.center() - Vec2::new(0.0, 0.5), Vec2::splat(18.0)),
                        pal.accent_text,
                        1.8,
                    );
                    cp.text(
                        Pos2::new(tile.left() + 60.0, tile.top() + 27.0),
                        Align2::LEFT_CENTER,
                        title,
                        bold(13.5),
                        pal.text,
                    );
                    let desc = ellipsize(&cp, desc, regular(11.5), tile.width() - 74.0);
                    cp.text(
                        Pos2::new(tile.left() + 60.0, tile.top() + 49.0),
                        Align2::LEFT_CENTER,
                        desc,
                        regular(11.5),
                        pal.text_secondary,
                    );
                }
                y += ABOUT_FEATURE_H + 14.0;

                // ---- Shortcuts card -----------------------------------------
                let kr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, ABOUT_KEYS_H));
                paint_surface(
                    &cp,
                    kr,
                    (pal.corner_radius - 1.0).clamp(11.0, 20.0),
                    pal.card,
                    pal.card_border,
                    fade(pal.shadow, 0.72),
                    5.0,
                    16.0,
                    1.0,
                );
                let kl = kr.left() + 24.0;
                let krr = kr.right() - 24.0;
                let kw = krr - kl;
                cp.text(
                    Pos2::new(kl, kr.top() + 25.0),
                    Align2::LEFT_CENTER,
                    "快捷键与小贴士",
                    bold(17.0),
                    pal.text,
                );
                let kcol_w = (kw - 26.0) * 0.5;
                let keys_left: [(&[&str], &str); 3] = [
                    (&["N"], "新建一条日程（Ctrl + N 也可）"),
                    (&["1"], "按截止时间排序"),
                    (&["Esc"], "关闭编辑弹窗"),
                ];
                let keys_right: [(&[&str], &str); 3] = [
                    (&["Ctrl", "Enter"], "保存正在编辑的日程"),
                    (&["2"], "按权重排序"),
                    (&["− / +"], "在卡片上直接调整权重"),
                ];
                for (i, (keys, desc)) in keys_left.into_iter().enumerate() {
                    let cy = kr.top() + 71.0 + i as f32 * 32.0;
                    let end = paint_keycaps(&cp, kl, cy, keys, pal);
                    cp.text(
                        Pos2::new(end + 10.0, cy - 0.5),
                        Align2::LEFT_CENTER,
                        ellipsize(&cp, desc, regular(12.0), kcol_w - (end - kl) - 8.0),
                        regular(12.0),
                        pal.text_secondary,
                    );
                }
                for (i, (keys, desc)) in keys_right.into_iter().enumerate() {
                    let cy = kr.top() + 71.0 + i as f32 * 32.0;
                    let rx = kl + kcol_w + 26.0;
                    let end = paint_keycaps(&cp, rx, cy, keys, pal);
                    cp.text(
                        Pos2::new(end + 10.0, cy - 0.5),
                        Align2::LEFT_CENTER,
                        ellipsize(&cp, desc, regular(12.0), kcol_w - (end - rx) - 8.0),
                        regular(12.0),
                        pal.text_secondary,
                    );
                }
                y += ABOUT_KEYS_H + 14.0;

                // ---- Design & data card -------------------------------------
                let dr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, ABOUT_DATA_H));
                paint_surface(
                    &cp,
                    dr,
                    (pal.corner_radius - 1.0).clamp(11.0, 20.0),
                    pal.card,
                    pal.card_border,
                    fade(pal.shadow, 0.72),
                    5.0,
                    16.0,
                    1.0,
                );
                let dl = dr.left() + 24.0;
                let drr = dr.right() - 24.0;
                let dw = drr - dl;
                cp.text(
                    Pos2::new(dl, dr.top() + 25.0),
                    Align2::LEFT_CENTER,
                    "设计致意与数据",
                    bold(17.0),
                    pal.text,
                );
                cp.text(
                    Pos2::new(dl, dr.top() + 50.0),
                    Align2::LEFT_CENTER,
                    "所有日程与主题设置仅保存在本机，不需要账号，也不会上传。",
                    regular(12.0),
                    pal.text_secondary,
                );
                let design = "界面布局与蓝白配色参考了同目录的 Plain Craft Launcher（PCL）：顶部蓝色导航栏、左侧白色侧栏、右侧柔和渐变上的白色卡片，以及轻快的胶囊切换。时笺把这些语言重新演绎为日程与倒计时。";
                let dh = draw_wrapped(
                    &cp,
                    Pos2::new(dl, dr.top() + 78.0),
                    design,
                    regular(12.0),
                    pal.text_secondary,
                    dw,
                );
                let row_y = dr.top() + 78.0 + dh + 16.0;
                // Local-only badge.
                let badge_f = medium(10.5);
                let badge_txt = "本地存储 · 无需联网";
                let bw = text_width(&cp, badge_txt, badge_f.clone()) + 38.0;
                let badge = Rect::from_min_size(Pos2::new(dl, row_y), Vec2::new(bw, 26.0));
                cp.rect_filled(badge, cr(13.0), pal.accent_soft);
                icons::paint(
                    &cp,
                    Icon::Check,
                    Rect::from_center_size(Pos2::new(badge.left() + 14.0, badge.center().y - 0.5), Vec2::splat(12.0)),
                    pal.accent_text,
                    1.9,
                );
                cp.text(
                    Pos2::new(badge.left() + 24.0, badge.center().y - 0.5),
                    Align2::LEFT_CENTER,
                    badge_txt,
                    badge_f,
                    pal.accent_text,
                );
                // Open data folder button.
                let btn_w = 126.0;
                let data_btn = Rect::from_min_size(Pos2::new(drr - btn_w, row_y - 3.0), Vec2::new(btn_w, 32.0));
                let bid = Id::new("about_open_data");
                let resp = ui.interact(data_btn, bid, if allow { Sense::click() } else { Sense::hover() });
                let resp = if allow {
                    resp.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    resp
                };
                let hov = ui
                    .ctx()
                    .animate_bool_with_time(bid.with("hov"), resp.hovered() && allow, 0.13);
                cp.rect_filled(data_btn, cr(9.0), mix(pal.card, pal.accent_soft, 0.35 + 0.65 * hov));
                cp.rect_stroke(
                    data_btn,
                    cr(9.0),
                    Stroke::new(1.1_f32, mix(pal.card_border, pal.accent, 0.3 + 0.5 * hov)),
                    StrokeKind::Inside,
                );
                icons::paint(
                    &cp,
                    Icon::Layers,
                    Rect::from_center_size(Pos2::new(data_btn.left() + 20.0, data_btn.center().y - 0.5), Vec2::splat(14.0)),
                    mix(pal.text_secondary, pal.accent_text, hov),
                    1.7,
                );
                cp.text(
                    Pos2::new(data_btn.left() + 31.0, data_btn.center().y - 0.5),
                    Align2::LEFT_CENTER,
                    "打开数据文件夹",
                    medium(11.5),
                    mix(pal.text_secondary, pal.accent_text, hov),
                );
                if resp.clicked() && allow {
                    open_data = true;
                }
                let path_y = row_y + 46.0;
                cp.text(
                    Pos2::new(dl, path_y),
                    Align2::LEFT_CENTER,
                    "数据位置",
                    medium(10.5),
                    pal.text_muted,
                );
                let path = model::state_path().display().to_string();
                cp.text(
                    Pos2::new(dl + 54.0, path_y),
                    Align2::LEFT_CENTER,
                    ellipsize(&cp, &path, mono(10.5), dw - 58.0),
                    mono(10.5),
                    pal.text_secondary,
                );
                y += ABOUT_DATA_H + 16.0;
                cp.text(
                    Pos2::new(x + w * 0.5, y + 12.0),
                    Align2::CENTER_CENTER,
                    format!("时笺 v{} · 用 Rust 与 egui 构建 · 设计致意 PCL", APP_VERSION),
                    regular(10.5),
                    pal.text_muted,
                );
            });

        if open_data {
            let dir = model::state_dir();
            let _ = std::fs::create_dir_all(&dir);
            #[cfg(target_os = "windows")]
            let launched = std::process::Command::new("explorer.exe").arg(&dir).spawn().is_ok();
            #[cfg(not(target_os = "windows"))]
            let launched = false;
            if launched {
                self.push_toast(
                    time,
                    "已在文件资源管理器中打开数据文件夹。",
                    Icon::Layers,
                    ToastTone::Info,
                    None,
                );
            } else {
                self.push_toast(
                    time,
                    format!("未能自动打开文件夹，位置：{}", dir.display()),
                    Icon::Info,
                    ToastTone::Danger,
                    None,
                );
            }
        }
    }
}

fn paint_keycaps(p: &egui::Painter, x: f32, cy: f32, keys: &[&str], pal: &Palette) -> f32 {
    let mut cx = x;
    for (i, key) in keys.iter().enumerate() {
        let w = (text_width(p, key, medium(10.5)) + 14.0).max(24.0);
        let rect = Rect::from_min_size(Pos2::new(cx, cy - 11.0), Vec2::new(w, 22.0));
        paint_keycap(p, rect, key, pal);
        cx += w;
        if i + 1 < keys.len() {
            p.text(
                Pos2::new(cx + 7.0, cy - 0.5),
                Align2::CENTER_CENTER,
                "+",
                medium(9.5),
                pal.text_muted,
            );
            cx += 14.0;
        }
    }
    cx
}

// ===========================================================================
// Headless test support (egui RawInput driven interaction tests)
// ===========================================================================

#[cfg(test)]
impl ShiJianApp {
    pub(crate) fn for_test(state: AppState) -> Self {
        let target = state.theme.resolved_palette();
        Self {
            state,
            filter: Filter::Pending,
            page: Page::Home,
            page_anim: 1.0,
            display: target,
            palette_ready: true,
            now: model::now_ts(),
            last_time: 0.0,
            animating: false,
            tab_x: None,
            card_y: HashMap::new(),
            card_born: HashMap::new(),
            scroll_to_top: false,
            editor: None,
            toast: None,
            dirty_at: None,
            auto_shot: None,
            shot_requested: false,
            shot_requested_at: 0.0,
            ephemeral: true,
            shot_trigger: None,
            pending_shot_path: None,
            toast_action_rect: None,
            last_scroll_offset: 0.0,
            debug_scroll: None,
        }
    }

    pub(crate) fn test_state(&self) -> &AppState {
        &self.state
    }

    pub(crate) fn test_page_name(&self) -> &'static str {
        match self.page {
            Page::Home => "home",
            Page::Theme => "theme",
            Page::About => "about",
        }
    }

    pub(crate) fn test_editor_open(&self) -> bool {
        self.editor.is_some()
    }

    pub(crate) fn test_editor_snapshot(
        &self,
    ) -> Option<(Option<u64>, String, u8, i64, Option<String>)> {
        self.editor.as_ref().map(|e| {
            (
                e.schedule_id,
                e.title.clone(),
                e.weight,
                e.deadline_ts().unwrap_or(0),
                e.error.clone(),
            )
        })
    }

    pub(crate) fn test_toast_action(&self) -> Option<Rect> {
        self.toast_action_rect
    }

    pub(crate) fn test_toast_message(&self) -> Option<String> {
        self.toast.as_ref().map(|t| t.message.clone())
    }

    pub(crate) fn test_filter(&self) -> Filter {
        self.filter
    }

    pub(crate) fn test_scroll_offset(&self) -> f32 {
        self.last_scroll_offset
    }
}

// ===========================================================================
// Toast 通知
// ===========================================================================

impl ShiJianApp {
    fn draw_toast(
        &mut self,
        ctx: &egui::Context,
        pal: &Palette,
        layout: &Layout,
        time: f64,
        dt: f32,
    ) {
        let Some(t0) = self.toast.clone() else {
            self.toast_action_rect = None;
            return;
        };
        let age = (time - t0.born).max(0.0) as f32;
        let intro = ease_out_cubic((age / 0.26).clamp(0.0, 1.0));
        let leave = (t0.remaining / 0.28).clamp(0.0, 1.0);
        let alpha = intro * leave;
        let motion_amt = self.state.theme.motion_amount();
        let screen = layout.screen;
        let content_center = (layout.content.left() + layout.content.right()) * 0.5;
        let offset_x = content_center - screen.center().x;
        let base_y = layout.window.bottom() - 22.0 - screen.bottom();
        let anchor_y = base_y + (1.0 - intro) * 16.0 * motion_amt + (1.0 - leave) * 10.0;

        let mut action_clicked = false;
        let mut body_clicked = false;
        let mut hovered_any = false;

        egui::Area::new(Id::new("toast_layer"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(offset_x, anchor_y))
            .constrain(true)
            .show(ctx, |ui| {
                let mut p = ui.painter().clone();
                let f = medium(12.5);
                let icon = t0.icon;
                let tone = t0.tone;
                let (icon_bg, icon_fg) = match tone {
                    ToastTone::Success => (pal.success_soft, pal.success),
                    ToastTone::Info => (pal.accent_soft, pal.accent_text),
                    ToastTone::Danger => (pal.danger_soft, pal.danger),
                };
                let action_font = medium(11.5);
                let aw = t0
                    .action_label
                    .as_ref()
                    .map(|l| text_width(&p, l, action_font.clone()) + 26.0)
                    .unwrap_or(0.0);
                let max_text_w = (layout.content.width() - 150.0 - aw).max(160.0);
                let msg = ellipsize(&p, &t0.message, f.clone(), max_text_w);
                let tw = text_width(&p, &msg, f.clone());
                let has_action = t0.action_label.is_some();
                let w = 12.0 + 28.0 + 9.0 + tw + if has_action { 12.0 + aw + 12.0 } else { 16.0 };
                let h = 48.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                let resp = ui.interact(rect, Id::new("toast_hit"), Sense::click());
                let action_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - 12.0 - aw, rect.center().y - 15.0),
                    Vec2::new(aw, 30.0),
                );
                self.toast_action_rect = if has_action { Some(action_rect) } else { None };
                let pointer = ctx.input(|i| i.pointer.hover_pos());
                let action_hover = pointer.is_some_and(|q| action_rect.contains(q)) && has_action;
                let resp = if action_hover {
                    resp.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    resp
                };
                hovered_any = resp.hovered() || action_hover;

                p.multiply_opacity(alpha);
                paint_soft_shadow(
                    &p,
                    rect,
                    pal.corner_radius.clamp(11.0, 18.0),
                    Color32::from_rgba_unmultiplied(3, 20, 44, if pal.dark { 150 } else { 64 }),
                    7.0,
                    24.0,
                );
                p.rect_filled(rect, cr(15.0), mix(pal.card, pal.card_hover, 0.65));
                p.rect_stroke(
                    rect,
                    cr(15.0),
                    Stroke::new(1.0_f32, mix(pal.card_border, pal.accent, 0.14)),
                    StrokeKind::Inside,
                );
                let ic = Rect::from_center_size(
                    Pos2::new(rect.left() + 12.0 + 14.0, rect.center().y),
                    Vec2::splat(28.0),
                );
                p.circle_filled(ic.center(), 14.0, icon_bg);
                icons::paint(
                    &p,
                    icon,
                    Rect::from_center_size(ic.center() - Vec2::new(0.0, 0.5), Vec2::splat(15.0)),
                    icon_fg,
                    1.8,
                );
                p.text(
                    Pos2::new(rect.left() + 12.0 + 28.0 + 9.0, rect.center().y - 0.5),
                    Align2::LEFT_CENTER,
                    msg,
                    f,
                    pal.text,
                );
                if let Some(label) = &t0.action_label {
                    if action_hover {
                        p.rect_filled(action_rect, cr(9.0), pal.accent_soft_strong);
                    } else {
                        p.rect_filled(action_rect, cr(9.0), pal.accent_soft);
                    }
                    p.text(
                        action_rect.center() - Vec2::new(0.0, 0.5),
                        Align2::CENTER_CENTER,
                        label,
                        action_font,
                        pal.accent_text,
                    );
                }
                if resp.clicked() {
                    if pointer.is_some_and(|q| action_rect.contains(q)) && has_action {
                        action_clicked = true;
                    } else {
                        body_clicked = true;
                    }
                }
            });

        if action_clicked {
            if let Some(act) = t0.action.clone() {
                self.toast = None;
                self.run_toast_action(act, time);
                return;
            }
        }
        if body_clicked {
            self.toast = None;
            return;
        }
        if let Some(t) = self.toast.as_mut() {
            if hovered_any {
                t.remaining = t.remaining.max(0.7);
            } else {
                t.remaining -= dt;
                if t.remaining <= 0.0 {
                    self.toast = None;
                }
            }
        }
    }
}

// ===========================================================================
// 新建 / 编辑日程弹窗
// ===========================================================================

fn release_editor_focus(ctx: &egui::Context) {
    let title_id = Id::new("editor_title_input");
    let note_id = Id::new("editor_note_input");
    ctx.memory_mut(|m| {
        if m.has_focus(title_id) {
            m.surrender_focus(title_id);
        }
        if m.has_focus(note_id) {
            m.surrender_focus(note_id);
        }
    });
}

fn paint_input_frame(
    p: &egui::Painter,
    rect: Rect,
    pal: &Palette,
    focused: bool,
    error: bool,
    radius: f32,
) {
    if focused || error {
        let ring = if error { pal.danger } else { pal.accent };
        p.rect_stroke(
            rect.expand(3.0),
            cr(radius + 3.0),
            Stroke::new(2.0_f32, fade(ring, if error { 0.22 } else { 0.16 })),
            StrokeKind::Inside,
        );
    }
    p.rect_filled(rect, cr(radius), mix(pal.input_bg, pal.card, 0.22));
    let border = if error {
        pal.danger
    } else if focused {
        pal.accent
    } else {
        pal.input_border
    };
    p.rect_stroke(
        rect,
        cr(radius),
        Stroke::new(if focused || error { 1.5_f32 } else { 1.0_f32 }, border),
        StrokeKind::Inside,
    );
}

fn time_stepper(
    ui: &mut Ui,
    p: &egui::Painter,
    rect: Rect,
    id: Id,
    value: u32,
    pal: &Palette,
    enabled: bool,
) -> i8 {
    let radius = 10.0;
    p.rect_filled(rect, cr(radius), mix(pal.input_bg, pal.card, 0.22));
    p.rect_stroke(rect, cr(radius), Stroke::new(1.0_f32, pal.input_border), StrokeKind::Inside);
    let minus_r = Rect::from_center_size(Pos2::new(rect.left() + 18.0, rect.center().y), Vec2::new(28.0, 30.0));
    let plus_r = Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.center().y), Vec2::new(28.0, 30.0));
    let mr = ui.interact(minus_r, id.with("minus"), if enabled { Sense::click() } else { Sense::hover() });
    let pr = ui.interact(plus_r, id.with("plus"), if enabled { Sense::click() } else { Sense::hover() });
    let mr = if enabled { mr.on_hover_cursor(CursorIcon::PointingHand) } else { mr };
    let pr = if enabled { pr.on_hover_cursor(CursorIcon::PointingHand) } else { pr };
    let mh = ui.ctx().animate_bool_with_time(id.with("m_hov"), mr.hovered() && enabled, 0.12);
    let ph = ui.ctx().animate_bool_with_time(id.with("p_hov"), pr.hovered() && enabled, 0.12);
    if mh > 0.01 {
        p.rect_filled(minus_r, cr(8.0), fade(pal.accent_soft, mh));
    }
    if ph > 0.01 {
        p.rect_filled(plus_r, cr(8.0), fade(pal.accent_soft, ph));
    }
    icons::paint(
        p,
        Icon::Minus,
        Rect::from_center_size(minus_r.center() - Vec2::new(0.0, 0.5), Vec2::splat(13.0)),
        mix(pal.text_secondary, pal.accent_text, mh),
        1.9,
    );
    icons::paint(
        p,
        Icon::Plus,
        Rect::from_center_size(plus_r.center() - Vec2::new(0.0, 0.5), Vec2::splat(13.0)),
        mix(pal.text_secondary, pal.accent_text, ph),
        1.9,
    );
    p.text(
        Pos2::new(rect.center().x, rect.center().y - 0.5),
        Align2::CENTER_CENTER,
        format!("{:02}", value),
        mono_bold(14.5),
        pal.text,
    );
    if mr.clicked() && enabled {
        -1
    } else if pr.clicked() && enabled {
        1
    } else {
        0
    }
}

impl ShiJianApp {
    fn draw_editor(
        &mut self,
        ctx: &egui::Context,
        pal: &Palette,
        layout: &Layout,
        time: f64,
        _dt: f32,
    ) {
        if self.editor.is_none() {
            return;
        }
        let base = self.modal_rect(layout);
        let now = self.now;
        let motion_amt = self.state.theme.motion_amount();
        let title_id = Id::new("editor_title_input");
        let note_id = Id::new("editor_note_input");
        let mut save_clicked = false;
        let mut close_clicked = false;
        let mut backdrop_clicked = false;

        egui::Area::new(Id::new("editor_layer"))
            .order(Order::Foreground)
            .fixed_pos(layout.screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                let Some(ed) = self.editor.as_mut() else {
                    return;
                };
                let anim = ed.anim.clamp(0.0, 1.0);
                let ease = ease_out_cubic(anim);
                let slide = (1.0 - ease) * 26.0 * motion_amt;
                let shake = if let Some(at) = ed.shake_at {
                    let t = (time - at) as f32;
                    if (0.0..0.38).contains(&t) {
                        (t * 42.0).sin() * 7.5 * (1.0 - t / 0.38) * motion_amt
                    } else {
                        ed.shake_at = None;
                        0.0
                    }
                } else {
                    0.0
                };
                let panel = base.translate(Vec2::new(shake, slide));
                let interactive = !ed.closing && ed.anim > 0.55;

                let _ = ui.allocate_exact_size(layout.screen.size(), Sense::hover());
                ui.set_clip_rect(layout.screen);
                let full_p = ui.painter().clone();
                let bg_resp = ui.interact(layout.screen, Id::new("editor_backdrop"), Sense::click());
                full_p.rect_filled(layout.screen, 0.0, fade(pal.overlay, ease));
                ui.set_opacity(ease);
                let p = ui.painter().clone();

                let radius = (pal.corner_radius + 2.0).clamp(12.0, 24.0);
                paint_soft_shadow(
                    &p,
                    panel,
                    radius,
                    Color32::from_rgba_unmultiplied(3, 18, 40, if pal.dark { 170 } else { 88 }),
                    18.0,
                    48.0,
                );
                p.rect_filled(panel, cr(radius), mix(pal.card, pal.card_hover, 0.72));
                p.rect_stroke(
                    panel,
                    cr(radius),
                    Stroke::new(1.0_f32, mix(pal.card_border, pal.accent, 0.15)),
                    StrokeKind::Inside,
                );
                // Panel-level click blocker so clicks on blank panel areas never
                // count as a backdrop click.
                let _panel_hit = ui.interact(panel, Id::new("editor_panel_hit"), Sense::click());
                if bg_resp.clicked() && interactive {
                    let inside = ctx
                        .input(|i| i.pointer.interact_pos())
                        .is_some_and(|pos| panel.contains(pos));
                    if !inside {
                        backdrop_clicked = true;
                    }
                }

                let top = panel.top();
                let left = panel.left();
                let right = panel.right();
                let lx = left + 28.0;
                let right_w = 360.0_f32.min(panel.width() - 120.0);
                let rx = right - 28.0 - right_w;
                let left_w = (rx - 28.0 - lx).max(220.0);

                // ---- Header -------------------------------------------------
                let is_edit = ed.schedule_id.is_some();
                let head_icon = Rect::from_min_size(Pos2::new(lx, top + 24.0), Vec2::splat(42.0));
                p.rect_filled(head_icon, cr(12.0), pal.accent_soft);
                p.rect_stroke(
                    head_icon,
                    cr(12.0),
                    Stroke::new(1.0_f32, with_alpha(pal.accent, 34)),
                    StrokeKind::Inside,
                );
                icons::paint(
                    &p,
                    if is_edit { Icon::Pencil } else { Icon::Plus },
                    Rect::from_center_size(head_icon.center() - Vec2::new(0.0, 0.5), Vec2::splat(21.0)),
                    pal.accent_text,
                    1.9,
                );
                p.text(
                    Pos2::new(lx + 56.0, top + 36.0),
                    Align2::LEFT_CENTER,
                    if is_edit { "编辑日程" } else { "新建日程" },
                    bold(21.0),
                    pal.text,
                );
                p.text(
                    Pos2::new(lx + 56.0, top + 59.0),
                    Align2::LEFT_CENTER,
                    if is_edit {
                        "修改名称、截止时间或权重，保存后立即生效。"
                    } else {
                        "给重要的事，定一个清晰的截止时间。"
                    },
                    regular(12.0),
                    pal.text_secondary,
                );
                let close_rect = Rect::from_center_size(Pos2::new(right - 44.0, top + 42.0), Vec2::splat(34.0));
                let close_id = Id::new("editor_close_x");
                let close_resp = ui.interact(
                    close_rect,
                    close_id,
                    if interactive { Sense::click() } else { Sense::hover() },
                );
                let close_resp = if interactive {
                    close_resp.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    close_resp
                };
                let ch = ui.ctx().animate_bool_with_time(
                    close_id.with("hov"),
                    close_resp.hovered() && interactive,
                    0.12,
                );
                if ch > 0.01 {
                    p.rect_filled(close_rect, cr(9.0), fade(pal.track, ch));
                }
                icons::paint(
                    &p,
                    Icon::X,
                    Rect::from_center_size(close_rect.center() - Vec2::new(0.0, 0.5), Vec2::splat(16.0)),
                    mix(pal.text_secondary, pal.text, ch),
                    1.9,
                );
                if close_resp.clicked() && interactive {
                    close_clicked = true;
                }
                p.line_segment(
                    [Pos2::new(left + 28.0, top + 82.0), Pos2::new(right - 28.0, top + 82.0)],
                    Stroke::new(1.0_f32, pal.divider),
                );

                // Focus the title when a new schedule dialog opens.
                if interactive && ed.focus_title && !ed.title_focus_done {
                    ctx.memory_mut(|m| m.request_focus(title_id));
                    ed.title_focus_done = true;
                }
                let title_focused = ctx.memory(|m| m.has_focus(title_id));

                // ---- Title --------------------------------------------------
                p.text(
                    Pos2::new(lx, top + 103.0),
                    Align2::LEFT_CENTER,
                    "日程名称",
                    medium(11.5),
                    pal.text_secondary,
                );
                p.text(
                    Pos2::new(lx + left_w, top + 103.0),
                    Align2::RIGHT_CENTER,
                    "必填 · 最多 48 字",
                    regular(10.5),
                    pal.text_muted,
                );
                let title_rect = Rect::from_min_size(Pos2::new(lx, top + 116.0), Vec2::new(left_w, 46.0));
                paint_input_frame(&p, title_rect, pal, title_focused, ed.error_title, 11.0);
                let title_edit = egui::TextEdit::singleline(&mut ed.title)
                    .id(title_id)
                    .frame(false)
                    .margin(egui::Margin::symmetric(14, 11))
                    .desired_width(f32::INFINITY)
                    .char_limit(48)
                    .font(medium(14.5))
                    .text_color(pal.text)
                    .hint_text(
                        RichText::new("例如：完成课程设计终稿")
                            .font(regular(14.0))
                            .color(pal.text_muted),
                    )
                    .interactive(interactive);
                let title_resp = ui.put(title_rect, title_edit);
                if title_resp.changed() {
                    ed.error_title = false;
                    ed.error = None;
                }
                if ed.error_title {
                    let msg = ed.error.clone().unwrap_or_else(|| "给这条日程起个名字吧。".to_string());
                    p.text(
                        Pos2::new(lx, top + 174.0),
                        Align2::LEFT_CENTER,
                        ellipsize(&p, &msg, regular(11.5), left_w),
                        regular(11.5),
                        pal.danger,
                    );
                } else {
                    p.text(
                        Pos2::new(lx, top + 174.0),
                        Align2::LEFT_CENTER,
                        "写一个一眼就能认出的名字，之后在列表里也能快速找到它。",
                        regular(11.5),
                        pal.text_muted,
                    );
                }

                // ---- Note ---------------------------------------------------
                p.text(
                    Pos2::new(lx, top + 200.0),
                    Align2::LEFT_CENTER,
                    "备注（可选）",
                    medium(11.5),
                    pal.text_secondary,
                );
                let note_rect = Rect::from_min_size(Pos2::new(lx, top + 212.0), Vec2::new(left_w, 76.0));
                let note_focused = ctx.memory(|m| m.has_focus(note_id));
                paint_input_frame(&p, note_rect, pal, note_focused, false, 11.0);
                let note_edit = egui::TextEdit::multiline(&mut ed.note)
                    .id(note_id)
                    .frame(false)
                    .margin(egui::Margin::symmetric(14, 10))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .char_limit(140)
                    .font(regular(13.5))
                    .text_color(pal.text)
                    .hint_text(
                        RichText::new("补充一点上下文：需要准备什么、在哪里见面……")
                            .font(regular(13.0))
                            .color(pal.text_muted),
                    )
                    .interactive(interactive);
                let _ = ui.put(note_rect, note_edit);

                // ---- Weight -------------------------------------------------
                p.text(
                    Pos2::new(lx, top + 313.0),
                    Align2::LEFT_CENTER,
                    "权重",
                    medium(11.5),
                    pal.text_secondary,
                );
                let w_desc = format!("{} · {} / 10", model::weight_label(ed.weight), ed.weight);
                p.text(
                    Pos2::new(lx + left_w, top + 313.0),
                    Align2::RIGHT_CENTER,
                    w_desc,
                    medium(12.0),
                    pal.accent_text,
                );
                let weight_rect = Rect::from_min_size(Pos2::new(lx, top + 330.0), Vec2::new(left_w, 28.0));
                let w_t = (ed.weight as f32 - 1.0) / 9.0;
                let w_changed = drag_slider(
                    ui,
                    weight_rect,
                    Id::new("editor_weight_slider"),
                    w_t,
                    0.0,
                    1.0,
                    SliderTrack::Solid(pal.track),
                    Some(pal.accent),
                    pal.card_hover,
                    pal.accent,
                    pal.accent,
                    interactive,
                );
                if let Some(t) = w_changed {
                    ed.weight = (1.0 + t * 9.0).round().clamp(1.0, 10.0) as u8;
                }
                for i in 1..=10u8 {
                    let x = lx + 10.0 + (left_w - 20.0) * (i as f32 - 1.0) / 9.0;
                    let active = i == ed.weight;
                    p.circle_filled(
                        Pos2::new(x, top + 365.0),
                        if active { 3.0 } else { 1.8 },
                        if active {
                            pal.accent
                        } else {
                            with_alpha(pal.text_muted, 95)
                        },
                    );
                }
                p.text(
                    Pos2::new(lx, top + 385.0),
                    Align2::LEFT_CENTER,
                    "权重越高，在按权重排序时越靠前；1 为轻量，10 为关键。",
                    regular(10.5),
                    pal.text_muted,
                );

                // Gentle tip box.
                let tip = Rect::from_min_size(Pos2::new(lx, top + 438.0), Vec2::new(left_w, 74.0));
                p.rect_filled(tip, cr(12.0), mix(pal.card_hover, pal.accent_soft, 0.42));
                p.rect_stroke(tip, cr(12.0), Stroke::new(1.0_f32, pal.divider), StrokeKind::Inside);
                icons::paint(
                    &p,
                    Icon::Sparkles,
                    Rect::from_center_size(Pos2::new(tip.left() + 21.0, tip.top() + 21.0), Vec2::splat(15.0)),
                    pal.accent_text,
                    1.65,
                );
                p.text(
                    Pos2::new(tip.left() + 34.0, tip.top() + 21.0),
                    Align2::LEFT_CENTER,
                    "从容小提示",
                    medium(11.5),
                    pal.accent_text,
                );
                draw_wrapped(
                    &p,
                    Pos2::new(tip.left() + 16.0, tip.top() + 38.0),
                    "把高权重留给真正重要的事。逾期日程不会消失，会一直在这里等你处理。",
                    regular(11.0),
                    pal.text_secondary,
                    tip.width() - 32.0,
                );

                // ---- Right column: due date ---------------------------------
                p.text(
                    Pos2::new(rx, top + 104.0),
                    Align2::LEFT_CENTER,
                    "截止时间",
                    medium(11.5),
                    pal.text_secondary,
                );
                let preview_ts = ed.deadline_ts();
                if let Some(ts) = preview_ts {
                    let overdue = ts < now;
                    let rel = model::relative_summary(ts, now);
                    p.text(
                        Pos2::new(rx + right_w, top + 104.0),
                        Align2::RIGHT_CENTER,
                        ellipsize(&p, &rel, medium(10.5), 170.0),
                        medium(10.5),
                        if overdue { pal.danger } else { pal.accent_text },
                    );
                    let full = model::format_full_datetime(ts);
                    p.text(
                        Pos2::new(rx, top + 128.0),
                        Align2::LEFT_CENTER,
                        ellipsize(&p, &full, bold(15.5), right_w),
                        bold(15.5),
                        pal.text,
                    );
                } else {
                    p.text(
                        Pos2::new(rx, top + 128.0),
                        Align2::LEFT_CENTER,
                        "请选择有效的截止时间",
                        bold(15.0),
                        pal.danger,
                    );
                }

                // ---- Calendar -----------------------------------------------
                let cal = Rect::from_min_size(Pos2::new(rx, top + 146.0), Vec2::new(right_w, 286.0));
                p.rect_filled(cal, cr(14.0), mix(pal.input_bg, pal.card, 0.30));
                p.rect_stroke(cal, cr(14.0), Stroke::new(1.0_f32, pal.input_border), StrokeKind::Inside);
                let view_year = ed.view_year;
                let view_month = ed.view_month;
                let selected_date = ed.date;
                let today = model::local_from_ts(now).date();
                p.text(
                    Pos2::new(cal.left() + 16.0, cal.top() + 23.0),
                    Align2::LEFT_CENTER,
                    format!("{}年{}月", view_year, view_month),
                    bold(14.5),
                    pal.text,
                );
                // "Today" shortcut.
                let today_btn = Rect::from_min_size(Pos2::new(cal.left() + 106.0, cal.top() + 11.0), Vec2::new(38.0, 24.0));
                let today_id = Id::new("cal_today_btn");
                let today_resp = ui.interact(today_btn, today_id, if interactive { Sense::click() } else { Sense::hover() });
                let today_resp = if interactive {
                    today_resp.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    today_resp
                };
                let th = ui.ctx().animate_bool_with_time(today_id.with("hov"), today_resp.hovered() && interactive, 0.12);
                if th > 0.01 {
                    p.rect_filled(today_btn, cr(8.0), fade(pal.accent_soft, th));
                }
                p.text(
                    today_btn.center() - Vec2::new(0.0, 0.5),
                    Align2::CENTER_CENTER,
                    "今天",
                    medium(10.5),
                    mix(pal.text_secondary, pal.accent_text, th),
                );
                // Prev / next month.
                let next_c = Pos2::new(cal.right() - 16.0 - 14.0, cal.top() + 23.0);
                let prev_c = Pos2::new(next_c.x - 34.0, next_c.y);
                let mut nav_delta = 0i32;
                let jump_today = today_resp.clicked() && interactive;
                for (which, center, icon) in [(0u8, prev_c, Icon::ChevronLeft), (1u8, next_c, Icon::ChevronRight)] {
                    let nr = Rect::from_center_size(center, Vec2::splat(28.0));
                    let nid = Id::new(("cal_nav", which));
                    let nresp = ui.interact(nr, nid, if interactive { Sense::click() } else { Sense::hover() });
                    let nresp = if interactive {
                        nresp.on_hover_cursor(CursorIcon::PointingHand)
                    } else {
                        nresp
                    };
                    let nh = ui.ctx().animate_bool_with_time(nid.with("hov"), nresp.hovered() && interactive, 0.12);
                    if nh > 0.01 {
                        p.rect_filled(nr, cr(8.0), fade(pal.track, nh));
                    }
                    icons::paint(
                        &p,
                        icon,
                        Rect::from_center_size(center - Vec2::new(0.0, 0.5), Vec2::splat(15.0)),
                        mix(pal.text_secondary, pal.text, nh),
                        1.9,
                    );
                    if nresp.clicked() && interactive {
                        nav_delta = if which == 0 { -1 } else { 1 };
                    }
                }
                // Weekday header.
                let grid_x = cal.left() + 12.0;
                let cell_w = (cal.width() - 24.0) / 7.0;
                let week_names = ["一", "二", "三", "四", "五", "六", "日"];
                for (c, name) in week_names.iter().enumerate() {
                    p.text(
                        Pos2::new(grid_x + cell_w * (c as f32 + 0.5), cal.top() + 57.0),
                        Align2::CENTER_CENTER,
                        *name,
                        medium(10.5),
                        if c >= 5 { pal.text_secondary } else { pal.text_muted },
                    );
                }
                // Day grid (6 rows, Monday-first).
                let grid = model::month_calendar(view_year, view_month);
                let cal_ease = ease_out_cubic(ed.cal_anim);
                let grid_dx = (1.0 - cal_ease) * ed.cal_dir * 12.0;
                let mut picked_day: Option<u32> = None;
                for (r, week) in grid.iter().enumerate() {
                    for (c, maybe_day) in week.iter().enumerate() {
                        let Some(day) = *maybe_day else {
                            continue;
                        };
                        let center = Pos2::new(
                            grid_x + cell_w * (c as f32 + 0.5) + grid_dx,
                            cal.top() + 73.0 + r as f32 * 31.0 + 15.0,
                        );
                        let cell = Rect::from_center_size(center, Vec2::new(cell_w - 4.0, 28.0));
                        let did = Id::new(("cal_day", day));
                        let dresp = ui.interact(cell, did, if interactive { Sense::click() } else { Sense::hover() });
                        let dresp = if interactive {
                            dresp.on_hover_cursor(CursorIcon::PointingHand)
                        } else {
                            dresp
                        };
                        let dh = ui.ctx().animate_bool_with_time(did.with("hov"), dresp.hovered() && interactive, 0.10);
                        let is_selected = selected_date.year() == view_year
                            && selected_date.month() == view_month
                            && selected_date.day() == day;
                        let is_today = today.year() == view_year && today.month() == view_month && today.day() == day;
                        if is_selected {
                            paint_soft_shadow(
                                &p,
                                cell.shrink(1.0),
                                9.0,
                                fade(pal.accent, 60.0 * cal_ease),
                                2.0,
                                8.0,
                            );
                            p.rect_filled(cell, cr(9.0), fade(pal.accent, cal_ease));
                        } else if dh > 0.01 {
                            p.rect_filled(cell, cr(9.0), fade(pal.accent_soft, dh * cal_ease));
                        }
                        if is_today && !is_selected {
                            p.rect_stroke(
                                cell,
                                cr(9.0),
                                Stroke::new(1.2_f32, fade(pal.accent, 0.62 * cal_ease)),
                                StrokeKind::Inside,
                            );
                        }
                        let col = if is_selected {
                            fade(pal.on_accent, cal_ease)
                        } else if is_today {
                            fade(pal.accent_text, cal_ease)
                        } else {
                            fade(pal.text, cal_ease)
                        };
                        p.text(
                            center - Vec2::new(0.0, 0.5),
                            Align2::CENTER_CENTER,
                            day.to_string(),
                            if is_selected { medium(12.5) } else { regular(12.5) },
                            col,
                        );
                        if dresp.clicked() && interactive {
                            picked_day = Some(day);
                        }
                    }
                }
                if nav_delta != 0 {
                    let (ny, nm) = model::shift_month(view_year, view_month, nav_delta);
                    ed.view_year = ny;
                    ed.view_month = nm;
                    ed.cal_anim = 0.0;
                    ed.cal_dir = nav_delta as f32;
                }
                if jump_today {
                    ed.date = today;
                    ed.view_year = today.year();
                    ed.view_month = today.month();
                    ed.cal_anim = 0.0;
                    ed.cal_dir = 0.0;
                    ed.error = None;
                }
                if let Some(day) = picked_day {
                    if let Some(date) = NaiveDate::from_ymd_opt(view_year, view_month, day) {
                        ed.date = date;
                        ed.error = None;
                    }
                }

                // ---- Time controls ------------------------------------------
                let time_y = top + 444.0;
                p.text(
                    Pos2::new(rx, time_y + 19.0),
                    Align2::LEFT_CENTER,
                    "时间",
                    medium(11.5),
                    pal.text_secondary,
                );
                let hour_rect = Rect::from_min_size(Pos2::new(rx + 48.0, time_y), Vec2::new(112.0, 38.0));
                let minute_rect = Rect::from_min_size(Pos2::new(rx + 190.0, time_y), Vec2::new(112.0, 38.0));
                let hd = time_stepper(ui, &p, hour_rect, Id::new("ed_hour"), ed.hour, pal, interactive);
                let md = time_stepper(ui, &p, minute_rect, Id::new("ed_minute"), ed.minute, pal, interactive);
                p.text(
                    Pos2::new(rx + 175.0, time_y + 18.5),
                    Align2::CENTER_CENTER,
                    ":",
                    bold(17.0),
                    pal.text_secondary,
                );
                p.text(
                    Pos2::new(rx + right_w, time_y + 19.0),
                    Align2::RIGHT_CENTER,
                    "24 小时制",
                    regular(10.0),
                    pal.text_muted,
                );
                if hd != 0 {
                    ed.hour = ((ed.hour as i32 + hd as i32).rem_euclid(24)) as u32;
                    ed.error = None;
                }
                if md != 0 {
                    ed.minute = ((ed.minute as i32 + md as i32).rem_euclid(60)) as u32;
                    ed.error = None;
                }

                // ---- Quick presets ------------------------------------------
                let quick_y = top + 493.0;
                let quicks = [
                    (QuickDeadline::InOneHour, "1 小时后"),
                    (QuickDeadline::Tonight, "今晚 21:00"),
                    (QuickDeadline::TomorrowMorning, "明天 09:00"),
                    (QuickDeadline::NextMonday, "下周一 09:00"),
                ];
                let qf = regular(10.5);
                let widths: Vec<f32> = quicks
                    .iter()
                    .map(|(_, label)| text_width(&p, label, qf.clone()) + 20.0)
                    .collect();
                let sum_w: f32 = widths.iter().sum();
                let qgap = ((right_w - sum_w) / 3.0).clamp(4.0, 9.0);
                let mut qx = rx;
                let mut quick_pick: Option<QuickDeadline> = None;
                for (i, (q, label)) in quicks.iter().enumerate() {
                    let qr = Rect::from_min_size(Pos2::new(qx, quick_y), Vec2::new(widths[i], 28.0));
                    qx += widths[i] + qgap;
                    let qid = Id::new(("quick_deadline", i));
                    let qr_resp = ui.interact(qr, qid, if interactive { Sense::click() } else { Sense::hover() });
                    let qr_resp = if interactive {
                        qr_resp.on_hover_cursor(CursorIcon::PointingHand)
                    } else {
                        qr_resp
                    };
                    let qh = ui.ctx().animate_bool_with_time(qid.with("hov"), qr_resp.hovered() && interactive, 0.12);
                    p.rect_filled(qr, cr(9.0), mix(pal.card, pal.accent_soft, 0.20 + 0.72 * qh));
                    p.rect_stroke(
                        qr,
                        cr(9.0),
                        Stroke::new(1.0_f32, mix(pal.input_border, pal.accent, 0.6 * qh)),
                        StrokeKind::Inside,
                    );
                    p.text(
                        qr.center() - Vec2::new(0.0, 0.5),
                        Align2::CENTER_CENTER,
                        *label,
                        qf.clone(),
                        mix(pal.text_secondary, pal.accent_text, qh),
                    );
                    if qr_resp.clicked() && interactive {
                        quick_pick = Some(*q);
                    }
                }
                if let Some(q) = quick_pick {
                    let ts = model::quick_deadline(q, now);
                    ed.set_deadline(ts);
                    ed.cal_anim = 0.0;
                    ed.cal_dir = 0.0;
                    ed.error = None;
                }

                // ---- Footer -------------------------------------------------
                p.line_segment(
                    [Pos2::new(left + 28.0, top + 546.0), Pos2::new(right - 28.0, top + 546.0)],
                    Stroke::new(1.0_f32, pal.divider),
                );
                let save_rect = Rect::from_min_size(Pos2::new(right - 28.0 - 124.0, top + 564.0), Vec2::new(124.0, 40.0));
                let cancel_rect = Rect::from_min_size(Pos2::new(save_rect.left() - 10.0 - 88.0, top + 564.0), Vec2::new(88.0, 40.0));
                // Hint / validation.
                let hint_color;
                let hint_text: String = if let Some(err) = ed.error.as_ref().filter(|_| !ed.error_title) {
                    hint_color = pal.danger;
                    err.clone()
                } else if preview_ts.is_some_and(|ts| ts < now) {
                    hint_color = pal.warning;
                    "所选截止时间早于当前时刻，保存后将显示为已逾期。".to_string()
                } else {
                    hint_color = pal.text_muted;
                    "按 Ctrl + Enter 也可以保存；Esc 可以随时取消。".to_string()
                };
                let hint_w = (cancel_rect.left() - (left + 28.0) - 16.0).max(120.0);
                p.text(
                    Pos2::new(left + 28.0, top + 584.0),
                    Align2::LEFT_CENTER,
                    ellipsize(&p, &hint_text, regular(11.5), hint_w),
                    regular(11.5),
                    hint_color,
                );

                // Cancel button.
                let cancel_id = Id::new("editor_cancel_btn");
                let cancel_resp = ui.interact(cancel_rect, cancel_id, if interactive { Sense::click() } else { Sense::hover() });
                let cancel_resp = if interactive {
                    cancel_resp.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    cancel_resp
                };
                let chov = ui.ctx().animate_bool_with_time(cancel_id.with("hov"), cancel_resp.hovered() && interactive, 0.14);
                let cfill = mix(mix(pal.card, pal.card_hover, 0.6), pal.track, 0.65 * chov);
                p.rect_filled(cancel_rect, cr(11.0), cfill);
                p.rect_stroke(
                    cancel_rect,
                    cr(11.0),
                    Stroke::new(1.0_f32, mix(pal.card_border, pal.text_secondary, 0.45 * chov)),
                    StrokeKind::Inside,
                );
                p.text(
                    cancel_rect.center() - Vec2::new(0.0, 0.5),
                    Align2::CENTER_CENTER,
                    "取消",
                    medium(13.0),
                    mix(pal.text_secondary, pal.text, chov),
                );
                if cancel_resp.clicked() && interactive {
                    close_clicked = true;
                }

                // Save button.
                let save_id = Id::new("editor_save_btn");
                let save_resp = ui.interact(save_rect, save_id, if interactive { Sense::click() } else { Sense::hover() });
                let save_resp = if interactive {
                    save_resp.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    save_resp
                };
                let save_resp = if interactive {
                    hover_tip(save_resp, "保存日程（Ctrl + Enter）", pal)
                } else {
                    save_resp
                };
                let shov = ui.ctx().animate_bool_with_time(save_id.with("hov"), save_resp.hovered() && interactive, 0.14);
                if shov > 0.01 {
                    paint_soft_shadow(
                        &p,
                        save_rect,
                        11.0,
                        with_alpha(pal.accent, (58.0 * shov) as u8),
                        4.0,
                        14.0,
                    );
                }
                let pressed = save_resp.is_pointer_button_down_on();
                let sfill = if pressed {
                    mix(mix(pal.accent, pal.accent_hover, shov), pal.accent_pressed, 0.55)
                } else {
                    mix(pal.accent, pal.accent_hover, shov)
                };
                p.rect_filled(save_rect, cr(11.0), sfill);
                let sf = medium(13.5);
                let stw = text_width(&p, "保存日程", sf.clone());
                let sgw = 16.0 + 8.0 + stw;
                let ssx = save_rect.center().x - sgw * 0.5;
                icons::paint(
                    &p,
                    Icon::Check,
                    Rect::from_center_size(Pos2::new(ssx + 8.0, save_rect.center().y - 0.5), Vec2::splat(15.0)),
                    pal.on_accent,
                    2.1,
                );
                p.text(
                    Pos2::new(ssx + 24.0, save_rect.center().y - 0.5),
                    Align2::LEFT_CENTER,
                    "保存日程",
                    sf,
                    pal.on_accent,
                );
                if save_resp.clicked() && interactive {
                    save_clicked = true;
                }
            });

        if save_clicked {
            release_editor_focus(ctx);
            self.try_save_editor(time);
        } else if close_clicked || backdrop_clicked {
            release_editor_focus(ctx);
            if let Some(ed) = self.editor.as_mut() {
                if !ed.closing {
                    ed.closing = true;
                    ed.shake_at = None;
                    self.animating = true;
                }
            }
        }
    }
}
