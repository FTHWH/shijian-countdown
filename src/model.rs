#![allow(dead_code)]
//! 「时笺」数据模型层：日程、状态、倒计时/日期格式化、快捷截止时间与本地持久化。
//!
//! 本模块不依赖 egui 的绘制逻辑，只依赖 `crate::theme::ThemeSettings` 这个可持久化类型。
//! 所有时间戳均为 Unix 秒（`i64`）；面向用户的日期/时间展示一律按本地时区（`chrono::Local`）计算。

use crate::theme::ThemeSettings;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// 当前数据文件 schema 版本。
pub const APP_VERSION: u32 = 1;

/// “即将截止”的时间窗口：未完成且剩余时间在 `0..=86400` 秒内。
pub const SOON_WINDOW_SECS: i64 = 86_400;

/// 权重合法区间。
pub const WEIGHT_MIN: u8 = 1;
pub const WEIGHT_MAX: u8 = 10;

/// 把权重收敛到合法区间 `1..=10`。
#[inline]
pub fn clamp_weight(weight: u8) -> u8 {
    weight.clamp(WEIGHT_MIN, WEIGHT_MAX)
}

/// 当前系统时间戳（Unix 秒），UI 可直接用它作为 `now`。
#[inline]
pub fn now_ts() -> i64 {
    Local::now().timestamp()
}

// ---------------------------------------------------------------------------
// 日程
// ---------------------------------------------------------------------------

/// 一条日程。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Schedule {
    /// 唯一、非零的递增 id。
    pub id: u64,
    /// 标题（已 trim）。
    pub title: String,
    /// 备注（已 trim）。
    pub note: String,
    /// 截止时间：Unix 秒。
    pub deadline: i64,
    /// 权重：1..=10（越大越重要）。
    pub weight: u8,
    /// 创建时间：Unix 秒。
    pub created_at: i64,
    /// 完成时间：Unix 秒；`None` 表示未完成。
    pub completed_at: Option<i64>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            note: String::new(),
            deadline: 0,
            weight: 5,
            created_at: 0,
            completed_at: None,
        }
    }
}

impl Schedule {
    /// 是否已完成。
    #[inline]
    pub fn is_completed(&self) -> bool {
        self.completed_at.is_some()
    }

    /// 是否逾期：未完成且截止时间早于 `now`（正好到点不算逾期）。
    #[inline]
    pub fn is_overdue(&self, now: i64) -> bool {
        !self.is_completed() && self.deadline < now
    }

    /// 剩余秒数（可为负，表示已超时）。
    #[inline]
    pub fn remaining(&self, now: i64) -> i64 {
        self.deadline.saturating_sub(now)
    }

    /// 紧急程度：已完成 > 已逾期 > 即将（0..=86400 秒）> 未来。
    pub fn urgency(&self, now: i64) -> Urgency {
        if self.is_completed() {
            return Urgency::Completed;
        }
        let remaining = self.remaining(now);
        if remaining < 0 {
            Urgency::Overdue
        } else if remaining <= SOON_WINDOW_SECS {
            Urgency::Soon
        } else {
            Urgency::Upcoming
        }
    }
}

/// 紧急程度（用于卡片/圆环配色）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Completed,
    Overdue,
    Soon,
    Upcoming,
}

// ---------------------------------------------------------------------------
// 排序与筛选
// ---------------------------------------------------------------------------

/// 排序维度。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    Date,
    Weight,
}

impl Default for SortMode {
    fn default() -> Self {
        SortMode::Date
    }
}

impl<'de> Deserialize<'de> for SortMode {
    /// 宽松读取：`"weight"` → Weight，其余（含未知/损坏的值）一律回退到 Date，
    /// 避免手工编辑或旧版本写入的未知排序值导致整份数据被判为损坏。
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(match value.as_str() {
            Some("weight") => SortMode::Weight,
            Some("date") => SortMode::Date,
            _ => SortMode::Date,
        })
    }
}

/// 侧栏筛选。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    /// 全部未完成（含逾期与即将）。
    Pending,
    /// 未完成且 `0 <= remaining <= 86400`。
    Soon,
    /// 未完成且 `remaining < 0`。
    Overdue,
    /// 已完成。
    Completed,
}

impl Filter {
    /// 判断一条日程是否属于该筛选。
    pub fn matches(self, schedule: &Schedule, now: i64) -> bool {
        match self {
            Filter::Pending => !schedule.is_completed(),
            Filter::Soon => schedule.urgency(now) == Urgency::Soon,
            Filter::Overdue => schedule.urgency(now) == Urgency::Overdue,
            Filter::Completed => schedule.is_completed(),
        }
    }
}

/// 各筛选项的计数摘要。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// 全部未完成（含逾期）。
    pub pending: usize,
    /// 未完成且 0..=86400 秒内到期。
    pub soon: usize,
    /// 未完成且已过截止时间。
    pub overdue: usize,
    /// 已完成。
    pub completed: usize,
    /// 未完成中截止时间最早者的 id；同 deadline 取 id 较小者。
    pub nearest: Option<u64>,
}

/// 应用的全部可持久化状态。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppState {
    /// schema 版本，当前恒为 1。
    pub version: u32,
    /// 全部日程（存储顺序即用户视角的“原始顺序”，展示顺序由 `visible_ids` 决定）。
    pub schedules: Vec<Schedule>,
    /// 主题设置（由 `crate::theme::ThemeSettings` 负责语义，本模块只做数值兜底）。
    pub theme: ThemeSettings,
    /// 当前排序维度。
    pub sort_mode: SortMode,
    /// 是否降序（Date 默认 false；Weight 默认 true）。
    pub sort_desc: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            version: APP_VERSION,
            schedules: Vec::new(),
            theme: ThemeSettings::default(),
            sort_mode: SortMode::Date,
            sort_desc: false,
        }
    }
}

