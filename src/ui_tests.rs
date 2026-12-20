//! Headless end-to-end interaction tests.
//!
//! These drive the exact production UI through `egui::Context::run` with raw
//! pointer / keyboard / text events, so hit-testing, animations (over egui
//! time), modal focus, drag sliders, sorting, theme switching and toast undo
//! are all exercised without needing a window or desktop input.

use eframe::egui::{
    self, Event, Key, LayerId, Modifiers, MouseWheelUnit, Painter, PointerButton, Pos2, RawInput,
    Rect, Vec2,
};
use chrono::{Datelike, Timelike};

use crate::app::ShiJianApp;
use crate::model::{self, AppState, Filter, SortMode};
use crate::theme::{MotionLevel, ThemeSettings};
use crate::widgets::{regular, text_width};

const W: f32 = 1220.0;
const H: f32 = 780.0;

struct Harness {
    ctx: egui::Context,
    app: ShiJianApp,
    t: f64,
    w: f32,
    h: f32,
    pointer: Pos2,
    commands: Vec<String>,
}

impl Harness {
    fn new(state: AppState) -> Self {
        Self::with_height(state, H)
    }

    fn with_height(state: AppState, h: f32) -> Self {
        let ctx = egui::Context::default();
        crate::setup_fonts(&ctx);
        crate::setup_style(&ctx);
        let app = ShiJianApp::for_test(state);
        let mut harn = Self {
            ctx,
            app,
            t: 1.0,
            w: W,
            h,
            pointer: Pos2::new(-100.0, -100.0),
            commands: Vec::new(),
        };
        harn.idle(4);
        harn
    }

