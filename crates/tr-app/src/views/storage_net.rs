//! Modern Monify/Apple Storage (Donut Charts per partition + Largest Files explorer + Disk I/O)
//! and Network (interfaces + active TCP/UDP sockets).

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tr_core::{SocketProto, format_bytes, format_rate};

use crate::app::{SocketFilter, TaskRustApp};
use crate::charts::{donut_chart, dual_telemetry_chart, meter_bar};

pub fn render(app: &TaskRustApp, cx: &mut Context<TaskRustApp>) -> AnyElement {
    let t = &app.theme;
    let snap = &app.snapshot;
    let panel_r = t.panel_radius();
    let card_r = t.card_radius();
    let chip_r = t.chip_radius();
    let pill_r = t.pill_radius();
    let grid_col = t.hairline();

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
                        .child("Disk & Network"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.muted())
                        .child("Select any partition ring to inspect its largest storage consumers"),
                ),
        )
        .child(
            div()
                .px(px(10.0))
                .py(px(4.0))
                .rounded(pill_r)
                .bg(t.bg_card())
                .border_1()
                .border_color(t.hairline())
                .text_size(px(11.0))
                .text_color(t.subtext())
                .child(format!(
                    "{} partitions · {} sockets",
                    snap.mounts.len(),
                    snap.net_sockets.len()
                )),
        );

    // --- 1. Partition Donut Charts ---
    let partition_cards = div()
        .w_full()
        .p(px(16.0))
        .rounded(panel_r)
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(14.0))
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
                        .child("Partition Capacity"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.muted())
                        .child(format!("Inspecting: {}", app.selected_mount)),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(12.0))
                .children(snap.mounts.iter().map(|m| {
                    let pct = m.used_pct();
                    let ring_col = t.heat(pct);
                    let dev_short = m
                        .device
                        .strip_prefix("/dev/")
                        .unwrap_or(&m.device)
                        .to_string();
                    let mp = m.mountpoint.clone();
                    let is_selected = app.selected_mount == m.mountpoint;

                    div()
                        .id(SharedString::from(format!("mount-card-{}", m.mountpoint)))
                        .w(px(286.0))
                        .p(px(14.0))
                        .rounded(card_r)
                        .bg(if is_selected { t.surface0() } else { t.bg_well() })
                        .border_1()
                        .border_color(if is_selected {
                            t.accent()
                        } else {
                            t.hairline()
                        })
                        .hover(|s| s.bg(t.surface0_soft()))
                        .active(|s| s.opacity(0.82))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.scan_mount(mp.clone(), cx);
                        }))
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .child(donut_chart(
                            pct,
                            94.0,
                            9.0,
                            ring_col,
                            t.surface1(),
                            format!("{pct:.0}%"),
                            "USED".to_string(),
                            t.text(),
                            t.muted(),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .items_center()
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.text())
                                                .child(m.mountpoint.clone()),
                                        )
                                        .when(is_selected, |el| {
                                            el.child(
                                                div()
                                                    .size(px(7.0))
                                                    .rounded(pill_r)
                                                    .bg(t.accent()),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.muted())
                                        .child(format!("{dev_short} · {}", m.fs_type)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.0))
                                        .pt(px(3.0))
                                        .text_size(px(11.0))
                                        .child(
                                            div()
                                                .flex()
                                                .justify_between()
                                                .child(div().text_color(t.muted()).child("Used"))
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(t.text())
                                                        .child(format_bytes(m.used_bytes)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .justify_between()
                                                .child(div().text_color(t.muted()).child("Free"))
                                                .child(
                                                    div()
                                                        .text_color(t.subtext())
                                                        .child(format_bytes(m.avail_bytes)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .justify_between()
                                                .child(div().text_color(t.muted()).child("Total"))
                                                .child(
                                                    div()
                                                        .text_color(t.muted())
                                                        .child(format_bytes(m.total_bytes)),
                                                ),
                                        ),
                                ),
                        )
                })),
        );

    // --- 2. Largest Files on Selected Partition ---
    let max_file_size = app
        .largest_files
        .first()
        .map(|f| f.size_bytes)
        .unwrap_or(1)
        .max(1);
    let sel_mount_clone = app.selected_mount.clone();

    let largest_files_panel = div()
        .w_full()
        .p(px(16.0))
        .rounded(panel_r)
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text())
                                .child("Largest Storage Consumers"),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(pill_r)
                                .bg(t.bg_well())
                                .border_1()
                                .border_color(t.hairline())
                                .text_size(px(11.0))
                                .text_color(t.subtext())
                                .child(app.selected_mount.clone()),
                        ),
                )
                .child(
                    div()
                        .id("btn-rescan-storage")
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(pill_r)
                        .bg(t.surface0())
                        .border_1()
                        .border_color(t.specular_top())
                        .hover(|s| s.bg(t.surface1()))
                        .active(|s| s.opacity(0.75))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text())
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.scan_mount(sel_mount_clone.clone(), cx);
                        }))
                        .child(if app.scanning_storage {
                            "Scanning..."
                        } else {
                            "Rescan"
                        }),
                ),
        )
        .when(app.scanning_storage && app.largest_files.is_empty(), |el| {
            el.child(
                div()
                    .py(px(16.0))
                    .text_size(px(12.0))
                    .text_color(t.muted())
                    .child(format!("Scanning largest files on {}...", app.selected_mount)),
            )
        })
        .when(!app.scanning_storage && app.largest_files.is_empty(), |el| {
            el.child(
                div()
                    .py(px(14.0))
                    .text_size(px(12.0))
                    .text_color(t.muted())
                    .child("No files >= 1 MiB found or access restricted on this partition."),
            )
        })
        .when(!app.largest_files.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(t.bg_well())
                    .rounded(chip_r)
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.muted())
                    .child(div().w(px(32.0)).child("#"))
                    .child(div().flex_1().child("FILE & LOCATION"))
                    .child(div().w(px(130.0)).child("RELATIVE SHARE"))
                    .child(div().w(px(92.0)).text_right().child("SIZE")),
            )
            .children(app.largest_files.iter().enumerate().map(|(i, f)| {
                let rel_pct = (f.size_bytes as f64 / max_file_size as f64 * 100.0) as f32;
                div()
                    .flex()
                    .items_center()
                    .px(px(10.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(t.hairline())
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(22.0))
                            .text_size(px(11.0))
                            .text_color(t.muted())
                            .child(format!("{:02}", i + 1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text())
                                    .child(f.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.muted())
                                    .child(f.parent.clone()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(126.0))
                            .child(meter_bar(rel_pct, t.accent(), t.surface0(), 5.0)),
                    )
                    .child(
                        div()
                            .w(px(92.0))
                            .text_right()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text())
                            .child(format_bytes(f.size_bytes)),
                    )
            }))
        });

    // --- 3. Disk I/O & Network Interfaces ---
    let disk_io_panel = div()
        .flex_1()
        .min_w(px(340.0))
        .p(px(16.0))
        .rounded(panel_r)
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(10.0))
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
                        .child("Disk I/O Throughput"),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .text_size(px(11.0))
                        .child(
                            div()
                                .text_color(t.text())
                                .child(format!("R {}", format_rate(snap.total_disk_read_bps))),
                        )
                        .child(
                            div()
                                .text_color(t.muted())
                                .child(format!("W {}", format_rate(snap.total_disk_write_bps))),
                        ),
                ),
        )
        .child(dual_telemetry_chart(
            app.disk_r_hist.to_vec(),
            app.disk_w_hist.to_vec(),
            t.accent_hex(),
            t.secondary_line_hex(),
            t.bg_well(),
            grid_col,
            60.0,
            card_r,
        ))
        .children(snap.disks.iter().map(|d| {
            div()
                .p(px(9.0))
                .rounded(chip_r)
                .bg(t.bg_well())
                .flex()
                .justify_between()
                .items_center()
                .text_size(px(11.5))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text())
                        .child(d.name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_color(t.text())
                                .child(format!("R {}", format_rate(d.read_bytes_per_sec))),
                        )
                        .child(
                            div()
                                .text_color(t.subtext())
                                .child(format!("W {}", format_rate(d.write_bytes_per_sec))),
                        )
                        .child(
                            div()
                                .text_color(t.muted())
                                .child(format!("{:.0}% busy", d.busy_pct)),
                        ),
                )
        }));

    let net_panel = div()
        .flex_1()
        .min_w(px(340.0))
        .p(px(16.0))
        .rounded(panel_r)
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(10.0))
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
                        .child("Network Interfaces"),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.0))
                        .text_size(px(11.0))
                        .child(
                            div()
                                .text_color(t.text())
                                .child(format!("↓ {}", format_rate(snap.total_net_rx_bps))),
                        )
                        .child(
                            div()
                                .text_color(t.muted())
                                .child(format!("↑ {}", format_rate(snap.total_net_tx_bps))),
                        ),
                ),
        )
        .child(dual_telemetry_chart(
            app.net_rx_hist.to_vec(),
            app.net_tx_hist.to_vec(),
            t.accent_hex(),
            t.secondary_line_hex(),
            t.bg_well(),
            grid_col,
            60.0,
            card_r,
        ))
        .children(snap.net_interfaces.iter().map(|iface| {
            div()
                .p(px(9.0))
                .rounded(chip_r)
                .bg(t.bg_well())
                .flex()
                .justify_between()
                .items_center()
                .text_size(px(11.5))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .size(px(7.0))
                                .rounded(pill_r)
                                .bg(if iface.is_up { t.ok() } else { t.muted() }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text())
                                        .child(iface.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted())
                                        .child(iface.ipv4.as_deref().unwrap_or("no ipv4").to_string()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .text_color(t.text())
                                .child(format!("↓ {}", format_rate(iface.rx_bytes_per_sec))),
                        )
                        .child(
                            div()
                                .text_color(t.muted())
                                .child(format!("↑ {}", format_rate(iface.tx_bytes_per_sec))),
                        ),
                )
        }));

    // --- 4. Active Network Sockets ---
    let filtered_sockets: Vec<_> = snap
        .net_sockets
        .iter()
        .filter(|s| match app.socket_filter {
            SocketFilter::All => true,
            SocketFilter::Listen => s.state == "LISTEN",
            SocketFilter::Tcp => matches!(s.proto, SocketProto::Tcp | SocketProto::Tcp6),
            SocketFilter::Udp => matches!(s.proto, SocketProto::Udp | SocketProto::Udp6),
        })
        .collect();

    let sock_filters = [
        (SocketFilter::All, "All"),
        (SocketFilter::Listen, "LISTEN"),
        (SocketFilter::Tcp, "TCP"),
        (SocketFilter::Udp, "UDP"),
    ];

    let sockets_panel = div()
        .w_full()
        .p(px(16.0))
        .rounded(panel_r)
        .bg(t.bg_card())
        .border_1()
        .border_color(t.hairline())
        .flex()
        .flex_col()
        .gap(px(10.0))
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
                        .child(format!("Active Sockets ({})", filtered_sockets.len())),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(3.0))
                        .p(px(3.0))
                        .rounded(pill_r)
                        .bg(t.bg_well())
                        .border_1()
                        .border_color(t.hairline())
                        .children(sock_filters.into_iter().map(|(sf, label)| {
                            let active = app.socket_filter == sf;
                            div()
                                .id(SharedString::from(format!("sock-f-{label}")))
                                .px(px(10.0))
                                .py(px(3.0))
                                .rounded(pill_r)
                                .bg(if active {
                                    t.surface0()
                                } else {
                                    rgba(0x00000000).into()
                                })
                                .active(|s| s.opacity(0.75))
                                .text_size(px(11.0))
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if active { t.text() } else { t.muted() })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.socket_filter = sf;
                                    cx.notify();
                                }))
                                .child(label)
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .px(px(10.0))
                .py(px(6.0))
                .bg(t.bg_well())
                .rounded(chip_r)
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.muted())
                .child(div().w(px(56.0)).child("PROTO"))
                .child(div().flex_1().child("LOCAL ADDRESS"))
                .child(div().flex_1().child("REMOTE ADDRESS"))
                .child(div().w(px(105.0)).child("STATE"))
                .child(div().w(px(68.0)).child("PID"))
                .child(div().w(px(150.0)).child("PROCESS")),
        )
        .children(filtered_sockets.into_iter().take(100).map(|s| {
            div()
                .flex()
                .px(px(10.0))
                .py(px(5.0))
                .text_size(px(11.5))
                .border_b_1()
                .border_color(t.hairline())
                .child(div().w(px(56.0)).text_color(t.muted()).child(s.proto.label()))
                .child(div().flex_1().text_color(t.text()).child(s.local_addr.clone()))
                .child(div().flex_1().text_color(t.muted()).child(s.remote_addr.clone()))
                .child(
                    div()
                        .w(px(105.0))
                        .text_color(if s.state == "LISTEN" {
                            t.accent()
                        } else {
                            t.subtext()
                        })
                        .child(s.state.clone()),
                )
                .child(
                    div()
                        .w(px(68.0))
                        .text_color(t.muted())
                        .child(s.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into())),
                )
                .child(div().w(px(150.0)).text_color(t.text()).child(s.process_name.clone()))
        }));

    div()
        .id("storage-net-scroll")
        .size_full()
        .overflow_y_scroll()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(page_header)
        .child(partition_cards)
        .child(largest_files_panel)
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(14.0))
                .child(disk_io_panel)
                .child(net_panel),
        )
        .child(sockets_panel)
        .into_any_element()
}
