//! Modern Monify/Apple-inspired Overview Bento Dashboard: 4 Hero KPI cards + Column Telemetry + Top Processes.

use gpui_kit::*;
use tr_core::{format_bytes, format_bytes_short, format_rate};

use crate::app::{ActiveTab, TaskRustApp};
use crate::charts::{dual_telemetry_chart, meter_bar, telemetry_chart};

pub fn render(app: &TaskRustApp, cx: &mut Context<TaskRustApp>) -> AnyElement {
    let t = &app.theme;
    let snap = &app.snapshot;
    let panel_r = t.panel_radius();
    let card_r = t.card_radius();
    let grid_col = t.hairline();
    let chart_bg = t.bg_well();

    let cpu_temp_str = snap
        .cpu
        .package_temp_c
        .map(|c| format!("{c:.0}°C"))
        .unwrap_or_else(|| "-".to_string());
    let cpu_freq_str = if snap.cpu.avg_freq_mhz > 0 {
        format!("{:.2} GHz", snap.cpu.avg_freq_mhz as f32 / 1000.0)
    } else {
        "-".to_string()
    };

    let mem_pct = snap.mem.used_pct();
    let swap_pct = snap.mem.swap_pct();
    let gpu0 = snap.gpus.first();
    let gpu_pct = gpu0.map(|g| g.util_pct).unwrap_or(0.0);
    let gpu_sub = gpu0
        .map(|g| {
            if g.vram_total_bytes > 0 {
                format!(
                    "{}/{} · {}",
                    format_bytes_short(g.vram_used_bytes),
                    format_bytes_short(g.vram_total_bytes),
                    g.temp_c
                        .map(|c| format!("{c:.0}°C"))
                        .unwrap_or_else(|| "-".into())
                )
            } else {
                g.name.clone()
            }
        })
        .unwrap_or_else(|| "No GPU".into());

    // --- Page Header (Apple Wayfinding) ---
    let page_header = div()
        .w_full()
        .flex()
        .items_end()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text())
                        .child("System Overview"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.muted())
                        .child(snap.cpu.model_name.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(t.pill_radius())
                        .bg(t.bg_card())
                        .border_1()
                        .border_color(t.hairline())
                        .text_size(px(11.0))
                        .text_color(t.subtext())
                        .child(format!("{} cores · {}", snap.cpu.core_pcts.len(), cpu_freq_str)),
                ),
        );

    // --- 4 Hero KPI Cards (Monify signature row) ---
    let kpi_row = div()
        .w_full()
        .flex()
        .gap(px(12.0))
        .child(kpi_card(
            "CPU Load",
            format!("{:.1}%", snap.cpu.total_pct),
            format!("{cpu_freq_str} · {cpu_temp_str}"),
            snap.cpu.total_pct,
            t.heat(snap.cpu.total_pct),
            t,
        ))
        .child(kpi_card(
            "Memory Used",
            format_bytes(snap.mem.used_bytes),
            format!(
                "{mem_pct:.0}% of {} · Swap {swap_pct:.0}%",
                format_bytes_short(snap.mem.total_bytes)
            ),
            mem_pct,
            t.secondary(),
            t,
        ))
        .child(kpi_card(
            "Graphics",
            format!("{gpu_pct:.0}%"),
            gpu_sub,
            gpu_pct,
            t.heat(gpu_pct),
            t,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .p(px(16.0))
                .rounded(panel_r)
                .bg(t.bg_card())
                .border_1()
                .border_color(t.hairline())
                .flex()
                .flex_col()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.muted())
                        .child("Live I/O"),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_size(px(12.0))
                                .child(div().text_color(t.muted()).child("Disk"))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text())
                                        .child(format!(
                                            "R {} / W {}",
                                            format_rate(snap.total_disk_read_bps),
                                            format_rate(snap.total_disk_write_bps)
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_size(px(12.0))
                                .child(div().text_color(t.muted()).child("Net"))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text())
                                        .child(format!(
                                            "↓ {} / ↑ {}",
                                            format_rate(snap.total_net_rx_bps),
                                            format_rate(snap.total_net_tx_bps)
                                        )),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.muted())
                        .child(format!("{} active sockets", snap.net_sockets.len())),
                ),
        );

    // --- Middle Bento Split: CPU Telemetry (Left) + Memory & I/O Trends (Right) ---
    let core_grid = div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .children(snap.cpu.core_pcts.iter().enumerate().map(|(idx, &pct)| {
            div()
                .w(px(94.0))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(10.0))
                        .child(div().text_color(t.muted()).child(format!("Core {idx:02}")))
                        .child(
                            div()
                                .text_color(if pct >= 75.0 { t.heat(pct) } else { t.subtext() })
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("{pct:.0}%")),
                        ),
                )
                .child(meter_bar(pct, t.heat(pct), t.surface0(), 4.0))
        }));

    let cpu_chart_card = div()
        .flex_1()
        .min_w_0()
        .p(px(16.0))
        .rounded(panel_r)
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text())
                        .child("CPU Activity"),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(12.0))
                        .text_size(px(11.0))
                        .text_color(t.muted())
                        .child(format!("User {:.1}%", snap.cpu.user_pct))
                        .child(format!("System {:.1}%", snap.cpu.sys_pct))
                        .child(format!("I/O {:.1}%", snap.cpu.iowait_pct)),
                ),
        )
        .child(telemetry_chart(
            app.cpu_hist.to_vec(),
            100.0,
            t.accent_hex(),
            chart_bg,
            grid_col,
            102.0,
            card_r,
        ))
        .child(core_grid);

    let right_trends = div()
        .w(px(380.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .w_full()
                .p(px(16.0))
                .rounded(panel_r)
                .bg(t.bg_card())
                .border_1()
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
                                .child("Memory Trend"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.muted())
                                .child(format!("Cached {}", format_bytes_short(snap.mem.cached_bytes))),
                        ),
                )
                .child(telemetry_chart(
                    app.mem_hist.to_vec(),
                    100.0,
                    t.secondary_line_hex(),
                    chart_bg,
                    grid_col,
                    62.0,
                    card_r,
                )),
        )
        .child(
            div()
                .w_full()
                .p(px(16.0))
                .rounded(panel_r)
                .bg(t.bg_card())
                .border_1()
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
                                .child("Network Activity"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.muted())
                                .child(format!(
                                    "↓ {} · ↑ {}",
                                    format_rate(snap.total_net_rx_bps),
                                    format_rate(snap.total_net_tx_bps)
                                )),
                        ),
                )
                .child(dual_telemetry_chart(
                    app.net_rx_hist.to_vec(),
                    app.net_tx_hist.to_vec(),
                    t.accent_hex(),
                    t.secondary_line_hex(),
                    chart_bg,
                    grid_col,
                    62.0,
                    card_r,
                )),
        );

    // --- Bottom Card: Top Processes ---
    let top_procs = div()
        .w_full()
        .p(px(16.0))
        .rounded(panel_r)
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .pb(px(8.0))
                .border_b_1()
                .border_color(t.hairline())
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text())
                        .child("Top Processes"),
                )
                .child(
                    div()
                        .id("ov-all-procs")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(t.pill_radius())
                        .bg(t.surface0())
                        .hover(|s| s.bg(t.surface1()))
                        .active(|s| s.opacity(0.75))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.switch_tab(ActiveTab::Processes, cx);
                        }))
                        .child(format!("View all ({})", app.cached_rows.len())),
                ),
        )
        .child(
            div()
                .flex()
                .px(px(8.0))
                .py(px(4.0))
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.muted())
                .child(div().w(px(68.0)).child("PID"))
                .child(div().flex_1().child("PROCESS"))
                .child(div().w(px(90.0)).child("USER"))
                .child(div().w(px(56.0)).child("STATE"))
                .child(div().w(px(74.0)).text_right().child("CPU"))
                .child(div().w(px(90.0)).text_right().child("MEMORY")),
        )
        .children(app.cached_rows.iter().take(10).map(|row| {
            let p = &row.info;
            let pid = p.pid;
            let selected = app.selected_pid == Some(pid);
            div()
                .id(SharedString::from(format!("ov-p-{pid}")))
                .flex()
                .items_center()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(t.chip_radius())
                .bg(if selected {
                    t.surface0()
                } else {
                    rgba(0x00000000).into()
                })
                .hover(|s| s.bg(t.surface0_soft()))
                .active(|s| s.opacity(0.8))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_pid(pid, true);
                    this.active_tab = ActiveTab::Processes;
                    cx.notify();
                }))
                .text_size(px(12.0))
                .child(div().w(px(68.0)).text_color(t.muted()).child(format!("{pid}")))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text())
                        .child(p.name.clone()),
                )
                .child(div().w(px(90.0)).text_color(t.muted()).child(p.user.clone()))
                .child(
                    div()
                        .w(px(56.0))
                        .text_size(px(11.0))
                        .text_color(t.muted())
                        .child(p.state.short_label()),
                )
                .child(
                    div()
                        .w(px(74.0))
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if p.cpu_pct >= 45.0 {
                            t.heat(p.cpu_pct)
                        } else {
                            t.text()
                        })
                        .child(format!("{:5.1}%", p.cpu_pct)),
                )
                .child(
                    div()
                        .w(px(90.0))
                        .text_right()
                        .text_color(t.subtext())
                        .child(format_bytes_short(p.mem_rss_bytes)),
                )
        }));

    div()
        .id("overview-scroll")
        .size_full()
        .overflow_y_scroll()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(page_header)
        .child(kpi_row)
        .child(
            div()
                .w_full()
                .flex()
                .gap(px(14.0))
                .child(cpu_chart_card)
                .child(right_trends),
        )
        .child(top_procs)
        .into_any_element()
}

fn kpi_card(
    title: &'static str,
    value: String,
    subtitle: String,
    pct: f32,
    bar_color: Hsla,
    t: &crate::theme::AppTheme,
) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .p(px(16.0))
        .rounded(t.panel_radius())
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.muted())
                .child(title),
        )
        .child(
            div()
                .text_size(px(26.0))
                .font_weight(FontWeight::BOLD)
                .text_color(t.text())
                .child(value),
        )
        .child(meter_bar(pct, bar_color, t.surface0(), 5.0))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.muted())
                .child(subtitle),
        )
        .into_any_element()
}