impl AppState {
    /// 下一个可用 id：现有最大 id + 1（空列表从 1 开始）。
    pub fn next_id(&self) -> u64 {
        self.schedules
            .iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    /// 按 id 取日程引用。
    pub fn schedule(&self, id: u64) -> Option<&Schedule> {
        self.schedules.iter().find(|s| s.id == id)
    }

    /// 按 id 取日程可变引用（额外便利接口）。
    pub fn schedule_mut(&mut self, id: u64) -> Option<&mut Schedule> {
        self.schedules.iter_mut().find(|s| s.id == id)
    }

    /// 统计各筛选数量与最近截止项。
    ///
    /// - `pending` 含逾期但未完成；
    /// - `nearest` 只在未完成项中挑选，deadline 最小者优先，同 deadline 取 id 较小者。
    pub fn counts(&self, now: i64) -> Counts {
        let mut counts = Counts::default();
        let mut nearest: Option<(i64, u64)> = None;
        for s in &self.schedules {
            if s.is_completed() {
                counts.completed += 1;
                continue;
            }
            counts.pending += 1;
            let remaining = s.remaining(now);
            if remaining < 0 {
                counts.overdue += 1;
            } else if remaining <= SOON_WINDOW_SECS {
                counts.soon += 1;
            }
            let key = (s.deadline, s.id);
            if nearest.map_or(true, |cur| key < cur) {
                nearest = Some(key);
            }
        }
        counts.nearest = nearest.map(|(_, id)| id);
        counts
    }

    /// 先按 `filter` 筛选，再按当前排序设置返回 id 列表。
    ///
    /// - Date：`sort_desc == false` 时 deadline 升序（近的/逾期在前），否则降序；
    ///   同 deadline 恒按 id 升序。
    /// - Weight：`sort_desc == true` 时权重降序，否则升序；
    ///   同权重按 deadline 升序、再按 id 升序（与方向无关）。
    /// - Completed 过滤同样应用排序（按 deadline / weight）。
    pub fn visible_ids(&self, filter: Filter, now: i64) -> Vec<u64> {
        let mut items: Vec<&Schedule> = self
            .schedules
            .iter()
            .filter(|s| filter.matches(s, now))
            .collect();
        let desc = self.sort_desc;
        match self.sort_mode {
            SortMode::Date => {
                items.sort_by(|a, b| {
                    let by_deadline = if desc {
                        b.deadline.cmp(&a.deadline)
                    } else {
                        a.deadline.cmp(&b.deadline)
                    };
                    by_deadline.then_with(|| a.id.cmp(&b.id))
                });
            }
            SortMode::Weight => {
                items.sort_by(|a, b| {
                    let by_weight = if desc {
                        b.weight.cmp(&a.weight)
                    } else {
                        a.weight.cmp(&b.weight)
                    };
                    by_weight
                        .then_with(|| a.deadline.cmp(&b.deadline))
                        .then_with(|| a.id.cmp(&b.id))
                });
            }
        }
        items.into_iter().map(|s| s.id).collect()
    }

    /// 新增日程：trim 标题/备注、权重 clamp 到 1..=10、id 递增、`created_at = now`、未完成。
    pub fn add_schedule(
        &mut self,
        title: &str,
        note: &str,
        deadline: i64,
        weight: u8,
        now: i64,
    ) -> u64 {
        let id = self.next_id();
        self.schedules.push(Schedule {
            id,
            title: title.trim().to_string(),
            note: note.trim().to_string(),
            deadline,
            weight: clamp_weight(weight),
            created_at: now,
            completed_at: None,
        });
        id
    }

    /// 修改日程的标题/备注/截止时间/权重；不改 `created_at`、`completed_at` 与 id。
    /// 找不到 id 返回 `false`。
    pub fn update_schedule(
        &mut self,
        id: u64,
        title: &str,
        note: &str,
        deadline: i64,
        weight: u8,
    ) -> bool {
        match self.schedule_mut(id) {
            Some(s) => {
                s.title = title.trim().to_string();
                s.note = note.trim().to_string();
                s.deadline = deadline;
                s.weight = clamp_weight(weight);
                true
            }
            None => false,
        }
    }

    /// 删除指定 id 的日程，返回被删除的日程及其原索引；找不到返回 `None`。
    pub fn delete_schedule(&mut self, id: u64) -> Option<(Schedule, usize)> {
        let index = self.schedules.iter().position(|s| s.id == id)?;
        let removed = self.schedules.remove(index);
        Some((removed, index))
    }

    /// 按原索引（clamp 到 `0..=len`）插回被删除的日程，用于撤销删除。
    ///
    /// 若 `sched.id` 与现有日程冲突（或为 0），会自动分配一个新的唯一 id，避免出现重复 id。
    pub fn restore_schedule(&mut self, mut sched: Schedule, index: usize) {
        sched.weight = clamp_weight(sched.weight);
        if sched.id == 0 || self.schedules.iter().any(|s| s.id == sched.id) {
            let mut next = self
                .schedules
                .iter()
                .map(|s| s.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            while next == 0 || self.schedules.iter().any(|s| s.id == next) {
                next = next.saturating_add(1);
            }
            sched.id = next;
        }
        let index = index.min(self.schedules.len());
        self.schedules.insert(index, sched);
    }

    /// 设置权重（clamp 到 1..=10）；找不到 id 返回 `false`。
    pub fn set_weight(&mut self, id: u64, weight: u8) -> bool {
        match self.schedule_mut(id) {
            Some(s) => {
                s.weight = clamp_weight(weight);
                true
            }
            None => false,
        }
    }

    /// 切换完成状态。
    ///
    /// 返回 `Some(true)` 表示本次操作把日程标记为完成（`completed_at = Some(now)`）；
    /// `Some(false)` 表示取消完成（`completed_at = None`）；找不到 id 返回 `None`。
    pub fn toggle_completed(&mut self, id: u64, now: i64) -> Option<bool> {
        let s = self.schedule_mut(id)?;
        if s.completed_at.is_some() {
            s.completed_at = None;
            Some(false)
        } else {
            s.completed_at = Some(now);
            Some(true)
        }
    }

    /// 切换排序维度：Date → 升序（`sort_desc = false`），Weight → 降序（`sort_desc = true`）。
    pub fn set_sort_mode(&mut self, mode: SortMode) {
        self.sort_mode = mode;
        self.sort_desc = mode == SortMode::Weight;
    }

    /// 反转当前排序方向。
    pub fn toggle_sort_direction(&mut self) {
        self.sort_desc = !self.sort_desc;
    }

    /// 校正从磁盘读入（或外部构造）的状态，保证后续逻辑安全：
    ///
    /// - `version` 归一到 [`APP_VERSION`]；
    /// - 主题数值 clamp（背景浓度 0.25..=1.0、圆角 10..=22，NaN 回退默认值），空 preset 回退 `sky`；
    ///   未知 preset 保留原样，由 `theme` 端负责回退；
    /// - 每条日程的 `weight` clamp 到 1..=10；
    /// - 修复重复 id / 零 id（按出现顺序保留首次出现的合法 id，其余分配新 id）。
    pub fn normalize(&mut self) {
        self.version = APP_VERSION;

        // ---- 主题数值兜底（只碰骨架里已存在的字段） ----
        let defaults = ThemeSettings::default();
        let preset = self.theme.preset.trim().to_string();
        self.theme.preset = if preset.is_empty() {
            defaults.preset
        } else {
            preset
        };
        if !self.theme.background_strength.is_finite() {
            self.theme.background_strength = defaults.background_strength;
        }
        self.theme.background_strength = self.theme.background_strength.clamp(0.25, 1.0);
        if !self.theme.corner_radius.is_finite() {
            self.theme.corner_radius = defaults.corner_radius;
        }
        self.theme.corner_radius = self.theme.corner_radius.clamp(10.0, 22.0);

        // ---- 日程 ----
        let mut seen: HashSet<u64> = HashSet::with_capacity(self.schedules.len());
        let mut next = self
            .schedules
            .iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        for s in &mut self.schedules {
            s.weight = clamp_weight(s.weight);
            if s.id != 0 && seen.insert(s.id) {
                continue;
            }
            // 重复或零 id：从当前最大 id + 1 起找一个没被占用的新 id。
            while next == 0 || seen.contains(&next) {
                if next == u64::MAX {
                    break;
                }
                next = next.saturating_add(1);
            }
            s.id = next;
            seen.insert(next);
            if next < u64::MAX {
                next += 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 本地时间与格式化
// ---------------------------------------------------------------------------

/// 时间戳 → 本地时区的 `NaiveDateTime`（墙上时间）。
///
/// 极端越界的时间戳会回退到 Unix 纪元对应的本地时间，保证不 panic。
pub fn local_from_ts(ts: i64) -> NaiveDateTime {
    Local
        .timestamp_opt(ts, 0)
        .earliest()
        .map(|dt| dt.naive_local())
        .unwrap_or_else(|| {
            NaiveDate::from_ymd_opt(1970, 1, 1)
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .expect("1970-01-01 00:00:00 必定合法")
        })
}

/// 本地日期 + 时:分（秒固定为 0）→ 时间戳。
///
/// 时/分越界（如 24:00、00:60）或该本地时间因夏令时不存在时返回 `None`。
/// 夏令时回拨造成的歧义时刻取较早（第一次出现）的那个。
pub fn timestamp_from_local(date: NaiveDate, hour: u32, minute: u32) -> Option<i64> {
    let naive = date.and_hms_opt(hour, minute, 0)?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|dt| dt.timestamp())
}

/// 某本地日期 `hour:minute` 对应的时间戳；夏令时缺口等极端情况退化为“午夜 + 偏移”。
fn local_hms_ts(date: NaiveDate, hour: u32, minute: u32) -> i64 {
    if let Some(ts) = timestamp_from_local(date, hour, minute) {
        return ts;
    }
    let midnight = timestamp_from_local(date, 0, 0)
        .or_else(|| timestamp_from_local(date, 12, 0).map(|t| t - 12 * 3600))
        .unwrap_or_else(|| {
            date.and_hms_opt(0, 0, 0)
                .map(|n| n.and_utc().timestamp())
                .unwrap_or(0)
        });
    midnight + hour as i64 * 3_600 + minute as i64 * 60
}

/// 中文星期：周一..周日。
pub fn weekday_cn(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Mon => "周一",
        Weekday::Tue => "周二",
        Weekday::Wed => "周三",
        Weekday::Thu => "周四",
        Weekday::Fri => "周五",
        Weekday::Sat => "周六",
        Weekday::Sun => "周日",
    }
}

/// 截止时间展示：与 `now` 同年时省略年份。
///
/// 同年：`12月21日 周一 · 18:00`；跨年：`2027年1月2日 周六 · 09:00`。
pub fn format_deadline(ts: i64, now: i64) -> String {
    let dt = local_from_ts(ts);
    let now_dt = local_from_ts(now);
    if dt.year() == now_dt.year() {
        format!(
            "{}月{}日 {} · {:02}:{:02}",
            dt.month(),
            dt.day(),
            weekday_cn(dt.date()),
            dt.hour(),
            dt.minute()
        )
    } else {
        format!(
            "{}年{}月{}日 {} · {:02}:{:02}",
            dt.year(),
            dt.month(),
            dt.day(),
            weekday_cn(dt.date()),
            dt.hour(),
            dt.minute()
        )
    }
}

/// 完整日期时间：`2026年12月21日 周一 · 18:00`。
pub fn format_full_datetime(ts: i64) -> String {
    let dt = local_from_ts(ts);
    format!(
        "{}年{}月{}日 {} · {:02}:{:02}",
        dt.year(),
        dt.month(),
        dt.day(),
        weekday_cn(dt.date()),
        dt.hour(),
        dt.minute()
    )
}

/// 完成时间展示：与当前年份同年时省略年份。
///
/// 同年：`12月20日 18:05 完成`；跨年：`2025年12月20日 18:05 完成`。
pub fn format_completed(ts: i64) -> String {
    let dt = local_from_ts(ts);
    let current_year = Local::now().year();
    if dt.year() == current_year {
        format!(
            "{}月{}日 {:02}:{:02} 完成",
            dt.month(),
            dt.day(),
            dt.hour(),
            dt.minute()
        )
    } else {
        format!(
            "{}年{}月{}日 {:02}:{:02} 完成",
            dt.year(),
            dt.month(),
            dt.day(),
            dt.hour(),
            dt.minute()
        )
    }
}

/// 倒计时拆解结果。`total_secs` 为带符号的剩余秒数（负值表示已超时）；
/// `days/hours/minutes/seconds` 是对绝对值的拆解（恒为非负）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Remaining {
    pub total_secs: i64,
    pub overdue: bool,
    pub days: i64,
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
}

/// 把 `deadline - now` 拆成天/时/分/秒。
pub fn remaining_parts(deadline: i64, now: i64) -> Remaining {
    let total_secs = deadline.saturating_sub(now);
    let overdue = total_secs < 0;
    let abs = (total_secs as i128).abs();
    let sat = |v: i128| -> i64 { v.min(i64::MAX as i128) as i64 };
    Remaining {
        total_secs,
        overdue,
        days: sat(abs / 86_400),
        hours: sat((abs % 86_400) / 3_600),
        minutes: sat((abs % 3_600) / 60),
        seconds: sat(abs % 60),
    }
}

/// 倒计时主显示。
///
/// - 未到期且 days > 0：`02天 03:12:09`
/// - 未到期且 days == 0：`03:12:09`
/// - 逾期：`已超时 02天 03:12:09` / `已超时 03:12:09`
///
/// 时/分/秒补零，天至少两位（超过 99 天时按实际位数显示）。
pub fn countdown_display(deadline: i64, now: i64) -> String {
    let r = remaining_parts(deadline, now);
    if r.overdue {
        if r.days > 0 {
            format!(
                "已超时 {:02}天 {:02}:{:02}:{:02}",
                r.days, r.hours, r.minutes, r.seconds
            )
        } else {
            format!(
                "已超时 {:02}:{:02}:{:02}",
                r.hours, r.minutes, r.seconds
            )
        }
    } else if r.days > 0 {
        format!(
            "{:02}天 {:02}:{:02}:{:02}",
            r.days, r.hours, r.minutes, r.seconds
        )
    } else {
        format!("{:02}:{:02}:{:02}", r.hours, r.minutes, r.seconds)
    }
}

/// 卡片圆环内的短标签：未到期 `2天` / `3时` / `12分` / `即将`；逾期 `超时`。
pub fn ring_label(deadline: i64, now: i64) -> String {
    let r = remaining_parts(deadline, now);
    if r.overdue {
        return "超时".to_string();
    }
    if r.days > 0 {
        format!("{}天", r.days)
    } else if r.hours > 0 {
        format!("{}时", r.hours)
    } else if r.minutes > 0 {
        format!("{}分", r.minutes)
    } else {
        "即将".to_string()
    }
}

/// 自然语言相对时间摘要：
///
/// `还剩 2 天 3 小时` / `还剩 3 小时 25 分` / `还剩 12 分钟` / `不到 1 分钟` /
/// `已超时 1 小时 5 分`；天/时/分中低一级为 0 时省略（如 `还剩 2 天`、`还剩 3 小时`）。
pub fn relative_summary(deadline: i64, now: i64) -> String {
    let r = remaining_parts(deadline, now);
    let (prefix, days, hours, minutes) = if r.overdue {
        ("已超时", r.days, r.hours, r.minutes)
    } else {
        ("还剩", r.days, r.hours, r.minutes)
    };
    if days > 0 {
        if hours > 0 {
            format!("{prefix} {days} 天 {hours} 小时")
        } else {
            format!("{prefix} {days} 天")
        }
    } else if hours > 0 {
        if minutes > 0 {
            format!("{prefix} {hours} 小时 {minutes} 分")
        } else {
            format!("{prefix} {hours} 小时")
        }
    } else if minutes > 0 {
        format!("{prefix} {minutes} 分钟")
    } else if r.overdue {
        "已超时 不到 1 分钟".to_string()
    } else {
        "不到 1 分钟".to_string()
    }
}

/// 按时段问候：05–08 早上好 / 09–11 上午好 / 12–13 中午好 / 14–17 下午好 / 其余 晚上好。
pub fn greeting(now: i64) -> &'static str {
    match local_from_ts(now).hour() {
        5..=8 => "早上好",
        9..=11 => "上午好",
        12..=13 => "中午好",
        14..=17 => "下午好",
        _ => "晚上好",
    }
}

/// 权重文字标签：1–3 轻量、4–6 常规、7–8 重要、9–10 关键。
pub fn weight_label(weight: u8) -> &'static str {
    match weight {
        0..=3 => "轻量",
        4..=6 => "常规",
        7..=8 => "重要",
        _ => "关键",
    }
}

// ---------------------------------------------------------------------------
// 月历
// ---------------------------------------------------------------------------

/// 月份平移：`delta` 可为任意正负数，自动进位/借位。
///
/// 例：`shift_month(2026, 12, 1) == (2027, 1)`、`shift_month(2026, 1, -1) == (2025, 12)`。
pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = (year as i64) * 12 + (month as i64 - 1) + delta as i64;
    let new_year = total.div_euclid(12);
    let new_month = total.rem_euclid(12) + 1;
    (new_year as i32, new_month as u32)
}

/// 生成某年某月的月历：**周一开头**、固定 6 行 × 7 列，仅当月日期有值，其余为 `None`。
///
/// 非法年月返回 6 行全 `None`。
pub fn month_calendar(year: i32, month: u32) -> Vec<[Option<u32>; 7]> {
    let mut rows: Vec<[Option<u32>; 7]> = vec![[None; 7]; 6];
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return rows;
    };
    let (next_year, next_month) = shift_month(year, month, 1);
    let days_in_month = match NaiveDate::from_ymd_opt(next_year, next_month, 1) {
        Some(next_first) => (next_first - first).num_days(),
        None => 31,
    };
    let offset = first.weekday().num_days_from_monday() as usize;
    for day in 1..=days_in_month {
        let idx = offset + (day as usize - 1);
        if idx < 42 {
            rows[idx / 7][idx % 7] = Some(day as u32);
        }
    }
    rows
}

// ---------------------------------------------------------------------------
// 快捷截止时间
// ---------------------------------------------------------------------------

/// 快捷截止时间选项。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickDeadline {
    /// 1 小时后，向上取整到 5 分钟刻度。
    InOneHour,
    /// 今晚 21:00；若今天 21:00 已到（含正好 21:00）则顺延到明天 21:00。
    Tonight,
    /// 明天 09:00。
    TomorrowMorning,
    /// 下周一 09:00；若今天就是周一则取 7 天后。
    NextMonday,
}

impl Default for QuickDeadline {
    fn default() -> Self {
        QuickDeadline::InOneHour
    }
}

/// 向上取整到 `step` 的整数倍（基于 Unix 时间戳；对整分钟偏移的时区即本地时钟刻度）。
fn ceil_to_step(ts: i64, step: i64) -> i64 {
    let rem = ts.rem_euclid(step);
    if rem == 0 {
        ts
    } else {
        ts.saturating_add(step - rem)
    }
}

