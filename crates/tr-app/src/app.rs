//! Main `TaskRustApp` GPUI entity: state management, async telemetry bridge, keybinds, and shell chrome.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use futures::StreamExt;
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tr_core::{
    LargestFileEntry, ProcessDetail, ProcessRow, RingBuffer, SerpantinumTheme, SortColumn,
    SystemSnapshot, SystemdScope, SystemdUnit, build_process_rows, format_uptime,
};
use tr_linux::{
    CollectorHandle, ProcSignal, SystemdAction, inspect_process, list_systemd_units,
    read_serpantinum_theme, read_unit_logs, renice_process, run_unit_action, scan_largest_files,
    send_signal, set_cpu_affinity, spawn_collector, watch_serpantinum_theme,
};

use crate::theme::{AppTheme, ThemeMode};
use crate::views;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Overview,
    Processes,
    GpuSensors,
    Disk,
    Network,
    Systemd,
}

impl ActiveTab {
    pub fn all() -> &'static [Self] {
        &[
            Self::Overview,
            Self::Processes,
            Self::GpuSensors,
            Self::Disk,
            Self::Network,
            Self::Systemd,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Processes => "Processes",
            Self::GpuSensors => "GPU & Sensors",
            Self::Disk => "Disk",
            Self::Network => "Network",
            Self::Systemd => "Systemd",
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Overview => "1",
            Self::Processes => "2",
            Self::GpuSensors => "3",
            Self::Disk => "4",
            Self::Network => "5",
            Self::Systemd => "6",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Summary,
    Files,
    Ports,
    Env,
    Affinity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketFilter {
    All,
    Listen,
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemdFilter {
    All,
    Active,
    Failed,
    Inactive,
}

pub struct TaskRustApp {
    pub focus_handle: FocusHandle,
    pub _collector: CollectorHandle,
    pub snapshot: Arc<SystemSnapshot>,

    // Fixed-size telemetry history ring buffers (96 samples)
    pub cpu_hist: RingBuffer<f32>,
    pub mem_hist: RingBuffer<f32>,
    pub gpu_hist: RingBuffer<f32>,
    pub disk_r_hist: RingBuffer<f32>,
    pub disk_w_hist: RingBuffer<f32>,
    pub net_rx_hist: RingBuffer<f32>,
    pub net_tx_hist: RingBuffer<f32>,

    // Navigation & Theme
    pub active_tab: ActiveTab,
    pub theme_mode: ThemeMode,
    pub synced_theme: Option<SerpantinumTheme>,
    pub theme: AppTheme,

    // Sampling controls
    pub paused: bool,
    pub interval_ms: u64,

    // Process manager state
    pub filter_text: String,
    pub filter_focused: bool,
    pub sort_col: SortColumn,
    pub sort_desc: bool,
    pub tree_mode: bool,
    pub collapsed_pids: HashSet<i32>,
    pub cached_rows: Vec<ProcessRow>,
    pub selected_pid: Option<i32>,
    pub inspector_open: bool,
    pub inspector_tab: InspectorTab,
    pub selected_detail: Option<ProcessDetail>,

    // Network socket filter & Largest storage scanner
    pub socket_filter: SocketFilter,
    pub selected_mount: String,
    pub largest_files: Vec<LargestFileEntry>,
    pub scanning_storage: bool,
    pub storage_scanned: bool,

    // Systemd state
    pub systemd_scope: SystemdScope,
    pub systemd_filter: SystemdFilter,
    pub systemd_units: Vec<SystemdUnit>,
    pub selected_unit: Option<String>,
    pub unit_logs: Vec<String>,
    pub systemd_loaded: bool,

    // Action feedback toast
    pub toast: Option<(String, bool, Instant)>,
}

impl TaskRustApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let synced_theme = read_serpantinum_theme();
        let theme_mode = ThemeMode::ModernObsidian;
        let theme = AppTheme::preset(theme_mode, synced_theme.as_ref());
        Self::sync_gpui_theme(&theme, cx);

        let collector = spawn_collector(1000);
        let rx_snap = collector.rx.clone();

        // Bridge background collector channel into GPUI async executor
        let (async_tx, mut async_rx) = futures::channel::mpsc::unbounded::<Arc<SystemSnapshot>>();
        std::thread::Builder::new()
            .name("tr-bridge".to_string())
            .spawn(move || {
                while let Ok(snap) = rx_snap.recv() {
                    if async_tx.unbounded_send(snap).is_err() {
                        break;
                    }
                }
            })
            .ok();

        cx.spawn(async move |this, cx| {
            while let Some(snap) = async_rx.next().await {
                let updated = this.update(cx, |app, cx| {
                    app.ingest_snapshot(snap);
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        // Live Serpantinum theme watcher (~/.config/serpantinum/settings.json)
        {
            let (ttx, mut trx) = futures::channel::mpsc::unbounded::<SerpantinumTheme>();
            if let Some(w) = watch_serpantinum_theme(move |t| {
                let _ = ttx.unbounded_send(t);
            }) {
                std::mem::forget(w);
                cx.spawn(async move |this, cx| {
                    while let Some(t) = trx.next().await {
                        let _ = this.update(cx, |app, cx| {
                            app.synced_theme = Some(t);
                            if app.theme_mode == ThemeMode::SerpantinumSync {
                                app.theme =
                                    AppTheme::preset(app.theme_mode, app.synced_theme.as_ref());
                                Self::sync_gpui_theme(&app.theme, cx);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
        }

        Self {
            focus_handle,
            _collector: collector,
            snapshot: Arc::new(SystemSnapshot::default()),
            cpu_hist: RingBuffer::new(96),
            mem_hist: RingBuffer::new(96),
            gpu_hist: RingBuffer::new(96),
            disk_r_hist: RingBuffer::new(96),
            disk_w_hist: RingBuffer::new(96),
            net_rx_hist: RingBuffer::new(96),
            net_tx_hist: RingBuffer::new(96),
            active_tab: ActiveTab::Overview,
            theme_mode,
            synced_theme,
            theme,
            paused: false,
            interval_ms: 1000,
            filter_text: String::new(),
            filter_focused: false,
            sort_col: SortColumn::Cpu,
            sort_desc: true,
            tree_mode: false,
            collapsed_pids: HashSet::new(),
            cached_rows: Vec::new(),
            selected_pid: None,
            inspector_open: false,
            inspector_tab: InspectorTab::Summary,
            selected_detail: None,
            socket_filter: SocketFilter::All,
            selected_mount: "/".to_string(),
            largest_files: Vec::new(),
            scanning_storage: false,
            storage_scanned: false,
            systemd_scope: SystemdScope::System,
            systemd_filter: SystemdFilter::All,
            systemd_units: Vec::new(),
            selected_unit: None,
            unit_logs: Vec::new(),
            systemd_loaded: false,
            toast: None,
        }
    }

    fn ingest_snapshot(&mut self, snap: Arc<SystemSnapshot>) {
        self.cpu_hist.push(snap.cpu.total_pct);
        self.mem_hist.push(snap.mem.used_pct());
        let primary_gpu = snap.gpus.first().map(|g| g.util_pct).unwrap_or(0.0);
        self.gpu_hist.push(primary_gpu);
        self.disk_r_hist.push(snap.total_disk_read_bps as f32);
        self.disk_w_hist.push(snap.total_disk_write_bps as f32);
        self.net_rx_hist.push(snap.total_net_rx_bps as f32);
        self.net_tx_hist.push(snap.total_net_tx_bps as f32);

        self.snapshot = snap;
        self.rebuild_process_rows();

        // Keep inspector detail fresh when open
        if self.inspector_open {
            if let Some(pid) = self.selected_pid {
                self.selected_detail = inspect_process(pid, &self.snapshot.net_sockets);
            }
        }

        // Auto-expire toast after 4 seconds
        if let Some((_, _, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }
    }

    pub fn rebuild_process_rows(&mut self) {
        self.cached_rows = build_process_rows(
            &self.snapshot.processes,
            &self.filter_text,
            self.sort_col,
            self.sort_desc,
            self.tree_mode,
            &self.collapsed_pids,
        );
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, is_err: bool) {
        self.toast = Some((msg.into(), is_err, Instant::now()));
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        self._collector.paused.store(self.paused, Ordering::Relaxed);
    }

    pub fn cycle_interval(&mut self) {
        self.interval_ms = match self.interval_ms {
            250 => 500,
            500 => 1000,
            1000 => 2000,
            _ => 250,
        };
        self._collector
            .interval_ms
            .store(self.interval_ms, Ordering::Relaxed);
    }

    pub fn sync_gpui_theme(theme: &AppTheme, cx: &mut Context<Self>) {
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
        let gt = cx.global_mut::<gpui_kit::component::Theme>();
        gt.colors.background = theme.bg_canvas();
        gt.colors.title_bar = theme.bg_sidebar();
        gt.colors.title_bar_border = theme.hairline();
        gt.colors.foreground = theme.text();
        gt.colors.muted_foreground = theme.muted();
    }

    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        self.theme_mode = self.theme_mode.next();
        self.theme = AppTheme::preset(self.theme_mode, self.synced_theme.as_ref());
        Self::sync_gpui_theme(&self.theme, cx);
    }

    pub fn switch_tab(&mut self, tab: ActiveTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        if tab == ActiveTab::Systemd && !self.systemd_loaded {
            self.refresh_systemd(cx);
        }
        if tab == ActiveTab::Disk && !self.storage_scanned {
            let target = self
                .snapshot
                .mounts
                .iter()
                .find(|m| m.mountpoint == "/")
                .or_else(|| self.snapshot.mounts.first())
                .map(|m| m.mountpoint.clone())
                .unwrap_or_else(|| "/".to_string());
            self.scan_mount(target, cx);
        }
        cx.notify();
    }

    pub fn scan_mount(&mut self, mountpoint: String, cx: &mut Context<Self>) {
        self.selected_mount = mountpoint.clone();
        self.scanning_storage = true;
        self.storage_scanned = true;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<(String, Vec<LargestFileEntry>)>();
        std::thread::spawn(move || {
            let files = scan_largest_files(std::path::Path::new(&mountpoint), 30);
            let _ = tx.unbounded_send((mountpoint, files));
        });
        cx.spawn(async move |this, cx| {
            if let Some((mp, files)) = rx.next().await {
                let _ = this.update(cx, |app, cx| {
                    if app.selected_mount == mp {
                        app.largest_files = files;
                        app.scanning_storage = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn select_pid(&mut self, pid: i32, open_inspector: bool) {
        self.selected_pid = Some(pid);
        if open_inspector {
            self.inspector_open = true;
        }
        if self.inspector_open {
            self.selected_detail = inspect_process(pid, &self.snapshot.net_sockets);
        }
    }

    pub fn toggle_sort(&mut self, col: SortColumn) {
        if self.sort_col == col {
            self.sort_desc = !self.sort_desc;
        } else {
            self.sort_col = col;
            self.sort_desc = !matches!(col, SortColumn::Name | SortColumn::User | SortColumn::Pid);
        }
        self.rebuild_process_rows();
    }

    pub fn toggle_tree_mode(&mut self) {
        self.tree_mode = !self.tree_mode;
        self.rebuild_process_rows();
    }

    pub fn toggle_collapse(&mut self, pid: i32) {
        if !self.collapsed_pids.remove(&pid) {
            self.collapsed_pids.insert(pid);
        }
        self.rebuild_process_rows();
    }

    pub fn trigger_signal(&mut self, pid: i32, sig: ProcSignal, cx: &mut Context<Self>) {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Result<String, String>>();
        std::thread::spawn(move || {
            let res = send_signal(pid, sig).map_err(|e| e.to_string());
            let _ = tx.unbounded_send(res);
        });
        cx.spawn(async move |this, cx| {
            if let Some(res) = rx.next().await {
                let _ = this.update(cx, |app, cx| {
                    match res {
                        Ok(msg) => app.set_toast(msg, false),
                        Err(err) => app.set_toast(err, true),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn trigger_renice(&mut self, pid: i32, new_nice: i32, cx: &mut Context<Self>) {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Result<String, String>>();
        std::thread::spawn(move || {
            let res = renice_process(pid, new_nice).map_err(|e| e.to_string());
            let _ = tx.unbounded_send(res);
        });
        cx.spawn(async move |this, cx| {
            if let Some(res) = rx.next().await {
                let _ = this.update(cx, |app, cx| {
                    match res {
                        Ok(msg) => {
                            app.set_toast(msg, false);
                            if app.inspector_open && app.selected_pid == Some(pid) {
                                app.selected_detail =
                                    inspect_process(pid, &app.snapshot.net_sockets);
                            }
                        }
                        Err(err) => app.set_toast(err, true),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn toggle_affinity_core(&mut self, pid: i32, core: usize, cx: &mut Context<Self>) {
        let Some(detail) = &self.selected_detail else {
            return;
        };
        let mut next = detail.affinity_cores.clone();
        if let Some(pos) = next.iter().position(|&c| c == core) {
            if next.len() <= 1 {
                self.set_toast("Minimal 1 core CPU harus aktif untuk proses", true);
                cx.notify();
                return;
            }
            next.remove(pos);
        } else {
            next.push(core);
            next.sort_unstable();
        }

        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Result<String, String>>();
        std::thread::spawn(move || {
            let res = set_cpu_affinity(pid, &next).map_err(|e| e.to_string());
            let _ = tx.unbounded_send(res);
        });
        cx.spawn(async move |this, cx| {
            if let Some(res) = rx.next().await {
                let _ = this.update(cx, |app, cx| {
                    match res {
                        Ok(msg) => {
                            app.set_toast(msg, false);
                            app.selected_detail = inspect_process(pid, &app.snapshot.net_sockets);
                        }
                        Err(err) => app.set_toast(err, true),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn refresh_systemd(&mut self, cx: &mut Context<Self>) {
        let scope = self.systemd_scope;
        self.systemd_loaded = true;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Vec<SystemdUnit>>();
        std::thread::spawn(move || {
            let units = list_systemd_units(scope);
            let _ = tx.unbounded_send(units);
        });
        cx.spawn(async move |this, cx| {
            if let Some(units) = rx.next().await {
                let _ = this.update(cx, |app, cx| {
                    app.systemd_units = units;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn select_systemd_unit(&mut self, name: String, cx: &mut Context<Self>) {
        self.selected_unit = Some(name.clone());
        self.unit_logs = vec!["Loading journald logs...".to_string()];
        let scope = self.systemd_scope;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Vec<String>>();
        std::thread::spawn(move || {
            let logs = read_unit_logs(scope, &name, 80);
            let _ = tx.unbounded_send(logs);
        });
        cx.spawn(async move |this, cx| {
            if let Some(logs) = rx.next().await {
                let _ = this.update(cx, |app, cx| {
                    app.unit_logs = logs;
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn trigger_systemd_action(
        &mut self,
        unit: String,
        action: SystemdAction,
        cx: &mut Context<Self>,
    ) {
        let scope = self.systemd_scope;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Result<String, String>>();
        std::thread::spawn(move || {
            let res = run_unit_action(scope, &unit, action).map_err(|e| e.to_string());
            let _ = tx.unbounded_send(res);
        });
        cx.spawn(async move |this, cx| {
            if let Some(res) = rx.next().await {
                let _ = this.update(cx, |app, cx| {
                    match res {
                        Ok(msg) => {
                            app.set_toast(msg, false);
                            app.refresh_systemd(cx);
                            if let Some(sel) = app.selected_unit.clone() {
                                app.select_systemd_unit(sel, cx);
                            }
                        }
                        Err(err) => app.set_toast(err, true),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();

        if self.filter_focused {
            match key {
                "escape" => {
                    self.filter_focused = false;
                    if !self.filter_text.is_empty() {
                        self.filter_text.clear();
                        self.rebuild_process_rows();
                    }
                }
                "enter" => {
                    self.filter_focused = false;
                }
                "backspace" => {
                    self.filter_text.pop();
                    self.rebuild_process_rows();
                }
                _ => {
                    if let Some(kc) = &ev.keystroke.key_char {
                        if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                            self.filter_text.push_str(kc);
                            self.rebuild_process_rows();
                        }
                    } else if key.len() == 1
                        && !ev.keystroke.modifiers.control
                        && !ev.keystroke.modifiers.alt
                    {
                        self.filter_text.push_str(key);
                        self.rebuild_process_rows();
                    }
                }
            }
            cx.notify();
            return;
        }

        match key {
            "1" => self.switch_tab(ActiveTab::Overview, cx),
            "2" => self.switch_tab(ActiveTab::Processes, cx),
            "3" => self.switch_tab(ActiveTab::GpuSensors, cx),
            "4" => self.switch_tab(ActiveTab::Disk, cx),
            "5" => self.switch_tab(ActiveTab::Network, cx),
            "6" => self.switch_tab(ActiveTab::Systemd, cx),
            "/" => {
                if self.active_tab == ActiveTab::Overview {
                    self.active_tab = ActiveTab::Processes;
                }
                self.filter_focused = true;
                cx.notify();
            }
            "space" => {
                self.toggle_pause();
                cx.notify();
            }
            "t" => {
                self.toggle_tree_mode();
                cx.notify();
            }
            "escape" => {
                if self.inspector_open {
                    self.inspector_open = false;
                } else if !self.filter_text.is_empty() {
                    self.filter_text.clear();
                    self.rebuild_process_rows();
                }
                cx.notify();
            }
            "j" | "down" => {
                self.move_selection(1);
                cx.notify();
            }
            "k" | "up" => {
                self.move_selection(-1);
                cx.notify();
            }
            "enter" => {
                if let Some(pid) = self.selected_pid {
                    self.select_pid(pid, true);
                    cx.notify();
                }
            }
            "+" | "=" => {
                self.cycle_interval();
                cx.notify();
            }
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: isize) {
        if self.cached_rows.is_empty() {
            return;
        }
        let cur_idx = self
            .selected_pid
            .and_then(|pid| self.cached_rows.iter().position(|r| r.info.pid == pid))
            .unwrap_or(0);
        let next_idx = (cur_idx as isize + delta).clamp(0, (self.cached_rows.len() - 1) as isize)
            as usize;
        let pid = self.cached_rows[next_idx].info.pid;
        self.select_pid(pid, false);
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let snap = &self.snapshot;
        let up = format_uptime(snap.cpu.uptime_secs);
        let pill_r = t.pill_radius();

        let pause_label = if self.paused { "Paused" } else { "Live" };
        let interval_label = format!("{}ms", self.interval_ms);
        let theme_label = self.theme_mode.label();

        let bat_chip = if snap.battery.present {
            format!(
                "BAT {}%{}",
                snap.battery.pct,
                snap.battery
                    .power_w
                    .map(|w| format!(" · {w:.0}W"))
                    .unwrap_or_default()
            )
        } else {
            String::new()
        };

        // Tactile Uiverse-inspired recessed pill control cluster
        let control_cluster = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .p(px(3.0))
            .rounded(pill_r)
            .bg(t.bg_well())
            .border_1()
            .border_color(t.hairline())
            .child(
                div()
                    .id("btn-pause")
                    .px(px(10.0))
                    .py(px(3.0))
                    .rounded(pill_r)
                    .bg(if self.paused {
                        t.accent_soft()
                    } else {
                        t.surface0()
                    })
                    .hover(|s| s.bg(t.surface1()))
                    .active(|s| s.opacity(0.75))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if self.paused { t.accent() } else { t.text() })
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_pause();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(6.0))
                            .rounded(pill_r)
                            .bg(if self.paused { t.warning() } else { t.ok() }),
                    )
                    .child(pause_label),
            )
            .child(
                div()
                    .id("btn-interval")
                    .px(px(9.0))
                    .py(px(3.0))
                    .rounded(pill_r)
                    .hover(|s| s.bg(t.surface0()))
                    .active(|s| s.opacity(0.75))
                    .text_size(px(11.0))
                    .text_color(t.subtext())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cycle_interval();
                        cx.notify();
                    }))
                    .child(interval_label),
            )
            .child(
                div()
                    .id("btn-theme")
                    .px(px(9.0))
                    .py(px(3.0))
                    .rounded(pill_r)
                    .hover(|s| s.bg(t.surface0()))
                    .active(|s| s.opacity(0.75))
                    .text_size(px(11.0))
                    .text_color(t.subtext())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cycle_theme(cx);
                        cx.notify();
                    }))
                    .child(theme_label),
            );

        let right_bar = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .when(!bat_chip.is_empty(), |el| {
                el.child(
                    div()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded(pill_r)
                        .bg(t.surface0_soft())
                        .text_size(px(11.0))
                        .text_color(t.subtext())
                        .child(bat_chip),
                )
            })
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.muted())
                    .child(format!("UP {up}")),
            )
            .child(control_cluster);

        div()
            .w_full()
            .bg(t.bg_sidebar())
            .child(
                TitleBar::new()
                    .h(px(40.0))
                    .bg(t.bg_sidebar())
                    .border_color(t.hairline())
                    .child(
                    div()
                        .w_full()
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(16.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .size(px(20.0))
                                        .rounded(px(6.0))
                                        .bg(t.accent())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.on_accent())
                                        .child("T"),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text())
                                        .child("TaskRust"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.muted())
                                        .child(format!(
                                            "{} · {}",
                                            snap.hostname, snap.kernel
                                        )),
                                ),
                        )
                        .child(right_bar),
                ),
            )
            .into_any_element()
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let snap = &self.snapshot;
        let card_r = t.card_radius();

        let nav_items = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(ActiveTab::all().iter().copied().map(|tab| {
                let active = self.active_tab == tab;
                div()
                    .id(SharedString::from(format!("tab-{tab:?}")))
                    .w_full()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(card_r)
                    .bg(if active {
                        t.surface0()
                    } else {
                        rgba(0x00000000).into()
                    })
                    .border_1()
                    .border_color(if active {
                        t.specular_top()
                    } else {
                        rgba(0x00000000).into()
                    })
                    .hover(|s| {
                        s.bg(if active {
                            t.surface0()
                        } else {
                            t.surface0_soft()
                        })
                    })
                    .active(|s| s.opacity(0.8))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_tab(tab, cx);
                    }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .child(
                                div()
                                    .size(px(6.0))
                                    .rounded(px(99.0))
                                    .bg(if active {
                                        t.accent()
                                    } else {
                                        t.surface2_dot()
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if active { t.text() } else { t.muted() })
                                    .child(tab.label()),
                            ),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(5.0))
                            .bg(if active {
                                t.bg_well()
                            } else {
                                rgba(0x00000000).into()
                            })
                            .text_size(px(10.0))
                            .text_color(if active { t.subtext() } else { t.muted() })
                            .child(tab.shortcut()),
                    )
            }));

        let cpu_pct = snap.cpu.total_pct;
        let mem_pct = snap.mem.used_pct();
        let sysmon_card = div()
            .w_full()
            .p(px(12.0))
            .rounded(t.panel_radius())
            .bg(t.bg_card())
            .border_1()
            .border_color(t.hairline())
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.muted())
                    .child("LIVE PULSE"),
            )
            .child(
                div()
                    .flex()
                    .justify_around()
                    .items_center()
                    .child(crate::charts::donut_chart(
                        cpu_pct,
                        62.0,
                        6.0,
                        t.heat(cpu_pct),
                        t.surface0(),
                        format!("{cpu_pct:.0}%"),
                        "CPU".to_string(),
                        t.text(),
                        t.muted(),
                    ))
                    .child(crate::charts::donut_chart(
                        mem_pct,
                        62.0,
                        6.0,
                        t.secondary(),
                        t.surface0(),
                        format!("{mem_pct:.0}%"),
                        "RAM".to_string(),
                        t.text(),
                        t.muted(),
                    )),
            )
            .child(
                div()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(t.hairline())
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .text_size(px(10.5))
                    .text_color(t.muted())
                    .child(format!(
                        "Load  {:.2} · {:.2} · {:.2}",
                        snap.cpu.load_avg[0], snap.cpu.load_avg[1], snap.cpu.load_avg[2]
                    ))
                    .child(format!(
                        "{} tasks ({} active)",
                        snap.cpu.total_tasks, snap.cpu.running_tasks
                    )),
            );

        div()
            .w(px(210.0))
            .h_full()
            .bg(t.bg_sidebar())
            .border_r_1()
            .border_color(t.hairline())
            .p(px(12.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .px(px(10.0))
                            .pt(px(4.0))
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.muted())
                            .child("WORKSPACE"),
                    )
                    .child(nav_items),
            )
            .child(sysmon_card)
            .into_any_element()
    }
}

impl Render for TaskRustApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme.clone();
        let body = match self.active_tab {
            ActiveTab::Overview => views::overview::render(self, cx),
            ActiveTab::Processes => views::processes::render(self, cx),
            ActiveTab::GpuSensors => views::gpu_sensors::render(self, cx),
            ActiveTab::Disk => views::disk::render(self, cx),
            ActiveTab::Network => views::network::render(self, cx),
            ActiveTab::Systemd => views::systemd::render(self, cx),
        };

        let toast_el = self.toast.as_ref().map(|(msg, is_err, _)| {
            let accent = if *is_err { t.danger() } else { t.ok() };
            let bg = if *is_err {
                t.ca(t.raw.red, 30)
            } else {
                t.ca(t.raw.green, 28)
            };
            div()
                .w_full()
                .px(px(14.0))
                .py(px(6.0))
                .bg(bg)
                .border_t_1()
                .border_color(accent)
                .text_size(px(12.0))
                .text_color(accent)
                .child(msg.clone())
        });

        div()
            .id("taskrust-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg_canvas())
            .text_color(t.text())
            .font_family(SharedString::from(t.raw.font_family.clone()))
            .child(self.render_top_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .child(body),
                    ),
            )
            .children(toast_el)
    }
}
