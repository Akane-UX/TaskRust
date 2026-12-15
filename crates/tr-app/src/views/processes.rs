//! Calm Serpantinum Process Manager: virtualized `uniform_list`, Tree View, signals, renice,
//! CPU affinity, and slide-in Inspector Drawer.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tr_core::{SortColumn, format_bytes, format_bytes_short, format_cpu_time, format_rate};
use tr_linux::ProcSignal;

use crate::app::{InspectorTab, TaskRustApp};

pub fn render(app: &TaskRustApp, cx: &mut Context<TaskRustApp>) -> AnyElement {
    let t = &app.theme;
    let chip_r = t.chip_radius();
    let pill_r = t.pill_radius();
    let selected_pid = app.selected_pid;
    let selected_nice = selected_pid
        .and_then(|pid| app.snapshot.processes.iter().find(|p| p.pid == pid))
        .map(|p| p.nice)
        .unwrap_or(0);

    let filter_display = if app.filter_text.is_empty() {
        if app.filter_focused {
            "Filter PID, name, user, cmd...".to_string()
        } else {
            "Press / to filter processes...".to_string()
        }
    } else if app.filter_focused {
        format!("{}|", app.filter_text)
    } else {
        app.filter_text.clone()
    };

    let toolbar = div()
        .w_full()
        .px(px(18.0))
        .py(px(12.0))
        .bg(t.bg_card())
        .border_b_1()
        .border_color(t.hairline())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .id("proc-filter-box")
                        .w(px(270.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(pill_r)
                        .bg(t.bg_well())
                        .border_1()
                        .border_color(if app.filter_focused {
                            t.accent()
                        } else {
                            t.hairline()
                        })
                        .text_size(px(12.0))
                        .text_color(if app.filter_text.is_empty() {
                            t.muted()
                        } else {
                            t.text()
                        })
                        .cursor_text()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filter_focused = true;
                            cx.notify();
                        }))
                        .child(filter_display),
                )
                .child(
                    div()
                        .id("btn-tree-toggle")
                        .px(px(11.0))
                        .py(px(5.0))
                        .rounded(pill_r)
                        .bg(if app.tree_mode {
                            t.accent()
                        } else {
                            t.surface0()
                        })
                        .border_1()
                        .border_color(if app.tree_mode {
                            t.accent()
                        } else {
                            t.hairline()
                        })
                        .active(|s| s.opacity(0.75))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if app.tree_mode {
                            t.on_accent()
                        } else {
                            t.text()
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_tree_mode();
                            cx.notify();
                        }))
                        .child(if app.tree_mode { "Tree" } else { "Flat" }),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.muted())
                        .child(format!("{} processes", app.cached_rows.len())),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .when_some(selected_pid, |el, pid| {
                    el.child(action_btn(
                        "btn-term",
                        "Terminate",
                        t.text(),
                        t.surface0_soft(),
                        chip_r,
                        cx.listener(move |this, _, _, cx| {
                            this.trigger_signal(pid, ProcSignal::Term, cx);
                        }),
                    ))
                    .child(action_btn(
                        "btn-kill",
                        "Kill -9",
                        t.danger(),
                        t.ca(t.raw.red, 28),
                        chip_r,
                        cx.listener(move |this, _, _, cx| {
                            this.trigger_signal(pid, ProcSignal::Kill, cx);
                        }),
                    ))
                    .child(action_btn(
                        "btn-stop",
                        "Pause",
                        t.subtext(),
                        t.surface0_soft(),
                        chip_r,
                        cx.listener(move |this, _, _, cx| {
                            this.trigger_signal(pid, ProcSignal::Stop, cx);
                        }),
                    ))
                    .child(action_btn(
                        "btn-cont",
                        "Resume",
                        t.subtext(),
                        t.surface0_soft(),
                        chip_r,
                        cx.listener(move |this, _, _, cx| {
                            this.trigger_signal(pid, ProcSignal::Cont, cx);
                        }),
                    ))
                    .child(action_btn(
                        "btn-nice-dec",
                        "Nice -",
                        t.subtext(),
                        t.surface0_soft(),
                        chip_r,
                        cx.listener(move |this, _, _, cx| {
                            this.trigger_renice(pid, selected_nice - 1, cx);
                        }),
                    ))
                    .child(action_btn(
                        "btn-nice-inc",
                        "Nice +",
                        t.subtext(),
                        t.surface0_soft(),
                        chip_r,
                        cx.listener(move |this, _, _, cx| {
                            this.trigger_renice(pid, selected_nice + 1, cx);
                        }),
                    ))
                    .child(action_btn(
                        "btn-inspect",
                        if app.inspector_open { "Hide" } else { "Inspect" },
                        t.on_accent(),
                        t.accent(),
                        chip_r,
                        cx.listener(move |this, _, _, cx| {
                            this.inspector_open = !this.inspector_open;
                            if this.inspector_open {
                                this.select_pid(pid, true);
                            }
                            cx.notify();
                        }),
                    ))
                }),
        );

    let sort_arrow = |col: SortColumn| -> String {
        if app.sort_col == col {
            if app.sort_desc {
                format!("{} ▼", col.label())
            } else {
                format!("{} ▲", col.label())
            }
        } else {
            col.label().to_string()
        }
    };

    let header = div()
        .w_full()
        .px(px(18.0))
        .py(px(8.0))
        .bg(t.bg_well())
        .border_b_1()
        .border_color(t.hairline())
        .flex()
        .items_center()
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.muted())
        .child(
            div()
                .id("sort-pid")
                .w(px(68.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_sort(SortColumn::Pid);
                    cx.notify();
                }))
                .child(sort_arrow(SortColumn::Pid)),
        )
        .child(
            div()
                .id("sort-name")
                .flex_1()
                .min_w(px(180.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_sort(SortColumn::Name);
                    cx.notify();
                }))
                .child(sort_arrow(SortColumn::Name)),
        )
        .child(
            div()
                .id("sort-user")
                .w(px(86.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_sort(SortColumn::User);
                    cx.notify();
                }))
                .child(sort_arrow(SortColumn::User)),
        )
        .child(div().w(px(46.0)).child("ST"))
        .child(div().w(px(36.0)).text_right().child("NI"))
        .child(div().w(px(42.0)).text_right().child("THR"))
        .child(
            div()
                .id("sort-cpu")
                .w(px(68.0))
                .text_right()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_sort(SortColumn::Cpu);
                    cx.notify();
                }))
                .child(sort_arrow(SortColumn::Cpu)),
        )
        .child(
            div()
                .id("sort-mem")
                .w(px(80.0))
                .text_right()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_sort(SortColumn::Mem);
                    cx.notify();
                }))
                .child(sort_arrow(SortColumn::Mem)),
        )
        .child(
            div()
                .id("sort-io")
                .w(px(92.0))
                .text_right()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_sort(SortColumn::DiskIo);
                    cx.notify();
                }))
                .child(sort_arrow(SortColumn::DiskIo)),
        )
        .child(div().w(px(62.0)).text_right().child("TIME"));

    let count = app.cached_rows.len();
    let list = uniform_list(
        "process-table-list",
        count,
        cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
            let t = &this.theme;
            range
                .filter_map(|idx| this.cached_rows.get(idx).map(|r| (idx, r)))
                .map(|(idx, row)| {
                    let p = &row.info;
                    let pid = p.pid;
                    let is_sel = this.selected_pid == Some(pid);
                    let indent = (row.depth as f32) * 14.0;
                    let tree_prefix = if this.tree_mode {
                        if row.has_children {
                            if row.is_collapsed { "▸ " } else { "▾ " }
                        } else if row.depth > 0 {
                            "└ "
                        } else {
                            "  "
                        }
                    } else {
                        ""
                    };
                    let io_bps = p.disk_read_bps + p.disk_write_bps;
                    let io_str = if io_bps > 1.0 {
                        format_rate(io_bps)
                    } else {
                        "-".to_string()
                    };

                    let row_bg = if is_sel {
                        t.surface0()
                    } else if idx % 2 == 1 {
                        t.ca(t.raw.mantle, 120)
                    } else {
                        rgba(0x00000000).into()
                    };

                    div()
                        .id(SharedString::from(format!("proc-row-{pid}")))
                        .w_full()
                        .h(px(29.0))
                        .px(px(18.0))
                        .flex()
                        .items_center()
                        .bg(row_bg)
                        .hover(|s| s.bg(t.surface0_soft()))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                            let open = ev.click_count() >= 2 || this.inspector_open;
                            this.select_pid(pid, open);
                            cx.notify();
                        }))
                        .text_size(px(11.5))
                        .child(div().w(px(68.0)).text_color(t.muted()).child(format!("{pid}")))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .pl(px(indent))
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .overflow_hidden()
                                .when(!tree_prefix.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .id(SharedString::from(format!("tree-tog-{pid}")))
                                            .text_color(t.accent())
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_collapse(pid);
                                                cx.notify();
                                            }))
                                            .child(tree_prefix),
                                    )
                                })
                                .child(
                                    div()
                                        .font_weight(if is_sel {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(t.text())
                                        .child(p.name.clone()),
                                ),
                        )
                        .child(div().w(px(86.0)).text_color(t.muted()).child(p.user.clone()))
                        .child(
                            div()
                                .w(px(46.0))
                                .text_color(match p.state {
                                    tr_core::ProcessState::Zombie => t.danger(),
                                    tr_core::ProcessState::Stopped => t.warning(),
                                    _ => t.muted(),
                                })
                                .child(p.state.short_label()),
                        )
                        .child(
                            div()
                                .w(px(36.0))
                                .text_right()
                                .text_color(t.muted())
                                .child(format!("{}", p.nice)),
                        )
                        .child(
                            div()
                                .w(px(42.0))
                                .text_right()
                                .text_color(t.muted())
                                .child(format!("{}", p.threads)),
                        )
                        .child(
                            div()
                                .w(px(68.0))
                                .text_right()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if p.cpu_pct >= 50.0 {
                                    t.heat(p.cpu_pct)
                                } else {
                                    t.text()
                                })
                                .child(format!("{:5.1}%", p.cpu_pct)),
                        )
                        .child(
                            div()
                                .w(px(80.0))
                                .text_right()
                                .text_color(t.subtext())
                                .child(format_bytes_short(p.mem_rss_bytes)),
                        )
                        .child(
                            div()
                                .w(px(92.0))
                                .text_right()
                                .text_color(if io_bps > 1.0 { t.text() } else { t.muted() })
                                .child(io_str),
                        )
                        .child(
                            div()
                                .w(px(62.0))
                                .text_right()
                                .text_color(t.muted())
                                .child(format_cpu_time(p.cpu_time_secs)),
                        )
                })
                .collect()
        }),
    )
    .flex_1()
    .w_full();

    let table_col = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(header)
        .child(list);

    let inspector = if app.inspector_open {
        Some(render_inspector_drawer(app, cx))
    } else {
        None
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .child(toolbar)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .child(table_col)
                .children(inspector),
        )
        .into_any_element()
}