    fn screen_rect(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(self.w, self.h))
    }

    fn step(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(self.screen_rect()),
            time: Some(self.t),
            events,
            focused: true,
            ..Default::default()
        };
        let ctx = &self.ctx;
        let app = &mut self.app;
        let out = ctx.run(input, |ctx| app.update_inner(ctx));
        for vp in out.viewport_output.values() {
            for cmd in &vp.commands {
                let label = match cmd {
                    egui::ViewportCommand::Minimized(v) => format!("minimized:{v}"),
                    egui::ViewportCommand::Maximized(v) => format!("maximized:{v}"),
                    egui::ViewportCommand::Close => "close".to_string(),
                    egui::ViewportCommand::StartDrag => "start_drag".to_string(),
                    egui::ViewportCommand::BeginResize(d) => format!("resize:{d:?}"),
                    other => format!("{other:?}"),
                };
                self.commands.push(label);
            }
        }
        self.t += 1.0 / 60.0;
    }

    fn step_mod(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        let input = RawInput {
            screen_rect: Some(self.screen_rect()),
            time: Some(self.t),
            events,
            focused: true,
            modifiers,
            ..Default::default()
        };
        let ctx = &self.ctx;
        let app = &mut self.app;
        let out = ctx.run(input, |ctx| app.update_inner(ctx));
        for vp in out.viewport_output.values() {
            for cmd in &vp.commands {
                let label = match cmd {
                    egui::ViewportCommand::Minimized(v) => format!("minimized:{v}"),
                    egui::ViewportCommand::Maximized(v) => format!("maximized:{v}"),
                    egui::ViewportCommand::Close => "close".to_string(),
                    egui::ViewportCommand::StartDrag => "start_drag".to_string(),
                    egui::ViewportCommand::BeginResize(d) => format!("resize:{d:?}"),
                    other => format!("{other:?}"),
                };
                self.commands.push(label);
            }
        }
        self.t += 1.0 / 60.0;
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.step(Vec::new());
        }
    }

    fn move_to(&mut self, x: f32, y: f32) {
        self.pointer = Pos2::new(x, y);
        self.step(vec![Event::PointerMoved(self.pointer)]);
    }

    fn clear_commands(&mut self) {
        self.commands.clear();
    }

    /// A real press + release at a point, across separate frames.
    fn click_n(&mut self, x: f32, y: f32, idle_frames: usize) {
        self.move_to(x, y);
        self.step(vec![
            Event::PointerMoved(self.pointer),
            Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ]);
        self.step(vec![Event::PointerButton {
            pos: self.pointer,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        self.idle(idle_frames);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.click_n(x, y, 16);
    }

    fn drag(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.move_to(x1, y1);
        self.step(vec![
            Event::PointerMoved(self.pointer),
            Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ]);
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let p = Pos2::new(x1 + (x2 - x1) * t, y1 + (y2 - y1) * t);
            self.pointer = p;
            self.step(vec![Event::PointerMoved(p)]);
        }
        self.step(vec![Event::PointerButton {
            pos: self.pointer,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        self.idle(8);
    }

    fn key_mod(&mut self, key: Key, modifiers: Modifiers) {
        self.step_mod(
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            modifiers,
        );
        self.step_mod(
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            }],
            modifiers,
        );
        self.step(Vec::new());
    }

    fn key(&mut self, key: Key) {
        self.key_mod(key, Modifiers::NONE);
        self.idle(8);
    }

    fn text(&mut self, s: &str) {
        self.step(vec![Event::Text(s.to_string())]);
        self.idle(4);
    }

    fn ctrl(&mut self, key: Key) {
        self.key_mod(key, Modifiers::COMMAND);
        self.idle(8);
    }

    fn wheel(&mut self, x: f32, y: f32, delta_y: f32, times: usize) {
        self.move_to(x, y);
        for _ in 0..times {
            self.step(vec![Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: Vec2::new(0.0, delta_y),
                modifiers: Modifiers::NONE,
            }]);
            self.idle(2);
        }
        self.idle(8);
    }

    fn painter(&self) -> Painter {
        Painter::new(
            self.ctx.clone(),
            LayerId::background(),
            self.screen_rect(),
        )
    }

    /// Center of one of the four quick-deadline chips in the modal.
    fn quick_chip(&self, idx: usize) -> Pos2 {
        let p = self.painter();
        let f = regular(10.5);
        let labels = ["1 小时后", "今晚 21:00", "明天 09:00", "下周一 09:00"];
        let widths: Vec<f32> = labels
            .iter()
            .map(|l| text_width(&p, l, f.clone()) + 20.0)
            .collect();
        let sum: f32 = widths.iter().sum();
        let gap = ((360.0 - sum) / 3.0).clamp(4.0, 9.0);
        let mut x = 672.0;
        for i in 0..idx {
            x += widths[i] + gap;
        }
        Pos2::new(x + widths[idx] * 0.5, 586.0)
    }

    fn editor_open(&self) -> bool {
        self.app.test_editor_open()
    }
}

fn now() -> i64 {
    model::now_ts()
}

fn demo() -> AppState {
    model::new_demo(now())
}

fn pending_sorted(state: &AppState) -> Vec<u64> {
    state.visible_ids(Filter::Pending, now())
}

// ===========================================================================

#[test]
fn create_schedule_with_cta_title_weight_quick_date_and_validation() {
    let mut h = Harness::new(demo());
    let before = h.app.test_state().schedules.len();
    assert_eq!(before, 6);

    // First try saving an empty title by clicking the outlined sidebar CTA.
    h.click(174.0, 714.0);
    h.idle(16);
    assert!(h.editor_open(), "sidebar CTA should open the new-schedule modal");
    // Save with empty title -> validation error, modal stays open, nothing added.
    h.click(970.0, 663.0);
    h.idle(8);
    assert!(h.editor_open(), "modal stays open after empty-title validation");
    let (_, _, _, _, err) = h.app.test_editor_snapshot().unwrap();
    assert!(err.as_deref().unwrap_or("").contains("名字"), "title error shown: {err:?}");
    assert_eq!(h.app.test_state().schedules.len(), before);

    // Typing a title clears the error and fills the focused field.
    h.text("完成 Rust 项目验收");
    h.idle(4);
    let (_, title, _, _, err) = h.app.test_editor_snapshot().unwrap();
    assert_eq!(title, "完成 Rust 项目验收");
    assert!(err.is_none(), "typing clears the error");

    // Drag/click the weight slider to 8: inner track x 198..634 at y 423.
    h.click(537.0, 423.0);
    h.idle(4);
    let (_, _, weight, _, _) = h.app.test_editor_snapshot().unwrap();
    assert_eq!(weight, 8, "clicking weight slider sets weight 8");

    // Quick deadline "明天 09:00".
    let chip = h.quick_chip(2);
    h.click(chip.x, chip.y);
    h.idle(6);
    let (_, _, _, deadline, _) = h.app.test_editor_snapshot().unwrap();
    let dl = model::local_from_ts(deadline);
    assert_eq!((dl.hour(), dl.minute()), (9, 0), "quick deadline sets 09:00");

    // Save.
    h.click(970.0, 663.0);
    h.idle(22);
    assert!(!h.editor_open(), "modal closes after successful save");
    assert_eq!(h.app.test_state().schedules.len(), before + 1);
    let new_item = h
        .app
        .test_state()
        .schedules
        .iter()
        .find(|s| s.title == "完成 Rust 项目验收")
        .expect("new schedule exists");
    assert_eq!(new_item.weight, 8);
    assert_eq!(new_item.deadline, deadline);
    assert!(new_item.completed_at.is_none());
    assert_eq!(h.app.test_filter(), Filter::Pending);
    assert!(h.app.test_toast_message().is_some());
    // New item appears in the date-sorted pending list.
    let ids = h.app.test_state().visible_ids(Filter::Pending, now());
    assert!(ids.contains(&new_item.id));
}

#[test]
fn modal_calendar_month_navigation_and_day_selection() {
    let mut h = Harness::new(demo());
    let start = model::local_from_ts(model::now_ts()).date();
    // Open modal with keyboard shortcut N.
    h.key(Key::N);
    h.idle(18);
    assert!(h.editor_open());
    let (_, _, _, dl0, _) = h.app.test_editor_snapshot().unwrap();
    assert!(dl0 > now(), "default deadline is in the future");

    // Go to previous month then back to the current month.
    h.click(968.0, 248.0); // prev chevron
    h.idle(18);
    // Today button returns the view + selected date to today.
    h.click(797.0, 248.0);
    h.idle(16);
    let (_, _, _, dl1, _) = h.app.test_editor_snapshot().unwrap();
    let d1 = model::local_from_ts(dl1).date();
    assert_eq!(d1, start, "today shortcut selects today's date");

    // Click a day cell in the current month. Day 15 is always in the month and
    // its grid column is determined by the weekday of the 1st.
    let first_wd = start.with_day(1).unwrap().weekday().num_days_from_monday() as usize;
    let day = 15u32;
    let idx = first_wd + (day - 1) as usize;
    let row = idx / 7;
    let col = idx % 7;
    let cx = 684.0 + 48.0 * (col as f32 + 0.5);
    let cy = 313.0 + row as f32 * 31.0;
    h.click(cx, cy);
    h.idle(8);
    let (_, _, _, dl2, _) = h.app.test_editor_snapshot().unwrap();
    let d2 = model::local_from_ts(dl2).date();
    assert_eq!((d2.year(), d2.month(), d2.day()), (start.year(), start.month(), day));

    // Time steppers: +1 hour, +1 minute.
    let (_, _, _, before_t, _) = h.app.test_editor_snapshot().unwrap();
    let (h0, m0) = {
        let dt = model::local_from_ts(before_t);
        (dt.hour(), dt.minute())
    };
    // Hour plus button: rect x 720..832 -> plus center 814, y 542.
    // Minute plus button: rect x 862..974 -> plus center 956, y 542.
    h.click(814.0, 542.0);
    h.idle(4);
    let (_, _, _, after_t, _) = h.app.test_editor_snapshot().unwrap();
    let (h1, m1) = {
        let dt = model::local_from_ts(after_t);
        (dt.hour(), dt.minute())
    };
    assert_eq!(h1, (h0 + 1) % 24, "hour + button increments the hour");
    assert_eq!(m1, m0, "hour stepper leaves minutes untouched");
    h.click(956.0, 542.0);
    h.idle(4);
    let (_, _, _, after_t2, _) = h.app.test_editor_snapshot().unwrap();
    let m2 = model::local_from_ts(after_t2).minute();
    assert_eq!(m2, (m0 + 1) % 60, "minute + button increments the minute");

    // Esc closes.
    h.key(Key::Escape);
    h.idle(24);
    assert!(!h.editor_open(), "Esc closes the modal");
}

#[test]
fn sort_controls_direction_buttons_and_keyboard_shortcuts() {
    let mut h = Harness::new(demo());
    let now = now();
    // Sort by weight via the segmented control.
    h.click(1070.5, 150.0);
    h.idle(8);
    assert_eq!(h.app.test_state().sort_mode, SortMode::Weight);
    assert!(h.app.test_state().sort_desc);
    let ids = h.app.test_state().visible_ids(Filter::Pending, now);
    let ws: Vec<u8> = ids
        .iter()
        .map(|id| h.app.test_state().schedule(*id).unwrap().weight)
        .collect();
    assert!(ws.windows(2).all(|w| w[0] >= w[1]), "weight desc order: {ws:?}");

    // Direction button flips to ascending.
    h.click(1151.5, 150.0);
    h.idle(8);
    assert!(!h.app.test_state().sort_desc);
    let ids = h.app.test_state().visible_ids(Filter::Pending, now);
    let ws: Vec<u8> = ids
        .iter()
        .map(|id| h.app.test_state().schedule(*id).unwrap().weight)
        .collect();
    assert!(ws.windows(2).all(|w| w[0] <= w[1]), "weight asc order: {ws:?}");

    // Keyboard "1" switches to date ascending; "2" back to weight descending.
    h.key(Key::Num1);
    assert_eq!(h.app.test_state().sort_mode, SortMode::Date);
    assert!(!h.app.test_state().sort_desc);
    let ids = h.app.test_state().visible_ids(Filter::Pending, now);
    let ds: Vec<i64> = ids
        .iter()
        .map(|id| h.app.test_state().schedule(*id).unwrap().deadline)
        .collect();
    assert!(ds.windows(2).all(|w| w[0] <= w[1]), "date asc order: {ds:?}");
    h.key(Key::Num2);
    assert_eq!(h.app.test_state().sort_mode, SortMode::Weight);
    assert!(h.app.test_state().sort_desc);

    // Clicking the active date segment toggles date order to descending.
    h.key(Key::Num1);
    h.click(972.5, 150.0);
    h.idle(8);
    assert_eq!(h.app.test_state().sort_mode, SortMode::Date);
    assert!(h.app.test_state().sort_desc);
    let ids = h.app.test_state().visible_ids(Filter::Pending, now);
    let ds: Vec<i64> = ids
        .iter()
        .map(|id| h.app.test_state().schedule(*id).unwrap().deadline)
        .collect();
    assert!(ds.windows(2).all(|w| w[0] >= w[1]), "date desc order: {ds:?}");

    // Sidebar filters: completed and overdue.
    h.click(150.0, 594.0);
    h.idle(8);
    assert_eq!(h.app.test_filter(), Filter::Completed);
    let ids = h.app.test_state().visible_ids(Filter::Completed, now);
    assert!(ids.iter().all(|id| h.app.test_state().schedule(*id).unwrap().completed_at.is_some()));
    h.click(150.0, 550.0);
    h.idle(8);
    assert_eq!(h.app.test_filter(), Filter::Overdue);
    h.click(150.0, 506.0);
    h.idle(8);
    assert_eq!(h.app.test_filter(), Filter::Soon);
    h.click(150.0, 462.0);
    h.idle(8);
    assert_eq!(h.app.test_filter(), Filter::Pending);
}

#[test]
fn card_weight_stepper_complete_toast_undo_delete_and_undo() {
    let mut h = Harness::new(demo());
    h.idle(10);
    let now = now();
    let first_id = pending_sorted(h.app.test_state())[0];
    let first_before = h.app.test_state().schedule(first_id).unwrap().clone();

    // Plus on first card.
    h.click(1025.0, 288.0);
    h.idle(4);
    let w1 = h.app.test_state().schedule(first_id).unwrap().weight;
    assert_eq!(w1, (first_before.weight + 1).min(10), "plus button increments weight");
    // Minus twice.
    h.click(927.0, 288.0);
    h.click(927.0, 288.0);
    h.idle(4);
    let w2 = h.app.test_state().schedule(first_id).unwrap().weight;
    assert_eq!(w2, w1.saturating_sub(2).max(1), "minus button decrements weight");

    // Complete via check action.
    h.click(1092.0, 288.0);
    h.idle(10);
    let s = h.app.test_state().schedule(first_id).unwrap();
    assert!(s.completed_at.is_some(), "check action completes the schedule");
    let msg = h.app.test_toast_message().unwrap_or_default();
    assert!(msg.contains("已完成"), "completion toast shown: {msg}");
    assert!(!pending_sorted(h.app.test_state()).contains(&first_id));

    // Undo from the toast.
    let action_rect = h
        .app
        .test_toast_action()
        .expect("completion toast has an undo action");
    let c = action_rect.center();
    h.click_n(c.x, c.y, 12);
    let s = h.app.test_state().schedule(first_id).unwrap();
    assert!(s.completed_at.is_none(), "toast undo restores pending state");

    // Delete the third pending card, then undo via toast.
    h.idle(8);
    let third_id = pending_sorted(h.app.test_state())[2];
    let third_title = h.app.test_state().schedule(third_id).unwrap().title.clone();
    h.click(1124.0, 568.0);
    h.idle(12);
    assert!(
        h.app.test_state().schedule(third_id).is_none(),
        "trash action deletes the card"
    );
    let msg = h.app.test_toast_message().unwrap_or_default();
    assert!(msg.contains(&third_title), "delete toast mentions the title: {msg}");
    let action_rect = h.app.test_toast_action().expect("delete toast has undo action");
    let c = action_rect.center();
    h.click_n(c.x, c.y, 14);
    let restored = h.app.test_state().schedule(third_id).expect("undo restores deleted schedule");
    assert_eq!(restored.title, third_title);
    assert!(pending_sorted(h.app.test_state()).contains(&third_id));
    let _ = now;
}

#[test]
fn edit_existing_card_title_weight_and_save() {
    let mut h = Harness::new(demo());
    h.idle(10);
    let first_id = pending_sorted(h.app.test_state())[0];
    let first_before = h.app.test_state().schedule(first_id).unwrap().clone();

    // Clicking the body of the first card opens the edit modal.
    h.click(620.0, 232.0);
    h.idle(22);
    assert!(h.editor_open(), "clicking a card opens the edit modal");
    let (sid, title, weight, _, _) = h.app.test_editor_snapshot().unwrap();
    assert_eq!(sid, Some(first_id));
    assert_eq!(title, first_before.title);
    assert_eq!(weight, first_before.weight);

    // Focus the title, select all, replace text.
    h.click(420.0, 218.0);
    h.idle(4);
    h.ctrl(Key::A);
    h.text("提交课程设计终稿（修订）");
    h.idle(4);
    let (_, title, _, _, _) = h.app.test_editor_snapshot().unwrap();
    assert_eq!(title, "提交课程设计终稿（修订）");

    // Set weight to 10 via slider.
    h.click(634.0, 423.0);
    h.idle(4);
    let (_, _, weight, _, _) = h.app.test_editor_snapshot().unwrap();
    assert_eq!(weight, 10);

    // Save via the primary button.
    h.click(970.0, 663.0);
    h.idle(22);
    assert!(!h.editor_open());
    let after = h.app.test_state().schedule(first_id).unwrap();
    assert_eq!(after.title, "提交课程设计终稿（修订）");
    assert_eq!(after.weight, 10);
    assert_eq!(after.created_at, first_before.created_at, "created_at preserved");
    assert_eq!(after.deadline, first_before.deadline, "deadline preserved");
    assert_eq!(after.completed_at, first_before.completed_at);
    assert_eq!(h.app.test_state().schedules.len(), 6);
}

#[test]
fn ctrl_enter_saves_ctrl_n_opens_and_backdrop_or_cancel_closes() {
    let mut h = Harness::new(demo());
    let before = h.app.test_state().schedules.len();
    // Ctrl+N opens.
    h.ctrl(Key::N);
    h.idle(20);
    assert!(h.editor_open(), "Ctrl+N opens the modal");
    h.text("快捷键保存的日程");
    h.idle(6);
    // Ctrl+Enter saves.
    h.ctrl(Key::Enter);
    h.idle(24);
    assert!(!h.editor_open(), "Ctrl+Enter saves and closes");
    assert_eq!(h.app.test_state().schedules.len(), before + 1);
    assert!(h
        .app
        .test_state()
        .schedules
        .iter()
        .any(|s| s.title == "快捷键保存的日程"));

    // Cancel button closes.
    h.key(Key::N);
    h.idle(20);
    assert!(h.editor_open());
    h.click(854.0, 663.0);
    h.idle(26);
    assert!(!h.editor_open(), "cancel button closes the modal");

    // Backdrop click closes.
    h.key(Key::N);
    h.idle(20);
    assert!(h.editor_open());
    h.click(80.0, 300.0);
    h.idle(26);
    assert!(!h.editor_open(), "clicking the backdrop closes the modal");
    assert_eq!(h.app.test_state().schedules.len(), before + 1);
}

#[test]
fn theme_workshop_presets_custom_accent_sliders_dark_mode_motion_and_reset() {
    // Use a taller virtual screen so the whole theme page (all three cards) is
    // visible without scrolling; control positions are unchanged horizontally.
    let mut h = Harness::with_height(demo(), 1250.0);
    h.click(610.0, 45.0);
    h.idle(28);
    assert_eq!(h.app.test_page_name(), "theme");

    // Preset: mint.
    h.click(762.0, 318.0);
    h.idle(30);
    assert_eq!(h.app.test_state().theme.preset, "mint");
    assert!(h.app.test_state().theme.accent_override.is_none());
    assert!(h.app.test_state().theme.dark_override.is_none());

    // Palette swatch: orange.
    h.click(523.0, 614.0);
    h.idle(12);
    assert_eq!(
        h.app.test_state().theme.accent_override,
        Some([231, 118, 59]),
        "orange swatch sets accent override"
    );
    // Reset preset accent chip.
    h.click(1093.0, 652.0);
    h.idle(12);
    assert!(h.app.test_state().theme.accent_override.is_none(), "reset chip restores preset accent");
    // Drag hue slider.
    h.drag(550.0, 681.0, 608.0, 681.0);
    h.idle(12);
    assert!(h.app.test_state().theme.accent_override.is_some(), "hue drag sets custom accent");
    // Reset again.
    h.click(1093.0, 652.0);
    h.idle(10);
    assert!(h.app.test_state().theme.accent_override.is_none());

    // Background strength slider -> ~50% (0.625).
    h.click(568.0, 862.0);
    h.idle(10);
    let bs = h.app.test_state().theme.background_strength;
    assert!((bs - 0.625).abs() < 0.03, "background strength ~0.625, got {bs}");
    // Corner radius slider -> ~75% (19).
    h.click(1041.0, 862.0);
    h.idle(10);
    let cr = h.app.test_state().theme.corner_radius;
    assert!((cr - 19.0).abs() < 0.35, "corner radius ~19, got {cr}");

    // Motion segmented control: 轻快 (Lively).
    h.click(686.0, 969.0);
    h.idle(12);
    assert_eq!(h.app.test_state().theme.motion, MotionLevel::Lively);

    // Dark toggle: mint is light -> override Some(true).
    h.click(1112.0, 938.0);
    h.idle(16);
    assert_eq!(h.app.test_state().theme.dark_override, Some(true));
    assert!(h.app.test_state().theme.effective_dark());

    // Choose night preset: overrides reset, but background/radius/motion persist.
    h.click(1016.0, 436.0);
    h.idle(28);
    let t = &h.app.test_state().theme;
    assert_eq!(t.preset, "night");
    assert!(t.accent_override.is_none());
    assert!(t.dark_override.is_none());
    assert!(t.effective_dark());
    assert_eq!(t.motion, MotionLevel::Lively);
    assert!((t.corner_radius - 19.0).abs() < 0.35);
    assert!((t.background_strength - 0.625).abs() < 0.03);

    // Toggle night -> light (override Some(false)), then back to default (None).
    h.click(1112.0, 938.0);
    h.idle(16);
    assert_eq!(h.app.test_state().theme.dark_override, Some(false));
    assert!(!h.app.test_state().theme.effective_dark());
    h.click(1112.0, 938.0);
    h.idle(16);
    assert_eq!(h.app.test_state().theme.dark_override, None);
    assert!(h.app.test_state().theme.effective_dark());

    // Sidebar reset button restores the default theme.
    h.click(174.0, 1181.0);
    h.idle(24);
    assert_eq!(h.app.test_state().theme, ThemeSettings::default());
    assert!(h.app.test_toast_message().is_some(), "reset shows a confirmation toast");
}

#[test]
fn page_navigation_tabs_logo_and_window_control_commands() {
    let mut h = Harness::new(demo());
    // Theme tab.
    h.click(610.0, 45.0);
    h.idle(20);
    assert_eq!(h.app.test_page_name(), "theme");
    // About tab.
    h.click(728.0, 45.0);
    h.idle(20);
    assert_eq!(h.app.test_page_name(), "about");
    // Logo returns home.
    h.click(100.0, 45.0);
    h.idle(20);
    assert_eq!(h.app.test_page_name(), "home");
    // Home tab click is a no-op.
    h.click(492.0, 45.0);
    h.idle(8);
    assert_eq!(h.app.test_page_name(), "home");

    // Window control commands (topbar right side).
    h.clear_commands();
    h.click_n(1089.0, 45.0, 2);
    assert!(
        h.commands.iter().any(|c| c == "minimized:true"),
        "minimize button emits Minimized(true): {:?}",
        h.commands
    );
    h.clear_commands();
    h.click_n(1133.0, 45.0, 2);
    assert!(
        h.commands.iter().any(|c| c == "maximized:true"),
        "maximize button emits Maximized(true): {:?}",
        h.commands
    );
    h.clear_commands();
    h.click_n(1177.0, 45.0, 2);
    assert!(
        h.commands.iter().any(|c| c == "close"),
        "close button emits Close: {:?}",
        h.commands
    );
}

#[test]
fn theme_page_scrolls_with_mouse_wheel() {
    let mut h = Harness::new(demo());
    h.click(610.0, 45.0);
    h.idle(22);
    assert_eq!(h.app.test_page_name(), "theme");
    assert!(h.app.test_scroll_offset() < 1.0, "starts at the top");
    h.wheel(800.0, 520.0, -3.0, 6);
    let offset = h.app.test_scroll_offset();
    assert!(offset > 20.0, "mouse wheel scrolls the theme page (offset {offset})");
    h.wheel(800.0, 520.0, 3.0, 8);
    assert!(h.app.test_scroll_offset() < 2.0, "scrolling back up returns to top");
}
