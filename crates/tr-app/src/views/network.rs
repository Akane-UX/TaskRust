//! Dedicated Network tab: live RX/TX throughput chart, Network Interfaces cards, and Active Sockets table.

use gpui_kit::*;
use tr_core::{SocketProto, format_bytes, format_rate};

use crate::app::{SocketFilter, TaskRustApp};
use crate::charts::dual_telemetry_chart;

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
                        .child("Network"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.muted())
                        .child("Live interface bandwidth and active TCP/UDP socket connections"),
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
                    "{} interfaces · {} sockets",
                    snap.net_interfaces.len(),
                    snap.net_sockets.len()
                )),
        );

    // --- Top Bento Row: Throughput Chart (Left) + Interfaces List (Right) ---
    let throughput_card = div()
        .flex_1()
        .min_w(px(380.0))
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
                        .child("Bandwidth Throughput"),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(12.0))
                        .text_size(px(11.5))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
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
            128.0,
            card_r,
        ));

    let interfaces_card = div()
        .w(px(380.0))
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
                .text_size(px(13.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text())
                .child("Interfaces"),
        )
        .children(snap.net_interfaces.iter().map(|iface| {
            div()
                .p(px(10.0))
                .rounded(card_r)
                .bg(t.bg_well())
                .border_1()
                .border_color(t.hairline())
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
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text())
                                        .child(iface.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted())
                                        .child(format!(
                                            "{} · Σ↓ {} / Σ↑ {}",
                                            iface.ipv4.as_deref().unwrap_or("no ipv4"),
                                            format_bytes(iface.rx_total_bytes),
                                            format_bytes(iface.tx_total_bytes)
                                        )),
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

    // --- Bottom Full-Width Card: Active Network Sockets ---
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
        .children(filtered_sockets.into_iter().take(120).map(|s| {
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
        .id("network-scroll")
        .size_full()
        .overflow_y_scroll()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(page_header)
        .child(
            div()
                .w_full()
                .flex()
                .items_stretch()
                .gap(px(14.0))
                .child(throughput_card)
                .child(interfaces_card),
        )
        .child(sockets_panel)
        .into_any_element()
}