fn render_inspector_drawer(app: &TaskRustApp, cx: &mut Context<TaskRustApp>) -> AnyElement {
    let t = &app.theme;
    let chip_r = t.chip_radius();
    let Some(detail) = &app.selected_detail else {
        return div()
            .w(px(400.0))
            .h_full()
            .bg(t.bg_card())
            .border_l_1()
            .border_color(t.hairline())
            .p(px(14.0))
            .text_size(px(12.0))
            .text_color(t.muted())
            .child("Select a process to inspect.")
            .into_any_element();
    };

    let pid = detail.pid;
    let tabs = [
        (InspectorTab::Summary, "Summary"),
        (InspectorTab::Files, "Files"),
        (InspectorTab::Ports, "Ports"),
        (InspectorTab::Affinity, "Affinity"),
        (InspectorTab::Env, "Env"),
    ];

    let tab_bar = div().flex().gap(px(4.0)).children(tabs.into_iter().map(
        |(tab, label)| {
            let active = app.inspector_tab == tab;
            div()
                .id(SharedString::from(format!("insp-tab-{label}")))
                .px(px(9.0))
                .py(px(4.0))
                .rounded(chip_r)
                .bg(if active {
                    t.accent()
                } else {
                    t.surface0_soft()
                })
                .text_size(px(11.0))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { t.on_accent() } else { t.subtext() })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.inspector_tab = tab;
                    cx.notify();
                }))
                .child(label)
        },
    ));

    let content: AnyElement = match app.inspector_tab {
        InspectorTab::Summary => div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .text_size(px(11.5))
            .child(kv_row("PID / PPID", format!("{} / {}", detail.pid, detail.ppid), t))
            .child(kv_row("User", detail.user.clone(), t))
            .child(kv_row("Threads / Nice", format!("{} / {}", detail.threads, detail.nice), t))
            .child(kv_row(
                "Memory",
                format!(
                    "RSS {} · Virt {} · Swap {}",
                    format_bytes(detail.vm_rss_bytes),
                    format_bytes(detail.vm_size_bytes),
                    format_bytes(detail.vm_swap_bytes)
                ),
                t,
            ))
            .child(kv_row("Executable", detail.exe_path.clone(), t))
            .child(kv_row("Working Dir", detail.cwd.clone(), t))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().text_color(t.muted()).text_size(px(10.0)).child("COMMAND LINE"))
                    .child(
                        div()
                            .p(px(9.0))
                            .rounded(chip_r)
                            .bg(t.bg_well())
                            .text_size(px(11.0))
                            .text_color(t.text())
                            .child(detail.cmdline.clone()),
                    ),
            )
            .into_any_element(),

        InspectorTab::Files => div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .text_size(px(11.0))
            .child(
                div()
                    .text_color(t.muted())
                    .child(format!("Open File Descriptors ({})", detail.open_files.len())),
            )
            .children(detail.open_files.iter().map(|(fd, path)| {
                div()
                    .flex()
                    .gap(px(8.0))
                    .px(px(7.0))
                    .py(px(4.0))
                    .rounded(px(5.0))
                    .bg(t.bg_well())
                    .child(div().w(px(34.0)).text_color(t.muted()).child(format!("{fd}")))
                    .child(div().flex_1().overflow_hidden().text_color(t.text()).child(path.clone()))
            }))
            .into_any_element(),

        InspectorTab::Ports => div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .text_size(px(11.0))
            .child(
                div()
                    .text_color(t.muted())
                    .child(format!("Active Sockets ({})", detail.sockets.len())),
            )
            .when(detail.sockets.is_empty(), |el| {
                el.child(
                    div()
                        .text_color(t.muted())
                        .child("No active TCP/UDP sockets owned by this PID."),
                )
            })
            .children(detail.sockets.iter().map(|s| {
                div()
                    .p(px(7.0))
                    .rounded(chip_r)
                    .bg(t.bg_well())
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(div().text_color(t.subtext()).child(s.proto.label()))
                            .child(div().text_color(t.accent()).child(s.state.clone())),
                    )
                    .child(
                        div()
                            .text_color(t.text())
                            .child(format!("{} -> {}", s.local_addr, s.remote_addr)),
                    )
            }))
            .into_any_element(),

        InspectorTab::Affinity => {
            let total_cores = app.snapshot.cpu.core_pcts.len().max(1);
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .text_size(px(11.5))
                .child(
                    div()
                        .text_color(t.muted())
                        .child("Toggle CPU cores pinned to this process:"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .children((0..total_cores).map(|core| {
                            let enabled = detail.affinity_cores.contains(&core);
                            div()
                                .id(SharedString::from(format!("aff-c-{core}")))
                                .w(px(58.0))
                                .py(px(6.0))
                                .rounded(chip_r)
                                .text_center()
                                .bg(if enabled { t.accent() } else { t.bg_well() })
                                .font_weight(if enabled {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if enabled { t.on_accent() } else { t.muted() })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_affinity_core(pid, core, cx);
                                }))
                                .child(format!("CPU {core}"))
                        })),
                )
                .into_any_element()
        }

        InspectorTab::Env => div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .text_size(px(10.5))
            .children(detail.env_vars.iter().map(|(k, v)| {
                div()
                    .p(px(6.0))
                    .rounded(px(5.0))
                    .bg(t.bg_well())
                    .flex()
                    .flex_col()
                    .child(div().text_color(t.subtext()).child(k.clone()))
                    .child(div().text_color(t.text()).child(v.clone()))
            }))
            .into_any_element(),
    };

    div()
        .w(px(400.0))
        .h_full()
        .bg(t.bg_card())
        .border_l_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .child(
            div()
                .p(px(14.0))
                .border_b_1()
                .border_color(t.hairline())
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text())
                                .child(format!("{} (PID {})", detail.name, detail.pid)),
                        )
                        .child(
                            div()
                                .id("insp-close")
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(5.0))
                                .bg(t.surface0_soft())
                                .text_size(px(11.0))
                                .text_color(t.subtext())
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.inspector_open = false;
                                    cx.notify();
                                }))
                                .child("Close"),
                        ),
                )
                .child(tab_bar),
        )
        .child(
            div()
                .id("insp-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(12.0))
                .child(content),
        )
        .into_any_element()
}

fn kv_row(label: &str, val: String, t: &crate::theme::AppTheme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(10.0))
                .text_color(t.muted())
                .child(label.to_string()),
        )
        .child(div().text_size(px(11.5)).text_color(t.text()).child(val))
        .into_any_element()
}

fn action_btn(
    id: &'static str,
    label: &'static str,
    fg: Hsla,
    bg: Hsla,
    radius: Pixels,
    handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px(px(10.0))
        .py(px(4.0))
        .rounded(radius)
        .bg(bg)
        .active(|s| s.opacity(0.75))
        .text_size(px(11.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .on_click(handler)
        .child(label)
        .into_any_element()
}
