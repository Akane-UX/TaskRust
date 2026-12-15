//! Dedicated Disk tab: Bento Grid Partition Capacity (1 highlight on top + 2 below) alongside
//! Disk I/O Throughput, plus full-width Largest Storage Consumers below.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tr_core::{MountInfo, format_bytes, format_rate};

use crate::app::TaskRustApp;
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
                        .child("Disk & Storage"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.muted())
                        .child("Click any partition card to inspect its largest storage consumers"),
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
                    "{} partitions · {} devices",
                    snap.mounts.len(),
                    snap.disks.len()
                )),
        );

    // --- Top Left: Partition Capacity Bento Grid (1 hero on top + 2 below) ---
    let mut mounts_sorted: Vec<&MountInfo> = snap.mounts.iter().collect();
    // Put root "/" first as the primary highlight card if present
    mounts_sorted.sort_by(|a, b| {
        let a_root = a.mountpoint == "/";
        let b_root = b.mountpoint == "/";
        b_root
            .cmp(&a_root)
            .then_with(|| b.total_bytes.cmp(&a.total_bytes))
    });

    let hero_card = mounts_sorted
        .first()
        .map(|m| render_mount_card(m, true, app, cx));

    let sub_rows: Vec<AnyElement> = mounts_sorted
        .iter()
        .skip(1)
        .copied()
        .collect::<Vec<_>>()
        .chunks(2)
        .map(|pair| {
            let mut row = div().w_full().flex().gap(px(12.0));
            for m in pair {
                row = row.child(render_mount_card(m, false, app, cx));
            }
            row.into_any_element()
        })
        .collect();

    let partition_bento = div()
        .flex_1()
        .min_w(px(480.0))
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
                        .child("Partition Capacity"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.muted())
                        .child(format!("Inspecting: {}", app.selected_mount)),
                ),
        )
        .children(hero_card)
        .children(sub_rows);

    // --- Top Right: Disk I/O Throughput right next to Partition Capacity ---
    let disk_io_panel = div()
        .w(px(360.0))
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
                        .child("Disk I/O Throughput"),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.muted())
                        .child("LIVE"),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .p(px(10.0))
                        .rounded(card_r)
                        .bg(t.bg_well())
                        .border_1()
                        .border_color(t.hairline())
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().text_size(px(10.0)).text_color(t.muted()).child("READ"))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text())
                                .child(format_rate(snap.total_disk_read_bps)),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .p(px(10.0))
                        .rounded(card_r)
                        .bg(t.bg_well())
                        .border_1()
                        .border_color(t.hairline())
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().text_size(px(10.0)).text_color(t.muted()).child("WRITE"))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.subtext())
                                .child(format_rate(snap.total_disk_write_bps)),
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
            110.0,
            card_r,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.muted())
                        .child("BLOCK DEVICES"),
                )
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
                                .gap(px(8.0))
                                .text_size(px(11.0))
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
                                        .child(format!("{:.0}%", d.busy_pct)),
                                ),
                        )
                })),
        );

    // --- Bottom Full-Width Panel: Largest Storage Consumers ---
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

    div()
        .id("disk-scroll")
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
                .child(partition_bento)
                .child(disk_io_panel),
        )
        .child(largest_files_panel)
        .into_any_element()
}

fn render_mount_card(
    m: &MountInfo,
    is_hero: bool,
    app: &TaskRustApp,
    cx: &mut Context<TaskRustApp>,
) -> AnyElement {
    let t = &app.theme;
    let pct = m.used_pct();
    let ring_col = t.heat(pct);
    let dev_short = m
        .device
        .strip_prefix("/dev/")
        .unwrap_or(&m.device)
        .to_string();
    let mp = m.mountpoint.clone();
    let is_selected = app.selected_mount == m.mountpoint;

    let donut_size = if is_hero { 118.0 } else { 98.0 };
    let donut_stroke = if is_hero { 11.0 } else { 9.5 };

    let card = div()
        .id(SharedString::from(format!("mount-card-{}", m.mountpoint)))
        .p(px(if is_hero { 18.0 } else { 14.0 }))
        .rounded(t.card_radius())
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
        .gap(px(if is_hero { 22.0 } else { 14.0 }))
        .child(donut_chart(
            pct,
            donut_size,
            donut_stroke,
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
                .gap(px(if is_hero { 8.0 } else { 5.0 }))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(if is_hero { 17.0 } else { 14.0 }))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text())
                                .child(m.mountpoint.clone()),
                        )
                        .when(is_selected, |el| {
                            el.child(
                                div()
                                    .size(px(8.0))
                                    .rounded(t.pill_radius())
                                    .bg(t.accent()),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(px(if is_hero { 11.5 } else { 10.5 }))
                        .text_color(t.muted())
                        .child(format!("{dev_short} · {}", m.fs_type)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .pt(px(2.0))
                        .text_size(px(if is_hero { 12.0 } else { 11.0 }))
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
        );

    if is_hero {
        card.w_full().into_any_element()
    } else {
        card.flex_1().min_w_0().into_any_element()
    }
}