/// 计算快捷截止时间，返回值保证**晚于** `now`。
///
/// - `InOneHour`：`now + 1h` 向上取整到下一个 5 分钟（已是 5 分钟整则不变）；
/// - `Tonight`：今天 21:00；若 `<= now` 则明天 21:00；
/// - `TomorrowMorning`：明天 09:00；
/// - `NextMonday`：下周一 09:00；今天周一则取 7 天后（仍为 09:00）。
pub fn quick_deadline(which: QuickDeadline, now: i64) -> i64 {
    match which {
        QuickDeadline::InOneHour => ceil_to_step(now.saturating_add(3_600), 300),
        QuickDeadline::Tonight => {
            let today = local_from_ts(now).date();
            let mut ts = local_hms_ts(today, 21, 0);
            if ts <= now {
                ts = local_hms_ts(today + Duration::days(1), 21, 0);
            }
            ts
        }
        QuickDeadline::TomorrowMorning => {
            let tomorrow = local_from_ts(now).date() + Duration::days(1);
            local_hms_ts(tomorrow, 9, 0)
        }
        QuickDeadline::NextMonday => {
            let dt = local_from_ts(now);
            let add_days = match dt.weekday() {
                Weekday::Mon => 7,
                wd => 7 - wd.num_days_from_monday() as i64,
            };
            local_hms_ts(dt.date() + Duration::days(add_days), 9, 0)
        }
    }
}

// ---------------------------------------------------------------------------
// 首次启动示例数据
// ---------------------------------------------------------------------------

/// 向上取整到整分钟（用于让示例截止时间落在整分钟上）。
fn ceil_minute(ts: i64) -> i64 {
    ceil_to_step(ts, 60)
}

/// 首次启动的示例数据：5 条待办 + 1 条已完成。
///
/// - 截止时间基于 `now` 生成并全部落在整分钟：约 3 小时后、1 天后、3 天后、6 天后、9 天后；
/// - 权重覆盖 4..=9；所有 `created_at` 早于 `now`；已完成项的 `completed_at` 早于 `now`；
/// - 待办标题包含「提交课程设计终稿」「产品方案评审会」等学生/职场向文案。
pub fn new_demo(now: i64) -> AppState {
    const DAY: i64 = 86_400;
    let base = ceil_minute(now);

    let schedules = vec![
        Schedule {
            id: 1,
            title: "提交课程设计终稿".to_string(),
            note: "导出 PDF 前再核对一遍封面、目录和参考文献格式，并附上查重报告。".to_string(),
            deadline: base + 3 * 3_600,
            weight: 9,
            created_at: base - 2 * DAY,
            completed_at: None,
        },
        Schedule {
            id: 2,
            title: "产品方案评审会".to_string(),
            note: "带上交互原型和竞品分析，提前 10 分钟到 3 号会议室调试投屏。".to_string(),
            deadline: base + DAY,
            weight: 8,
            created_at: base - 3 * DAY,
            completed_at: None,
        },
        Schedule {
            id: 3,
            title: "小组项目周报汇总".to_string(),
            note: "收齐三位组员的进度截图，整理成两页周报发到群里，并约好下次讨论时间。".to_string(),
            deadline: base + 3 * DAY,
            weight: 7,
            created_at: base - 4 * DAY,
            completed_at: None,
        },
        Schedule {
            id: 4,
            title: "整理实习投递简历".to_string(),
            note: "按岗位方向准备技术版和产品版两份简历，请学长帮忙看一遍再投。".to_string(),
            deadline: base + 6 * DAY,
            weight: 6,
            created_at: base - 5 * DAY,
            completed_at: None,
        },
        Schedule {
            id: 5,
            title: "预约图书馆研讨间".to_string(),
            note: "下周三小组讨论用，选 4 楼靠窗的 6 人研讨间，记得带 Type-C 转接头。".to_string(),
            deadline: base + 9 * DAY,
            weight: 4,
            created_at: base - 6 * DAY,
            completed_at: None,
        },
        Schedule {
            id: 6,
            title: "缴纳本学期住宿费".to_string(),
            note: "已在校园缴费平台完成支付，电子回单存到云盘备查。".to_string(),
            deadline: base - 2 * DAY,
            weight: 5,
            created_at: base - 8 * DAY,
            completed_at: Some(base - DAY),
        },
    ];

    AppState {
        version: APP_VERSION,
        schedules,
        theme: ThemeSettings::default(),
        sort_mode: SortMode::Date,
        sort_desc: false,
    }
}

// ---------------------------------------------------------------------------
// 持久化
// ---------------------------------------------------------------------------

/// 数据目录：
/// 1. 环境变量 `SHIJIAN_DATA_DIR`（非空时优先，便于测试与便携部署）；
/// 2. 可执行文件所在目录下的 `data/`；
/// 3. 当前工作目录下的 `data/`（拿不到 exe 目录时回退）。
pub fn state_dir() -> PathBuf {
    if let Some(value) = std::env::var_os("SHIJIAN_DATA_DIR") {
        let text = value.to_string_lossy();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
    {
        return exe_dir.join("data");
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("data")
}

/// 状态文件路径：`state_dir()/state.json`。
pub fn state_path() -> PathBuf {
    state_dir().join("state.json")
}

/// 启动加载结果的类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadKind {
    /// 成功读取已有数据。
    Loaded,
    /// 首次启动：写入并返回示例数据。
    Seeded,
    /// 数据文件损坏：备份坏文件后返回示例数据。
    Recovered,
}

/// 启动加载结果。
#[derive(Clone, Debug, PartialEq)]
pub struct LoadResult {
    pub state: AppState,
    pub kind: LoadKind,
    /// 给用户看的提示（首次播种、损坏恢复或保存失败时出现；正常读取为 `None`）。
    pub message: Option<String>,
}

/// 启动时加载状态：不存在则播种示例数据，损坏则备份并恢复示例数据。
///
/// - 文件不存在 → `new_demo(now)` 并写盘，`LoadKind::Seeded`；
/// - 读取/解析失败 → 把坏文件备份为同目录 `state.corrupt-<时间戳>.json`，返回 `new_demo(now)`
///   并写新的 `state.json`，`LoadKind::Recovered`；
/// - 成功 → 归一化（clamp 权重/主题、修复重复 id、非法排序回退）后返回，`LoadKind::Loaded`。
pub fn load_or_seed(now: i64) -> LoadResult {
    let path = state_path();
    if !path.exists() {
        let state = new_demo(now);
        let message = match save_state(&state) {
            Ok(()) => Some("已为你准备了几条示例日程，可以随时修改或删除。".to_string()),
            Err(err) => Some(format!("已载入示例日程，但保存到本地失败：{err}")),
        };
        return LoadResult {
            state,
            kind: LoadKind::Seeded,
            message,
        };
    }

    match load_from(&path) {
        Ok(state) => LoadResult {
            state,
            kind: LoadKind::Loaded,
            message: None,
        },
        Err(reason) => recover_from_corrupt(&path, now, &reason),
    }
}

/// 损坏恢复：备份坏文件、生成示例数据并写盘。
fn recover_from_corrupt(path: &Path, now: i64, reason: &str) -> LoadResult {
    let backup = backup_corrupt_file(path);
    let state = new_demo(now);
    let save_result = save_state(&state);

    let mut message = match &backup {
        Some(backup) => format!(
            "本地数据文件损坏，已备份为 {}，并重新载入示例日程。",
            backup
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("state.corrupt.json")
        ),
        None => format!("本地数据文件损坏且备份失败（{reason}），已重新载入示例日程。"),
    };
    if let Err(err) = save_result {
        message.push_str(&format!(" 另外，写入新的数据文件失败：{err}"));
    }

    LoadResult {
        state,
        kind: LoadKind::Recovered,
        message: Some(message),
    }
}

/// 把损坏的状态文件改名为 `state.corrupt-<YYYYMMDD-HHMMSS>.json`（同秒冲突自动加序号）。
/// 优先 rename（原子移动），失败则复制后删除原文件。返回备份路径。
fn backup_corrupt_file(path: &Path) -> Option<PathBuf> {
    if !path.is_file() {
        return None;
    }
    let dir = path.parent()?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut candidate = dir.join(format!("state.corrupt-{stamp}.json"));
    let mut seq = 1u32;
    while candidate.exists() {
        candidate = dir.join(format!("state.corrupt-{stamp}-{seq}.json"));
        seq += 1;
        if seq > 9_999 {
            break;
        }
    }
    if fs::rename(path, &candidate).is_ok() {
        return Some(candidate);
    }
    if fs::copy(path, &candidate).is_ok() {
        let _ = fs::remove_file(path);
        return Some(candidate);
    }
    None
}

/// 保存到默认状态文件 `state_path()`。
pub fn save_state(state: &AppState) -> Result<(), String> {
    save_to(&state_path(), state)
}

/// 保存到指定路径：自动创建父目录，先写同目录临时文件再替换目标文件，pretty JSON + 末尾换行。
pub fn save_to(path: &Path, state: &AppState) -> Result<(), String> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建数据目录 {}：{e}", parent.display()))?;
    }

    let mut json = serde_json::to_string_pretty(state).map_err(|e| format!("序列化数据失败：{e}"))?;
    if !json.ends_with('\n') {
        json.push('\n');
    }

    let tmp_dir = parent.unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state.json");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = tmp_dir.join(format!(
        ".{file_name}.tmp-{}-{stamp}",
        std::process::id()
    ));

    if let Err(err) = fs::write(&tmp_path, json.as_bytes()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("无法写入临时文件 {}：{err}", tmp_path.display()));
    }

    // Windows 上替换瞬间可能被杀毒/索引器短暂占用，做几次轻量重试；失败则清理临时文件。
    let mut last_err: Option<std::io::Error> = None;
    for attempt in 0..4u64 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(err) => {
                last_err = Some(err);
                if attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_millis(15 * (attempt + 1)));
                }
            }
        }
    }
    if let Some(err) = last_err {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("无法保存数据文件 {}：{err}", path.display()));
    }
    Ok(())
}

/// 从指定路径读取并归一化状态；文件不存在/不可读/JSON 不合法时返回带上下文的错误字符串。
pub fn load_from(path: &Path) -> Result<AppState, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("无法读取数据文件 {}：{e}", path.display()))?;
    let mut state: AppState = serde_json::from_str(&raw)
        .map_err(|e| format!("数据文件 {} 解析失败：{e}", path.display()))?;
    state.normalize();
    Ok(state)
}

// ---------------------------------------------------------------------------
// 单元测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, Timelike, Weekday};
    use std::ffi::{OsStr, OsString};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// 与真实日期无关的固定基准时间（仅用于纯算术排序/倒计时测试）。
    const T0: i64 = 1_800_000_000;

    /// 把本地日期时间（秒 = 0）转成时间戳。
    fn timestamp(y: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
        timestamp_from_local(NaiveDate::from_ymd_opt(y, month, day).unwrap(), hour, minute).unwrap()
    }

    fn sched(id: u64, title: &str, deadline: i64, weight: u8, completed_at: Option<i64>) -> Schedule {
        Schedule {
            id,
            title: title.to_string(),
            note: String::new(),
            deadline,
            weight,
            created_at: 0,
            completed_at,
        }
    }

    fn state_with(schedules: Vec<Schedule>) -> AppState {
        AppState {
            version: 1,
            schedules,
            theme: ThemeSettings::default(),
            sort_mode: SortMode::Date,
            sort_desc: false,
        }
    }

    // ---- 环境变量 / 临时目录辅助（仅持久化相关测试使用 ENV_LOCK 串行化） ----

    static ENV_LOCK: Mutex<()> = Mutex::new(());
    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn env_lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "shijian-model-{tag}-{}-{nanos}-{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct EnvGuard {
        key: &'static str,
        old: Option<OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: impl AsRef<OsStr>) -> Self {
            let old = std::env::var_os(key);
            std::env::set_var(key, value);
            EnvGuard { key, old }
        }

        fn remove(key: &'static str) -> Self {
            let old = std::env::var_os(key);
            std::env::remove_var(key);
            EnvGuard { key, old }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.old {
                Some(value) => std::env::set_var(self.key, value),
                None => std::env::remove_var(self.key),
            }
        }
    }

    fn backup_files(dir: &Path) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|p| {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                name.starts_with("state.corrupt-") && name.ends_with(".json")
            })
            .collect();
        files.sort();
        files
    }

    // =====================================================================
    // 排序
    // =====================================================================

    #[test]
    fn date_sort_ascending_and_descending_with_id_tiebreak() {
        let mut st = state_with(vec![
            sched(1, "a", T0 - 100, 5, None),
            sched(2, "b", T0 + 50_000, 1, None),
            sched(3, "c", T0 + 100, 9, None),
            sched(4, "d", T0 + 100, 3, None),
            sched(5, "e", T0 + 100, 7, None),
        ]);
        // 升序：逾期在前，同 deadline 按 id 升序（即便权重不同）。
        assert_eq!(st.visible_ids(Filter::Pending, T0), vec![1, 3, 4, 5, 2]);
        // 降序：deadline 降序，但同 deadline 仍按 id 升序。
        st.sort_desc = true;
        assert_eq!(st.visible_ids(Filter::Pending, T0), vec![2, 3, 4, 5, 1]);
        st.sort_desc = false;
        assert_eq!(st.visible_ids(Filter::Pending, T0), vec![1, 3, 4, 5, 2]);
    }

    #[test]
    fn weight_sort_direction_and_tiebreaks() {
        let mut st = state_with(vec![
            sched(1, "a", T0 + 300, 5, None),
            sched(2, "b", T0 + 100, 8, None),
            sched(3, "c", T0 + 100, 5, None),
            sched(4, "d", T0 + 100, 8, None),
            sched(5, "e", T0 + 100, 5, None),
        ]);
        st.sort_mode = SortMode::Weight;
        st.sort_desc = true;
        // 权重降序；同权重按 deadline 升序、再 id 升序。
        assert_eq!(st.visible_ids(Filter::Pending, T0), vec![2, 4, 3, 5, 1]);
        st.sort_desc = false;
        // 权重升序；同权重仍按 deadline 升序、再 id 升序。
        assert_eq!(st.visible_ids(Filter::Pending, T0), vec![3, 5, 1, 2, 4]);
        // 切回日期排序，与权重无关。
        st.sort_mode = SortMode::Date;
        st.sort_desc = false;
        assert_eq!(st.visible_ids(Filter::Pending, T0), vec![2, 3, 4, 5, 1]);
    }

    #[test]
    fn completed_filter_applies_sorting() {
        let mut st = state_with(vec![
            sched(10, "done-late", T0 + 500, 9, Some(T0 - 10)),
            sched(11, "done-early-light", T0 + 100, 2, Some(T0 - 10)),
            sched(12, "done-early-heavy", T0 + 100, 7, Some(T0 - 10)),
            sched(13, "open", T0 + 50, 10, None),
        ]);
        // 完成项按 deadline 升序，同 deadline 按 id 升序。
        assert_eq!(st.visible_ids(Filter::Completed, T0), vec![11, 12, 10]);
        st.sort_mode = SortMode::Weight;
        st.sort_desc = true;
        assert_eq!(st.visible_ids(Filter::Completed, T0), vec![10, 12, 11]);
        st.sort_desc = false;
        assert_eq!(st.visible_ids(Filter::Completed, T0), vec![11, 12, 10]);
        // 待办筛选不受完成项影响。
        assert_eq!(st.visible_ids(Filter::Pending, T0), vec![13]);
    }

    // =====================================================================
    // 过滤、counts、紧急程度
    // =====================================================================

    #[test]
    fn filters_and_counts_cover_boundaries() {
        let now = T0;
        let st = state_with(vec![
            sched(1, "soon-1h", now + 1_000, 5, None),
            sched(2, "soon-exact-24h", now + 86_400, 5, None),
            sched(3, "upcoming-24h+1", now + 86_401, 5, None),
            sched(4, "overdue-1s", now - 1, 5, None),
            sched(5, "due-now", now, 5, None),
            sched(6, "done-and-past", now - 500, 5, Some(now - 100)),
            sched(7, "done-and-future", now + 100, 5, Some(now - 100)),
            sched(8, "overdue-25h", now - 90_000, 5, None),
        ]);
        assert_eq!(st.visible_ids(Filter::Pending, now), vec![8, 4, 5, 1, 2, 3]);
        assert_eq!(st.visible_ids(Filter::Soon, now), vec![5, 1, 2]);
        assert_eq!(st.visible_ids(Filter::Overdue, now), vec![8, 4]);
        assert_eq!(st.visible_ids(Filter::Completed, now), vec![6, 7]);

        let counts = st.counts(now);
        assert_eq!(counts.pending, 6);
        assert_eq!(counts.soon, 3);
        assert_eq!(counts.overdue, 2);
        assert_eq!(counts.completed, 2);
        assert_eq!(counts.nearest, Some(8));
        assert_eq!(counts.pending, counts.soon + counts.overdue + 1);

        let get = |id: u64| st.schedule(id).unwrap();
        assert_eq!(get(1).urgency(now), Urgency::Soon);
        assert_eq!(get(2).urgency(now), Urgency::Soon);
        assert_eq!(get(3).urgency(now), Urgency::Upcoming);
        assert_eq!(get(4).urgency(now), Urgency::Overdue);
        assert_eq!(get(5).urgency(now), Urgency::Soon);
        assert_eq!(get(6).urgency(now), Urgency::Completed);
        assert_eq!(get(7).urgency(now), Urgency::Completed);
        assert_eq!(get(8).urgency(now), Urgency::Overdue);

        // 正好到点不算逾期；过了才算。
        assert!(get(4).is_overdue(now));
        assert!(!get(4).is_overdue(now - 1));
        assert!(!get(5).is_overdue(now));
        assert!(get(5).is_overdue(now + 1));
        assert!(!get(3).is_overdue(now));
        // 已完成项无论是否过了截止时间都不算逾期。
        assert!(!get(6).is_overdue(now));
        assert!(!get(7).is_overdue(now));
    }

    #[test]
    fn nearest_prefers_earliest_deadline_then_smallest_id() {
        let now = T0;
        // 已完成且截止更早的项不参与 nearest；未完成中 deadline 最小者胜出。
        let st = state_with(vec![
            sched(9, "far", now + 100, 5, None),
            sched(5, "tie", now + 50, 5, None),
            sched(2, "tie", now + 50, 5, None),
            sched(7, "overdue-done", now - 100, 5, Some(now - 10)),
            sched(11, "overdue", now - 200, 5, None),
        ]);
        assert_eq!(st.counts(now).nearest, Some(11));

        // 同 deadline 取 id 较小者。
        let st2 = state_with(vec![
            sched(9, "far", now + 100, 5, None),
            sched(5, "tie", now + 50, 5, None),
            sched(2, "tie", now + 50, 5, None),
            sched(7, "old-done", now - 100, 5, Some(now - 10)),
        ]);
        assert_eq!(st2.counts(now).nearest, Some(2));

        // 全部完成 / 空列表 → None。
        let only_done = state_with(vec![sched(1, "done", now + 10, 5, Some(now - 1))]);
        assert_eq!(only_done.counts(now).nearest, None);
        let empty = AppState::default();
        assert_eq!(
            empty.counts(now),
            Counts {
                pending: 0,
                soon: 0,
                overdue: 0,
                completed: 0,
                nearest: None,
            }
        );
    }

    #[test]
    fn default_state_is_version_one_empty_and_date_ascending() {
        let st = AppState::default();
        assert_eq!(st.version, 1);
        assert_eq!(APP_VERSION, 1);
        assert!(st.schedules.is_empty());
        assert_eq!(st.theme, ThemeSettings::default());
        assert_eq!(st.theme.preset, "sky");
        assert_eq!(st.sort_mode, SortMode::Date);
        assert!(!st.sort_desc);
        assert_eq!(st.visible_ids(Filter::Pending, T0), Vec::<u64>::new());
        assert_eq!(st.visible_ids(Filter::Completed, T0), Vec::<u64>::new());
        let counts = st.counts(T0);
        assert_eq!(counts.pending, 0);
        assert_eq!(counts.completed, 0);
        assert_eq!(counts.nearest, None);
        assert_eq!(st.schedule(1), None);
        assert_eq!(st.next_id(), 1);

        // serde 缺失字段时回退到同一默认值。
        let from_empty: AppState = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, AppState::default());
    }

    // =====================================================================
    // 增删改、撤销恢复、完成切换、权重 clamp、排序辅助
    // =====================================================================

    #[test]
    fn add_schedule_trims_clamps_and_increments_ids() {
        let mut st = AppState::default();
        let d = T0 + 3_600;
        let id1 = st.add_schedule("  提交周报  ", "  整理本周进度  ", d, 0, T0);
        assert_eq!(id1, 1);
        let id2 = st.add_schedule("评审", "带原型", d + 60, 255, T0 + 10);
        assert_eq!(id2, 2);
        assert!(id2 > id1);
        let id3 = st.add_schedule("   ", "  ", d + 120, 7, T0 + 20);
        assert_eq!(id3, 3);
        assert!(id3 > id2);

        let s1 = st.schedule(id1).unwrap();
        assert_eq!(s1.title, "提交周报");
        assert_eq!(s1.note, "整理本周进度");
        assert_eq!(s1.deadline, d);
        assert_eq!(s1.weight, 1); // 0 → clamp 到 1
        assert_eq!(s1.created_at, T0);
        assert_eq!(s1.completed_at, None);
        assert!(!s1.is_completed());

        let s2 = st.schedule(id2).unwrap();
        assert_eq!(s2.weight, 10); // 255 → clamp 到 10
        assert_eq!(s2.created_at, T0 + 10);

        let s3 = st.schedule(id3).unwrap();
        assert_eq!(s3.title, "");
        assert_eq!(s3.note, "");
        assert_eq!(s3.weight, 7);

        assert_eq!(st.schedules.len(), 3);
        assert_eq!(st.schedule(999), None);
        assert_eq!(st.add_schedule("x", "", d, 5, T0 + 30), 4);
        assert_eq!(st.next_id(), 5);
    }

    #[test]
    fn update_schedule_keeps_created_and_completed_timestamps() {
        let mut st = AppState::default();
        let id = st.add_schedule("旧标题", "旧备注", T0 + 100, 5, T0 - 50);
        assert_eq!(st.toggle_completed(id, T0 - 10), Some(true));
        assert_eq!(st.schedule(id).unwrap().completed_at, Some(T0 - 10));

        assert!(st.update_schedule(id, "  新标题  ", "  新备注  ", T0 + 999, 0));
        let s = st.schedule(id).unwrap();
        assert_eq!(s.title, "新标题");
        assert_eq!(s.note, "新备注");
        assert_eq!(s.deadline, T0 + 999);
        assert_eq!(s.weight, 1); // clamp
        assert_eq!(s.created_at, T0 - 50);
        assert_eq!(s.completed_at, Some(T0 - 10)); // 完成状态不变
        assert_eq!(s.id, id);

        assert!(st.update_schedule(id, "再改", "", T0 + 1_000, 200));
        let s = st.schedule(id).unwrap();
        assert_eq!(s.weight, 10); // clamp
        assert_eq!(s.completed_at, Some(T0 - 10));
        assert_eq!(s.created_at, T0 - 50);

        let snapshot = st.clone();
        assert!(!st.update_schedule(404, "不存在", "n", T0, 5));
        assert_eq!(st, snapshot);
    }

    #[test]
    fn delete_returns_schedule_and_index_and_restore_inserts_back() {
        let mut st = AppState::default();
        let a = st.add_schedule("A", "na", T0 + 100, 4, T0);
        let b = st.add_schedule("B", "nb", T0 + 200, 6, T0);
        let c = st.add_schedule("C", "nc", T0 + 300, 8, T0);
        assert_eq!((a, b, c), (1, 2, 3));

        let (removed, idx) = st.delete_schedule(b).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(removed.id, b);
        assert_eq!(removed.title, "B");
        assert_eq!(removed.note, "nb");
        assert_eq!(removed.weight, 6);
        assert_eq!(removed.created_at, T0);
        assert_eq!(removed.completed_at, None);
        assert_eq!(
            st.schedules.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![a, c]
        );
        assert!(st.delete_schedule(b).is_none());
        assert_eq!(st.schedules.len(), 2);

        // 按原索引插回。
        st.restore_schedule(removed.clone(), 1);
        assert_eq!(
            st.schedules.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![a, b, c]
        );
        assert_eq!(st.schedule(b).unwrap(), &removed);
        assert_eq!(st.schedules[1], removed);

        // 索引越界 → clamp 到末尾。
        let (removed_a, idx_a) = st.delete_schedule(a).unwrap();
        assert_eq!(idx_a, 0);
        st.restore_schedule(removed_a, 999);
        assert_eq!(
            st.schedules.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![b, c, a]
        );

        // 插回开头。
        let (removed_a2, _) = st.delete_schedule(a).unwrap();
        st.restore_schedule(removed_a2, 0);
        assert_eq!(
            st.schedules.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![a, b, c]
        );

        // 恢复时若 id 冲突，自动分配新 id，绝不产生重复。
        st.restore_schedule(removed.clone(), 0);
        assert_eq!(st.schedules.len(), 4);
        let mut ids: Vec<u64> = st.schedules.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 4);
        assert!(st.schedules.iter().all(|s| s.id >= 1));
        assert_eq!(st.schedules[0].title, "B");
        assert_ne!(st.schedules[0].id, b);
        assert_eq!(st.schedule(b).unwrap().title, "B");
        assert_eq!(st.schedule(b).unwrap().note, "nb");

        // 撤销删除的日程权重也会被 clamp（防御外部构造的非法值）。
        let mut weird = sched(77, "奇怪的权重", T0 + 1, 200, None);
        weird.weight = 200;
        st.restore_schedule(weird, 0);
        assert_eq!(st.schedules[0].id, 77);
        assert_eq!(st.schedules[0].weight, 10);
    }

    #[test]
    fn set_weight_and_toggle_completed() {
        let mut st = AppState::default();
        let id = st.add_schedule("任务", "", T0 + 100, 5, T0);

        assert!(st.set_weight(id, 0));
        assert_eq!(st.schedule(id).unwrap().weight, 1);
        assert!(st.set_weight(id, 255));
        assert_eq!(st.schedule(id).unwrap().weight, 10);
        assert!(st.set_weight(id, 7));
        assert_eq!(st.schedule(id).unwrap().weight, 7);
        assert!(!st.set_weight(404, 5));
        assert_eq!(st.schedule(id).unwrap().weight, 7);

        assert_eq!(st.toggle_completed(404, T0), None);
        assert_eq!(st.toggle_completed(id, T0 + 50), Some(true));
        let s = st.schedule(id).unwrap();
        assert_eq!(s.completed_at, Some(T0 + 50));
        assert!(s.is_completed());
        assert_eq!(s.urgency(T0 + 60), Urgency::Completed);
        assert!(!s.is_overdue(T0 + 1_000_000));
        assert_eq!(s.created_at, T0);

        assert_eq!(st.toggle_completed(id, T0 + 70), Some(false));
        let s = st.schedule(id).unwrap();
        assert_eq!(s.completed_at, None);
        assert!(!s.is_completed());
        assert_eq!(s.created_at, T0);
        // 取消完成后，若已过截止时间应重新视为逾期。
        assert_eq!(s.urgency(T0 + 200), Urgency::Overdue);

        // 已逾期任务标记完成后不再计入 overdue。
        let overdue = st.add_schedule("已逾期", "", T0 - 10, 5, T0 - 100);
        assert_eq!(st.counts(T0).overdue, 1);
        assert_eq!(st.toggle_completed(overdue, T0), Some(true));
        assert_eq!(st.counts(T0).overdue, 0);
        assert_eq!(st.counts(T0).completed, 1);
        assert_eq!(st.schedule(overdue).unwrap().created_at, T0 - 100);
        assert_eq!(st.schedule(overdue).unwrap().deadline, T0 - 10);
    }

    #[test]
    fn sort_mode_and_direction_helpers() {
        let mut st = AppState::default();
        assert_eq!(st.sort_mode, SortMode::Date);
        assert!(!st.sort_desc);

        st.toggle_sort_direction();
        assert!(st.sort_desc);

        st.set_sort_mode(SortMode::Date);
        assert_eq!(st.sort_mode, SortMode::Date);
        assert!(!st.sort_desc); // Date → 升序

        st.set_sort_mode(SortMode::Weight);
        assert_eq!(st.sort_mode, SortMode::Weight);
        assert!(st.sort_desc); // Weight → 降序

        st.toggle_sort_direction();
        assert!(!st.sort_desc);
        assert_eq!(st.sort_mode, SortMode::Weight);

        st.set_sort_mode(SortMode::Date);
        assert!(!st.sort_desc);
        st.set_sort_mode(SortMode::Weight);
        assert!(st.sort_desc);
        st.toggle_sort_direction();
        st.toggle_sort_direction();
        assert!(st.sort_desc);
    }

    // =====================================================================
    // 时间格式化 / 倒计时
    // =====================================================================

    #[test]
    fn weekday_cn_maps_monday_to_sunday() {
        let expected = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
        for (offset, expect) in expected.iter().enumerate() {
            let date = NaiveDate::from_ymd_opt(2026, 12, 21 + offset as u32).unwrap();
            assert_eq!(weekday_cn(date), *expect, "2026-12-{}", 21 + offset);
        }
        assert_eq!(weekday_cn(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()), "周一");
        assert_eq!(weekday_cn(NaiveDate::from_ymd_opt(2027, 1, 3).unwrap()), "周日");
        assert_eq!(weekday_cn(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()), "周一");
    }

    #[test]
    fn format_deadline_same_year_and_cross_year() {
        let now = timestamp(2026, 12, 20, 9, 30);
        assert_eq!(
            format_deadline(timestamp(2026, 12, 21, 18, 0), now),
            "12月21日 周一 · 18:00"
        );
        assert_eq!(
            format_deadline(timestamp(2026, 1, 2, 9, 5), now),
            "1月2日 周五 · 09:05"
        );
        // 跨年带年份。
        assert_eq!(
            format_deadline(timestamp(2027, 1, 2, 9, 0), now),
            "2027年1月2日 周六 · 09:00"
        );
        let now_2027 = timestamp(2027, 1, 1, 0, 0);
        assert_eq!(
            format_deadline(timestamp(2027, 1, 2, 9, 0), now_2027),
            "1月2日 周六 · 09:00"
        );
        // 去年的截止时间对“现在”来说也是跨年。
        assert_eq!(
            format_deadline(timestamp(2026, 12, 31, 23, 59), now_2027),
            "2026年12月31日 周四 · 23:59"
        );
    }

    #[test]
    fn format_full_datetime_includes_year_and_weekday() {
        assert_eq!(
            format_full_datetime(timestamp(2026, 12, 21, 18, 0)),
            "2026年12月21日 周一 · 18:00"
        );
        assert_eq!(
            format_full_datetime(timestamp(2027, 1, 2, 9, 0)),
            "2027年1月2日 周六 · 09:00"
        );
        assert_eq!(
            format_full_datetime(timestamp(2026, 1, 2, 9, 5)),
            "2026年1月2日 周五 · 09:05"
        );
    }

    #[test]
    fn format_completed_shows_year_only_outside_current_year() {
        let year = Local::now().year();
        assert_eq!(
            format_completed(timestamp(year, 12, 20, 18, 5)),
            "12月20日 18:05 完成"
        );
        assert_eq!(
            format_completed(timestamp(year, 1, 2, 9, 5)),
            "1月2日 09:05 完成"
        );
        assert_eq!(
            format_completed(timestamp(year - 1, 12, 20, 18, 5)),
            format!("{}年12月20日 18:05 完成", year - 1)
        );
        assert_eq!(
            format_completed(timestamp(year + 1, 1, 2, 9, 5)),
            format!("{}年1月2日 09:05 完成", year + 1)
        );
    }

    #[test]
    fn remaining_parts_decomposes_absolute_duration() {
        let now = T0;
        let r = remaining_parts(now + 90_061, now);
        assert_eq!(r.total_secs, 90_061);
        assert!(!r.overdue);
        assert_eq!((r.days, r.hours, r.minutes, r.seconds), (1, 1, 1, 1));

        let r = remaining_parts(now - 90_061, now);
        assert_eq!(r.total_secs, -90_061);
        assert!(r.overdue);
        assert_eq!((r.days, r.hours, r.minutes, r.seconds), (1, 1, 1, 1));

        let r = remaining_parts(now, now);
        assert_eq!(
            r,
            Remaining {
                total_secs: 0,
                overdue: false,
                days: 0,
                hours: 0,
                minutes: 0,
                seconds: 0,
            }
        );
        assert!(!r.overdue);

        let r = remaining_parts(now + 86_399, now);
        assert_eq!((r.days, r.hours, r.minutes, r.seconds), (0, 23, 59, 59));
        let r = remaining_parts(now + 86_400, now);
        assert_eq!((r.days, r.hours, r.minutes, r.seconds), (1, 0, 0, 0));
        let r = remaining_parts(now + 2 * 86_400 + 3 * 3_600 + 12 * 60 + 9, now);
        assert_eq!((r.days, r.hours, r.minutes, r.seconds), (2, 3, 12, 9));
        let r = remaining_parts(now - 59, now);
        assert_eq!(r.total_secs, -59);
        assert!(r.overdue);
        assert_eq!((r.days, r.hours, r.minutes, r.seconds), (0, 0, 0, 59));
    }

    #[test]
    fn countdown_display_covers_future_overdue_and_long_days() {
        let now = T0;
        assert_eq!(
            countdown_display(now + 2 * 86_400 + 3 * 3_600 + 12 * 60 + 9, now),
            "02天 03:12:09"
        );
        assert_eq!(
            countdown_display(now + 3 * 3_600 + 12 * 60 + 9, now),
            "03:12:09"
        );
        assert_eq!(countdown_display(now + 59, now), "00:00:59");
        assert_eq!(countdown_display(now, now), "00:00:00");
        assert_eq!(countdown_display(now + 86_400, now), "01天 00:00:00");
        assert_eq!(
            countdown_display(now + 123 * 86_400 + 3_600, now),
            "123天 01:00:00"
        );
        assert_eq!(
            countdown_display(now - (2 * 86_400 + 3 * 3_600 + 12 * 60 + 9), now),
            "已超时 02天 03:12:09"
        );
        assert_eq!(
            countdown_display(now - (3 * 3_600 + 12 * 60 + 9), now),
            "已超时 03:12:09"
        );
        assert_eq!(countdown_display(now - 1, now), "已超时 00:00:01");
        assert_eq!(
            countdown_display(now - 86_400, now),
            "已超时 01天 00:00:00"
        );
    }

    #[test]
    fn ring_label_reports_days_hours_minutes_soon_or_overdue() {
        let now = T0;
        assert_eq!(ring_label(now + 2 * 86_400, now), "2天");
        assert_eq!(ring_label(now + 2 * 86_400 + 3 * 3_600, now), "2天");
        assert_eq!(ring_label(now + 86_400, now), "1天");
        assert_eq!(ring_label(now + 3 * 3_600, now), "3时");
        assert_eq!(ring_label(now + 3 * 3_600 + 59 * 60, now), "3时");
        assert_eq!(ring_label(now + 12 * 60, now), "12分");
        assert_eq!(ring_label(now + 59, now), "即将");
        assert_eq!(ring_label(now, now), "即将");
        assert_eq!(ring_label(now - 1, now), "超时");
        assert_eq!(ring_label(now - 3 * 86_400, now), "超时");
    }

    #[test]
    fn relative_summary_is_human_readable() {
        let now = T0;
        assert_eq!(
            relative_summary(now + 2 * 86_400 + 3 * 3_600 + 59, now),
            "还剩 2 天 3 小时"
        );
        assert_eq!(
            relative_summary(now + 3 * 3_600 + 25 * 60 + 30, now),
            "还剩 3 小时 25 分"
        );
        assert_eq!(relative_summary(now + 12 * 60 + 40, now), "还剩 12 分钟");
        assert_eq!(relative_summary(now + 59, now), "不到 1 分钟");
        assert_eq!(relative_summary(now, now), "不到 1 分钟");
        assert_eq!(
            relative_summary(now - (3_600 + 5 * 60 + 40), now),
            "已超时 1 小时 5 分"
        );
        assert_eq!(
            relative_summary(now - (2 * 86_400 + 3 * 3_600 + 20 * 60), now),
            "已超时 2 天 3 小时"
        );
        assert_eq!(relative_summary(now - 12 * 60, now), "已超时 12 分钟");
        assert_eq!(relative_summary(now - 30, now), "已超时 不到 1 分钟");
        // 低一级为 0 时省略。
        assert_eq!(relative_summary(now + 86_400, now), "还剩 1 天");
        assert_eq!(relative_summary(now + 3_600, now), "还剩 1 小时");
        assert_eq!(relative_summary(now - 86_400, now), "已超时 1 天");
        assert_eq!(relative_summary(now - 3_600, now), "已超时 1 小时");
    }

    #[test]
    fn greeting_covers_each_day_period() {
        let cases = [
            (0, "晚上好"),
            (4, "晚上好"),
            (5, "早上好"),
            (8, "早上好"),
            (9, "上午好"),
            (11, "上午好"),
            (12, "中午好"),
            (13, "中午好"),
            (14, "下午好"),
            (17, "下午好"),
            (18, "晚上好"),
            (23, "晚上好"),
        ];
        for (hour, expected) in cases {
            let ts = timestamp(2026, 6, 15, hour, 0);
            assert_eq!(greeting(ts), expected, "hour={hour}");
        }
    }

    #[test]
    fn weight_label_maps_ranges() {
        let cases = [
            (0, "轻量"),
            (1, "轻量"),
            (3, "轻量"),
            (4, "常规"),
            (6, "常规"),
            (7, "重要"),
            (8, "重要"),
            (9, "关键"),
            (10, "关键"),
            (255, "关键"),
        ];
        for (weight, expected) in cases {
            assert_eq!(weight_label(weight), expected, "weight={weight}");
        }
    }

    #[test]
    fn local_timestamp_roundtrip_and_invalid_input() {
        let ts = timestamp(2026, 12, 21, 18, 0);
        let dt = local_from_ts(ts);
        assert_eq!(dt.year(), 2026);
        assert_eq!(dt.month(), 12);
        assert_eq!(dt.day(), 21);
        assert_eq!(dt.hour(), 18);
        assert_eq!(dt.minute(), 0);
        assert_eq!(dt.second(), 0);
        assert_eq!(dt.weekday(), Weekday::Mon);
        assert_eq!(timestamp_from_local(dt.date(), 18, 0), Some(ts));

        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        assert_eq!(timestamp_from_local(date, 24, 0), None);
        assert_eq!(timestamp_from_local(date, 0, 60), None);
        assert_eq!(timestamp_from_local(date, 0, 0).map(local_from_ts), Some(date.and_hms_opt(0, 0, 0).unwrap()));
        assert!(timestamp_from_local(date, 23, 59).is_some());

        // 闰年 2 月 29 日可正常换算。
        let leap_day = NaiveDate::from_ymd_opt(2028, 2, 29).unwrap();
        let leap_ts = timestamp_from_local(leap_day, 9, 30).unwrap();
        assert_eq!(local_from_ts(leap_ts).date(), leap_day);
    }

    // =====================================================================
    // 月历
    // =====================================================================

    #[test]
    fn shift_month_handles_carries_and_borrows() {
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        assert_eq!(shift_month(2026, 12, 12), (2027, 12));
        assert_eq!(shift_month(2026, 1, -12), (2025, 1));
        assert_eq!(shift_month(2026, 3, 0), (2026, 3));
        assert_eq!(shift_month(2026, 6, -5), (2026, 1));
        assert_eq!(shift_month(2026, 8, 5), (2027, 1));
        assert_eq!(shift_month(2026, 3, -15), (2024, 12));
        assert_eq!(shift_month(2024, 2, 1), (2024, 3)); // 闰年
    }

    #[test]
    fn month_calendar_december_2026_is_monday_first_with_six_rows() {
        let rows = month_calendar(2026, 12);
        assert_eq!(rows.len(), 6);
        // 2026-12-01 是周二 → 周一开头时第一格为 None。
        assert_eq!(
            rows[0],
            [None, Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)]
        );
        assert_eq!(
            rows[1],
            [Some(7), Some(8), Some(9), Some(10), Some(11), Some(12), Some(13)]
        );
        assert_eq!(
            rows[2],
            [Some(14), Some(15), Some(16), Some(17), Some(18), Some(19), Some(20)]
        );
        assert_eq!(
            rows[3],
            [Some(21), Some(22), Some(23), Some(24), Some(25), Some(26), Some(27)]
        );
        assert_eq!(
            rows[4],
            [Some(28), Some(29), Some(30), Some(31), None, None, None]
        );
        assert_eq!(rows[5], [None; 7]);

        let days: Vec<u32> = rows.iter().flatten().flatten().copied().collect();
        assert_eq!(days, (1..=31).collect::<Vec<u32>>());
    }

    #[test]
    fn month_calendar_handles_monday_start_leap_years_and_sixth_row() {
        // 2026-02：2 月 1 日是周日，共 28 天，全部落在第一列之后。
        let feb = month_calendar(2026, 2);
        assert_eq!(feb.len(), 6);
        assert_eq!(feb[0], [None, None, None, None, None, None, Some(1)]);
        assert_eq!(
            feb[4],
            [Some(23), Some(24), Some(25), Some(26), Some(27), Some(28), None]
        );
        assert_eq!(feb[5], [None; 7]);
        assert_eq!(feb.iter().flatten().filter(|d| d.is_some()).count(), 28);

        // 2026-06：6 月 1 日就是周一，第一行直接从 1 开始。
        let jun = month_calendar(2026, 6);
        assert_eq!(
            jun[0],
            [Some(1), Some(2), Some(3), Some(4), Some(5), Some(6), Some(7)]
        );
        assert_eq!(jun[4], [Some(29), Some(30), None, None, None, None, None]);
        assert_eq!(jun[5], [None; 7]);
        assert_eq!(jun.iter().flatten().filter(|d| d.is_some()).count(), 30);

        // 2026-08：8 月 1 日是周六，31 日落在第 6 行（验证 6 行足够）。
        let aug = month_calendar(2026, 8);
        assert_eq!(aug.len(), 6);
        assert_eq!(
            aug[0],
            [None, None, None, None, None, Some(1), Some(2)]
        );
        assert_eq!(aug[5], [Some(31), None, None, None, None, None, None]);
        assert_eq!(aug.iter().flatten().filter(|d| d.is_some()).count(), 31);

        // 2028 闰年 2 月有 29 天。
        let leap = month_calendar(2028, 2);
        assert_eq!(leap.len(), 6);
        assert_eq!(leap.iter().flatten().filter(|d| d.is_some()).count(), 29);
        assert!(leap.iter().flatten().any(|d| *d == Some(29)));

        // 非法月份：6 行全 None，不 panic。
        for (y, m) in [(2026, 0), (2026, 13)] {
            let bad = month_calendar(y, m);
            assert_eq!(bad.len(), 6);
            assert!(bad.iter().all(|row| row.iter().all(|c| c.is_none())));
        }
    }

    // =====================================================================
    // 快捷截止时间
    // =====================================================================

    #[test]
    fn quick_deadline_in_one_hour_rounds_up_to_five_minutes() {
        let base = timestamp(2026, 12, 20, 10, 0);
        assert_eq!(
            quick_deadline(QuickDeadline::InOneHour, base),
            timestamp(2026, 12, 20, 11, 0)
        );
        // 已是 5 分钟整：保持不变。
        assert_eq!(
            quick_deadline(QuickDeadline::InOneHour, base + 300),
            timestamp(2026, 12, 20, 11, 5)
        );
        // 超出 1 秒 → 向上取整到下一个 5 分钟。
        assert_eq!(
            quick_deadline(QuickDeadline::InOneHour, base + 301),
            timestamp(2026, 12, 20, 11, 10)
        );
        assert_eq!(
            quick_deadline(QuickDeadline::InOneHour, base + 150),
            timestamp(2026, 12, 20, 11, 5)
        );
        assert_eq!(
            quick_deadline(QuickDeadline::InOneHour, base + 59),
            timestamp(2026, 12, 20, 11, 5)
        );
        assert_eq!(
            quick_deadline(QuickDeadline::InOneHour, base + 299),
            timestamp(2026, 12, 20, 11, 5)
        );
        // 跨日：23:58:30 + 1h = 00:58:30 → 次日 01:00。
        let late = timestamp(2026, 12, 20, 23, 58) + 30;
        assert_eq!(
            quick_deadline(QuickDeadline::InOneHour, late),
            timestamp(2026, 12, 21, 1, 0)
        );
        for offset in [0, 1, 59, 60, 61, 150, 299, 300, 301, 1234, 3599] {
            let now = base + offset;
            let got = quick_deadline(QuickDeadline::InOneHour, now);
            assert_eq!(got % 300, 0, "offset={offset}");
            assert!(got >= now + 3_600, "offset={offset}");
            assert!(got - (now + 3_600) < 300, "offset={offset}");
            assert!(got > now);
        }
    }

    #[test]
    fn quick_deadline_tonight_rolls_to_tomorrow_when_passed() {
        assert_eq!(
            quick_deadline(QuickDeadline::Tonight, timestamp(2026, 12, 20, 10, 0)),
            timestamp(2026, 12, 20, 21, 0)
        );
        assert_eq!(
            quick_deadline(QuickDeadline::Tonight, timestamp(2026, 12, 20, 20, 59)),
            timestamp(2026, 12, 20, 21, 0)
        );
        // 正好 21:00 视为已到点，顺延到明天。
        assert_eq!(
            quick_deadline(QuickDeadline::Tonight, timestamp(2026, 12, 20, 21, 0)),
            timestamp(2026, 12, 21, 21, 0)
        );
        assert_eq!(
            quick_deadline(QuickDeadline::Tonight, timestamp(2026, 12, 20, 23, 59)),
            timestamp(2026, 12, 21, 21, 0)
        );
        // 跨年：12 月 31 日晚 → 次年 1 月 1 日 21:00。
        assert_eq!(
            quick_deadline(QuickDeadline::Tonight, timestamp(2026, 12, 31, 21, 30)),
            timestamp(2027, 1, 1, 21, 0)
        );
        for minute in [0, 1, 20 * 60, 20 * 60 + 59, 21 * 60, 21 * 60 + 1, 23 * 60 + 59] {
            let now = timestamp(2026, 12, 20, 0, 0) + minute * 60;
            let got = quick_deadline(QuickDeadline::Tonight, now);
            assert!(got > now);
            let dt = local_from_ts(got);
            assert_eq!((dt.hour(), dt.minute()), (21, 0));
        }
    }

    #[test]
    fn quick_deadline_tomorrow_morning_is_always_next_day_nine() {
        let nine = timestamp(2026, 12, 21, 9, 0);
        assert_eq!(
            quick_deadline(QuickDeadline::TomorrowMorning, timestamp(2026, 12, 20, 8, 0)),
            nine
        );
        assert_eq!(
            quick_deadline(QuickDeadline::TomorrowMorning, timestamp(2026, 12, 20, 12, 0)),
            nine
        );
        assert_eq!(
            quick_deadline(QuickDeadline::TomorrowMorning, timestamp(2026, 12, 20, 23, 59)),
            nine
        );
        // 跨年。
        assert_eq!(
            quick_deadline(QuickDeadline::TomorrowMorning, timestamp(2026, 12, 31, 23, 59)),
            timestamp(2027, 1, 1, 9, 0)
        );
        // 不论当前几点，结果都严格晚于 now，且为次日 09:00。
        for minute in [0, 8 * 60, 9 * 60, 12 * 60, 23 * 60 + 59] {
            let now = timestamp(2026, 12, 20, 0, 0) + minute * 60;
            let got = quick_deadline(QuickDeadline::TomorrowMorning, now);
            assert!(got > now);
            let dt = local_from_ts(got);
            assert_eq!(dt.date(), NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
            assert_eq!((dt.hour(), dt.minute()), (9, 0));
        }
    }

    #[test]
    fn quick_deadline_next_monday_is_seven_days_later_on_monday() {
        // 2026-12-21 周一 → 7 天后的周一 09:00。
        assert_eq!(
            quick_deadline(QuickDeadline::NextMonday, timestamp(2026, 12, 21, 10, 0)),
            timestamp(2026, 12, 28, 9, 0)
        );
        // 周一 08:00 —— 仍然按“今天周一取 7 天后”，不是当天 09:00。
        assert_eq!(
            quick_deadline(QuickDeadline::NextMonday, timestamp(2026, 12, 21, 8, 0)),
            timestamp(2026, 12, 28, 9, 0)
        );
        // 周日 → 明天（周一）09:00。
        assert_eq!(
            quick_deadline(QuickDeadline::NextMonday, timestamp(2026, 12, 20, 10, 0)),
            timestamp(2026, 12, 21, 9, 0)
        );
        // 周二 → 下周一。
        assert_eq!(
            quick_deadline(QuickDeadline::NextMonday, timestamp(2026, 12, 22, 10, 0)),
            timestamp(2026, 12, 28, 9, 0)
        );
        // 周六 → 下周一。
        assert_eq!(
            quick_deadline(QuickDeadline::NextMonday, timestamp(2026, 12, 26, 10, 0)),
            timestamp(2026, 12, 28, 9, 0)
        );
        // 2026-12-20（周日）至 12-27（周日）连续验证：结果必为 09:00 的周一，1..=7 天后。
        for day in 20..=27 {
            let now = timestamp(2026, 12, day, 10, 0);
            let got = quick_deadline(QuickDeadline::NextMonday, now);
            assert!(got > now, "day={day}");
            let dt = local_from_ts(got);
            assert_eq!(dt.weekday(), Weekday::Mon, "day={day}");
            assert_eq!((dt.hour(), dt.minute()), (9, 0), "day={day}");
            let diff = (dt.date() - local_from_ts(now).date()).num_days();
            assert!((1..=7).contains(&diff), "day={day}, diff={diff}");
        }
    }

    // =====================================================================
    // 示例数据
    // =====================================================================

    #[test]
    fn new_demo_has_five_pending_and_one_completed() {
        let now = timestamp(2026, 12, 20, 17, 41) + 16;
        let state = new_demo(now);
        assert_eq!(state.version, 1);
        assert_eq!(state.schedules.len(), 6);
        assert_eq!(state.schedules.iter().filter(|s| !s.is_completed()).count(), 5);
        assert_eq!(state.schedules.iter().filter(|s| s.is_completed()).count(), 1);
        assert_eq!(state.sort_mode, SortMode::Date);
        assert!(!state.sort_desc);
        assert_eq!(state.theme, ThemeSettings::default());

        let mut ids: Vec<u64> = state.schedules.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 6);
        assert!(state.schedules.iter().all(|s| s.id >= 1));
        assert!(state.schedules.iter().all(|s| s.deadline % 60 == 0));
        assert!(state.schedules.iter().all(|s| (1..=10).contains(&s.weight)));

        let mut pending: Vec<&Schedule> = state
            .schedules
            .iter()
            .filter(|s| !s.is_completed())
            .collect();
        pending.sort_by_key(|s| s.deadline);
        let deltas: Vec<i64> = pending.iter().map(|s| s.deadline - now).collect();
        let ranges = [
            (3 * 3_600, 4 * 3_600),
            (86_400, 86_400 + 60),
            (3 * 86_400, 3 * 86_400 + 60),
            (6 * 86_400, 6 * 86_400 + 60),
            (9 * 86_400, 9 * 86_400 + 60),
        ];
        for (delta, (lo, hi)) in deltas.iter().zip(ranges) {
            assert!(
                *delta >= lo && *delta < hi,
                "delta={delta} not in [{lo},{hi})"
            );
        }

        let titles: Vec<&str> = state.schedules.iter().map(|s| s.title.as_str()).collect();
        assert!(titles.iter().any(|t| t.contains("课程设计终稿")));
        assert!(titles.iter().any(|t| t.contains("产品方案评审会")));
        assert!(state
            .schedules
            .iter()
            .all(|s| !s.title.is_empty() && !s.note.is_empty()));
        assert!(state.schedules.iter().all(|s| s.created_at < now));
        assert!(pending.iter().all(|s| s.completed_at.is_none()));
        assert!(pending.iter().all(|s| s.created_at < now));

        let done: Vec<&Schedule> = state
            .schedules
            .iter()
            .filter(|s| s.is_completed())
            .collect();
        assert_eq!(done.len(), 1);
        let done = done[0];
        assert_eq!(done.title, "缴纳本学期住宿费");
        let completed_at = done.completed_at.unwrap();
        assert!(completed_at < now);
        assert!(completed_at > done.created_at);
        assert!(done.deadline < now);
        assert!(done.created_at < now);

        // 权重覆盖 4..=9（待办 4/6/7/8/9，已完成 5）。
        let weights: HashSet<u8> = state.schedules.iter().map(|s| s.weight).collect();
        for w in 4..=9u8 {
            assert!(weights.contains(&w), "missing weight {w}");
        }

        let counts = state.counts(now);
        assert_eq!(counts.pending, 5);
        assert_eq!(counts.overdue, 0);
        assert_eq!(counts.completed, 1);
        // 只有约 3 小时后的那条落在 24h 内；约 1 天后的那条是 24h44s 之后 → Upcoming。
        assert_eq!(counts.soon, 1);
        assert_eq!(counts.nearest, Some(pending[0].id));
        assert_eq!(
            state.visible_ids(Filter::Pending, now),
            pending.iter().map(|s| s.id).collect::<Vec<_>>()
        );
        assert_eq!(state.visible_ids(Filter::Completed, now), vec![done.id]);

        // 示例数据本身应已满足所有约束，normalize 不应改动它。
        let mut copy = state.clone();
        copy.normalize();
        assert_eq!(copy, state);
    }

    #[test]
    fn new_demo_aligns_to_minute_and_handles_year_rollover() {
        let now = timestamp(2026, 12, 31, 23, 30);
        let state = new_demo(now);
        let mut pending: Vec<&Schedule> = state
            .schedules
            .iter()
            .filter(|s| !s.is_completed())
            .collect();
        pending.sort_by_key(|s| s.deadline);
        assert_eq!(pending[0].deadline - now, 3 * 3_600);
        assert_eq!(pending[1].deadline - now, 86_400);
        // 3 小时与正好 24 小时都算 Soon。
        assert_eq!(state.counts(now).soon, 2);
        assert!(pending.iter().all(|s| s.deadline > now && s.deadline % 60 == 0));
        assert_eq!(local_from_ts(pending[1].deadline).year(), 2027);
        for s in &state.schedules {
            assert!(s.created_at < now);
        }
        let done = state.schedules.iter().find(|s| s.is_completed()).unwrap();
        assert!(done.completed_at.unwrap() < now);
    }

    // =====================================================================
    // serde
    // =====================================================================

    #[test]
    fn schedule_serde_is_backward_compatible() {
        let partial: Schedule = serde_json::from_str(r#"{"id":7,"title":"只有标题"}"#).unwrap();
        assert_eq!(partial.id, 7);
        assert_eq!(partial.title, "只有标题");
        assert_eq!(partial.note, "");
        assert_eq!(partial.deadline, 0);
        assert_eq!(partial.weight, 5);
        assert_eq!(partial.created_at, 0);
        assert_eq!(partial.completed_at, None);
        assert!(!partial.is_completed());

        let s = Schedule {
            id: 3,
            title: "标题".into(),
            note: "备注\n带换行".into(),
            deadline: T0 + 123,
            weight: 8,
            created_at: T0 - 456,
            completed_at: Some(T0 - 1),
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: Schedule = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        assert!(json.contains("\"completed_at\""));
        // 未知字段不应导致读取失败（向后兼容）。
        let extra: Schedule =
            serde_json::from_str(r#"{"id":1,"title":"t","future_field":"ignored"}"#).unwrap();
        assert_eq!(extra.title, "t");
    }

    #[test]
    fn enums_use_snake_case_and_sort_mode_is_lenient() {
        assert_eq!(serde_json::to_string(&SortMode::Date).unwrap(), "\"date\"");
        assert_eq!(serde_json::to_string(&SortMode::Weight).unwrap(), "\"weight\"");
        assert_eq!(serde_json::from_str::<SortMode>("\"date\"").unwrap(), SortMode::Date);
        assert_eq!(
            serde_json::from_str::<SortMode>("\"weight\"").unwrap(),
            SortMode::Weight
        );
        // 未知/损坏的排序值回退 Date，而不是让整份数据作废。
        assert_eq!(
            serde_json::from_str::<SortMode>("\"bogus\"").unwrap(),
            SortMode::Date
        );
        assert_eq!(serde_json::from_str::<SortMode>("null").unwrap(), SortMode::Date);
        assert_eq!(serde_json::from_str::<SortMode>("42").unwrap(), SortMode::Date);
        assert_eq!(SortMode::default(), SortMode::Date);

        for (filter, text) in [
            (Filter::Pending, "pending"),
            (Filter::Soon, "soon"),
            (Filter::Overdue, "overdue"),
            (Filter::Completed, "completed"),
        ] {
            let json = serde_json::to_string(&filter).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(serde_json::from_str::<Filter>(&json).unwrap(), filter);
        }

        for (urgency, text) in [
            (Urgency::Completed, "completed"),
            (Urgency::Overdue, "overdue"),
            (Urgency::Soon, "soon"),
            (Urgency::Upcoming, "upcoming"),
        ] {
            let json = serde_json::to_string(&urgency).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(serde_json::from_str::<Urgency>(&json).unwrap(), urgency);
        }

        for quick in [
            QuickDeadline::InOneHour,
            QuickDeadline::Tonight,
            QuickDeadline::TomorrowMorning,
            QuickDeadline::NextMonday,
        ] {
            let json = serde_json::to_string(&quick).unwrap();
            assert_eq!(serde_json::from_str::<QuickDeadline>(&json).unwrap(), quick);
        }
        assert_eq!(QuickDeadline::default(), QuickDeadline::InOneHour);
    }

    #[test]
    fn app_state_serde_roundtrip_and_missing_fields() {
        let mut st = state_with(vec![
            sched(1, "A", T0 + 100, 7, None),
            sched(2, "B", T0 - 100, 9, Some(T0 - 50)),
        ]);
        st.theme.preset = "mint".into();
        st.theme.background_strength = 0.7;
        st.theme.corner_radius = 18.0;
        st.sort_mode = SortMode::Weight;
        st.sort_desc = true;
        let json = serde_json::to_string(&st).unwrap();
        let back: AppState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, st);
        assert!(json.contains("\"sort_mode\":\"weight\""));
        assert!(json.contains("\"version\":1"));

        let minimal: AppState = serde_json::from_str(r#"{"schedules":[]}"#).unwrap();
        assert_eq!(minimal.version, 1);
        assert_eq!(minimal.theme, ThemeSettings::default());
        assert_eq!(minimal.sort_mode, SortMode::Date);
        assert!(!minimal.sort_desc);

        // ThemeSettings 自身也带 serde(default)：只写 preset 时其余字段回退。
        let partial_theme: AppState = serde_json::from_str(
            r#"{"version":1,"schedules":[],"theme":{"preset":"night"},"sort_mode":"weight","sort_desc":true}"#,
        )
        .unwrap();
        assert_eq!(partial_theme.theme.preset, "night");
        assert_eq!(
            partial_theme.theme.background_strength,
            ThemeSettings::default().background_strength
        );
        assert_eq!(partial_theme.sort_mode, SortMode::Weight);
        assert!(partial_theme.sort_desc);
    }

    // =====================================================================
    // 持久化
    // =====================================================================

    #[test]
    fn state_dir_prefers_env_and_falls_back_to_exe_data_dir() {
        let _lock = env_lock();
        let temp = TempDir::new("statedir");
        {
            let _env = EnvGuard::set("SHIJIAN_DATA_DIR", &temp.path);
            assert_eq!(state_dir(), temp.path);
            assert_eq!(state_path(), temp.path.join("state.json"));
        }
        let exe_dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        {
            let _env = EnvGuard::remove("SHIJIAN_DATA_DIR");
            assert_eq!(state_dir(), exe_dir.join("data"));
            assert_eq!(state_path(), exe_dir.join("data").join("state.json"));
        }
        {
            // 空值/空白视为未设置，回退到 exe 目录。
            let _env = EnvGuard::set("SHIJIAN_DATA_DIR", "");
            assert_eq!(state_dir(), exe_dir.join("data"));
        }
        {
            let _env = EnvGuard::set("SHIJIAN_DATA_DIR", "   ");
            assert_eq!(state_dir(), exe_dir.join("data"));
        }
    }

    #[test]
    fn save_to_and_load_from_roundtrip_is_pretty_and_leaves_no_temp_files() {
        let temp = TempDir::new("roundtrip");
        let path = temp.path.join("nested").join("dir").join("state.json");
        let mut st = state_with(vec![
            sched(1, "提交课程设计终稿", T0 + 3_600, 9, None),
            sched(2, "已完成", T0 - 3_600, 4, Some(T0 - 100)),
        ]);
        st.schedules[0].note = "带 \"引号\" 与换行\n的备注".into();
        st.theme.preset = "mint".into();
        st.theme.background_strength = 0.6;
        st.theme.corner_radius = 20.0;
        st.sort_mode = SortMode::Weight;
        st.sort_desc = false;

        save_to(&path, &st).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.ends_with('\n'), "文件应以换行结尾");
        assert!(raw.contains("\"version\": 1"));
        assert!(raw.contains("\n  \"schedules\": ["));
        assert!(raw.contains("\n    {"));
        let entries: Vec<String> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["state.json".to_string()], "不应残留临时文件");

        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded, st);

        // 覆盖已有文件（走临时文件 + 原子替换）。
        let mut st2 = st.clone();
        st2.sort_desc = true;
        st2.schedules[0].weight = 3;
        st2.schedules.truncate(1);
        save_to(&path, &st2).unwrap();
        let loaded2 = load_from(&path).unwrap();
        assert_eq!(loaded2, st2);
        let entries2: Vec<String> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries2, vec!["state.json".to_string()]);

        // 默认状态也能往返。
        let empty_path = temp.path.join("empty.json");
        save_to(&empty_path, &AppState::default()).unwrap();
        assert_eq!(load_from(&empty_path).unwrap(), AppState::default());
    }

    #[test]
    fn load_from_reports_errors_for_missing_and_corrupt_files() {
        let temp = TempDir::new("loaderr");
        let missing = temp.path.join("nope.json");
        let err = load_from(&missing).unwrap_err();
        assert!(err.contains("无法读取"), "err={err}");

        let bad = temp.path.join("bad.json");
        fs::write(&bad, "{ not valid json").unwrap();
        let err = load_from(&bad).unwrap_err();
        assert!(err.contains("解析失败"), "err={err}");
        assert!(err.contains("bad.json"));

        fs::write(&bad, "").unwrap();
        assert!(load_from(&bad).is_err());
        // 字段类型不匹配同样应报错（`schedules` 必须是数组）。
        fs::write(&bad, r#"{"schedules": "not-an-array"}"#).unwrap();
        assert!(load_from(&bad).is_err());
        fs::write(&bad, "not json at all").unwrap();
        assert!(load_from(&bad).is_err());
    }

    #[test]
    fn save_to_reports_error_when_directory_cannot_be_created() {
        let temp = TempDir::new("saveerr");
        let blocker = temp.path.join("blocker");
        fs::write(&blocker, "not a directory").unwrap();
        let path = blocker.join("state.json");
        let err = save_to(&path, &AppState::default()).unwrap_err();
        assert!(err.contains("无法"), "err={err}");
        // 失败时不应在 blocker 内留下任何东西（它本来就是个文件）。
        assert!(blocker.is_file());
    }

    #[test]
    fn load_or_seed_creates_demo_on_first_run_and_loads_afterwards() {
        let _lock = env_lock();
        let temp = TempDir::new("seed");
        let _env = EnvGuard::set("SHIJIAN_DATA_DIR", &temp.path);
        let path = temp.path.join("state.json");
        assert!(!path.exists());

        let first = load_or_seed(T0);
        assert_eq!(first.kind, LoadKind::Seeded);
        assert_eq!(first.state, new_demo(T0));
        assert!(first.message.is_some());
        assert!(path.exists());
        let on_disk = load_from(&path).unwrap();
        assert_eq!(on_disk, new_demo(T0));
        assert_eq!(on_disk.schedules.len(), 6);

        let second = load_or_seed(T0 + 5_000);
        assert_eq!(second.kind, LoadKind::Loaded);
        assert!(second.message.is_none());
        assert_eq!(second.state, on_disk);
    }

    #[test]
    fn load_or_seed_loads_saved_state_without_reseeding() {
        let _lock = env_lock();
        let temp = TempDir::new("load");
        let _env = EnvGuard::set("SHIJIAN_DATA_DIR", &temp.path);
        let mut custom = state_with(vec![
            sched(42, "只保留这一条", T0 + 7_200, 6, None),
            sched(43, "已完成项", T0 - 7_200, 9, Some(T0 - 100)),
        ]);
        custom.theme.preset = "night".into();
        custom.sort_mode = SortMode::Weight;
        custom.sort_desc = false;
        save_state(&custom).unwrap();

        let res = load_or_seed(T0);
        assert_eq!(res.kind, LoadKind::Loaded);
        assert_eq!(res.state, custom);
        assert_eq!(res.message, None);
        assert_eq!(res.state.schedules.len(), 2);
    }

    #[test]
    fn load_or_seed_backs_up_corrupt_json_and_recovers_demo() {
        let _lock = env_lock();
        let temp = TempDir::new("recover");
        let _env = EnvGuard::set("SHIJIAN_DATA_DIR", &temp.path);
        let path = temp.path.join("state.json");
        let corrupt = "{ this is definitely not json";
        fs::write(&path, corrupt).unwrap();

        let res = load_or_seed(T0);
        assert_eq!(res.kind, LoadKind::Recovered);
        assert_eq!(res.state, new_demo(T0));
        let backups = backup_files(&temp.path);
        assert_eq!(backups.len(), 1, "应生成一个 state.corrupt-*.json 备份");
        assert_eq!(fs::read_to_string(&backups[0]).unwrap(), corrupt);
        let backup_name = backups[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let msg = res.message.as_deref().unwrap_or("");
        assert!(msg.contains(&backup_name), "message={msg}");
        assert!(msg.contains("备份"), "message={msg}");

        // 新的 state.json 已可正常读取。
        assert!(path.exists());
        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded, new_demo(T0));

        // 同一秒内再次损坏：备份文件不应互相覆盖，也不应残留临时文件。
        let corrupt2 = r#"{"schedules": "broken", "theme": 42}"#;
        fs::write(&path, corrupt2).unwrap();
        let res2 = load_or_seed(T0);
        assert_eq!(res2.kind, LoadKind::Recovered);
        assert_eq!(res2.state, new_demo(T0));
        let backups2 = backup_files(&temp.path);
        assert_eq!(backups2.len(), 2);
        assert!(backups2.contains(&backups[0]));
        let newer = backups2.iter().find(|p| !backups.contains(p)).unwrap();
        assert_eq!(fs::read_to_string(newer).unwrap(), corrupt2);

        let mut names: Vec<String> = fs::read_dir(&temp.path)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert!(
            names
                .iter()
                .all(|n| n == "state.json"
                    || (n.starts_with("state.corrupt-") && n.ends_with(".json"))),
            "names={names:?}"
        );
    }

    #[test]
    fn load_from_clamps_values_and_repairs_duplicate_ids() {
        let temp = TempDir::new("normalize");
        let path = temp.path.join("state.json");
        let raw = r#"{
            "version": 7,
            "sort_mode": "bogus",
            "schedules": [
                {"id": 2, "title": "A", "deadline": 100, "weight": 0},
                {"id": 2, "title": "B", "deadline": 200, "weight": 200},
                {"id": 0, "title": "C", "deadline": 300, "weight": 80},
                {"id": 5, "title": "D", "deadline": 400, "weight": 5, "completed_at": 50}
            ],
            "theme": {"preset": "   ", "background_strength": 9.0, "corner_radius": -3.0}
        }"#;
        fs::write(&path, raw).unwrap();
        let st = load_from(&path).unwrap();

        assert_eq!(st.version, 1, "version 归一为当前 schema 版本");
        assert_eq!(st.sort_mode, SortMode::Date, "未知排序值回退 Date");
        assert_eq!(st.schedules.len(), 4);

        let weights: Vec<u8> = st.schedules.iter().map(|s| s.weight).collect();
        assert_eq!(weights, vec![1, 10, 10, 5]);
        let ids: Vec<u64> = st.schedules.iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![2, 6, 7, 5]);
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 4);
        assert!(ids.iter().all(|id| *id != 0));

        let a = &st.schedules[0];
        assert_eq!(a.title, "A");
        assert_eq!(a.note, "");
        assert_eq!(a.created_at, 0);
        assert_eq!(a.completed_at, None);
        assert_eq!(a.created_at, 0);
        assert_eq!(st.schedules[3].completed_at, Some(50));
        assert_eq!(st.schedules[3].title, "D");

        assert_eq!(st.theme.preset, "sky", "空白 preset 回退 sky");
        assert_eq!(st.theme.background_strength, 1.0);
        assert_eq!(st.theme.corner_radius, 10.0);
        // 9.0 越过上界 → 收到 1.0（与默认值一致）；-3.0 越过下界 → 收到 10.0。
        assert_eq!(
            st.theme.background_strength,
            ThemeSettings::default().background_strength
        );
        assert_eq!(st.theme.corner_radius, 10.0);

        // 序列化写盘后再读，应保持稳定。
        save_to(&path, &st).unwrap();
        assert_eq!(load_from(&path).unwrap(), st);
    }

    #[test]
    fn normalize_clamps_theme_bounds_and_keeps_unknown_preset_for_theme_layer() {
        let temp = TempDir::new("normalize-theme");
        let path = temp.path.join("state.json");
        let raw = r#"{"version": 7, "sort_mode": "weight", "sort_desc": false,
            "schedules": [],
            "theme": {"preset": "  mint  ", "background_strength": -5.0, "corner_radius": 99.0, "accent_override": [1,2,3], "dark_override": true}}"#;
        fs::write(&path, raw).unwrap();
        let st = load_from(&path).unwrap();
        assert_eq!(st.version, 1);
        assert_eq!(st.sort_mode, SortMode::Weight);
        assert!(!st.sort_desc); // Weight 允许升序
        assert_eq!(st.theme.preset, "mint");
        assert_eq!(st.theme.background_strength, 0.25);
        assert_eq!(st.theme.corner_radius, 22.0);
        assert_eq!(st.theme.accent_override, Some([1, 2, 3]));
        assert_eq!(st.theme.dark_override, Some(true));

        // 未知 preset 不在 model 层改写，由 theme 端回退 sky。
        fs::write(&path, r#"{"theme": {"preset": "neon"}, "schedules": []}"#).unwrap();
        let st2 = load_from(&path).unwrap();
        assert_eq!(st2.theme.preset, "neon");

        // 常规范围内的数值保持不变。
        let raw3 = r#"{"theme": {"preset": "mint", "background_strength": 0.5, "corner_radius": 16.0}, "schedules": []}"#;
        fs::write(&path, raw3).unwrap();
        let st3 = load_from(&path).unwrap();
        assert_eq!(st3.theme.background_strength, 0.5);
        assert_eq!(st3.theme.corner_radius, 16.0);
        assert_eq!(st3.version, 1);
        assert_eq!(st3.sort_mode, SortMode::Date);
    }

    #[test]
    fn load_or_seed_normalizes_loaded_state_and_reports_loaded() {
        let _lock = env_lock();
        let temp = TempDir::new("seed-normalize");
        let _env = EnvGuard::set("SHIJIAN_DATA_DIR", &temp.path);
        let path = temp.path.join("state.json");
        // 手工编辑/旧版本数据：重复 id、越界权重与主题值、未知排序。
        fs::write(
            &path,
            r#"{
                "version": 0,
                "sort_mode": "oldest",
                "schedules": [
                    {"id": 3, "title": "保留我", "deadline": 500, "weight": 77},
                    {"id": 3, "title": "重复 id 项", "deadline": 600, "weight": 0}
                ],
                "theme": {"preset": "mint", "background_strength": 0.0, "corner_radius": 100.0}
            }"#,
        )
        .unwrap();
        let res = load_or_seed(T0);
        assert_eq!(res.kind, LoadKind::Loaded, "可由正常化修复的数据不应视为损坏");
        assert_eq!(res.message, None);
        assert_eq!(res.state.version, 1);
        assert_eq!(res.state.sort_mode, SortMode::Date);
        assert_eq!(res.state.schedules.len(), 2);
        assert_eq!(res.state.schedules[0].title, "保留我");
        assert_eq!(res.state.schedules[0].weight, 10);
        assert_eq!(res.state.schedules[1].weight, 1);
        let ids: Vec<u64> = res.state.schedules.iter().map(|s| s.id).collect();
        assert_eq!(ids[0], 3);
        assert_ne!(ids[0], ids[1]);
        assert_eq!(ids[1], 4);
        assert_eq!(res.state.theme.preset, "mint");
        assert_eq!(res.state.theme.background_strength, 0.25);
        assert_eq!(res.state.theme.corner_radius, 22.0);
    }
}
