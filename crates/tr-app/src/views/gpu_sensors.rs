//! Calm Serpantinum GPU (NVIDIA NVML + Intel DRM) and `hwmon` Hardware Sensors view.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tr_core::{GpuVendor, SensorKind, format_bytes};

use crate::app::TaskRustApp;
use crate::charts::{meter_bar, telemetry_chart};

pub fn render(app: &TaskRustApp, _cx: &mut Context<TaskRustApp>) -> AnyElement {
    let t = &app.theme;
    let snap = &app.snapshot;
    let panel_r = t.panel_radius();
    let card_r = t.card_radius();
    let chip_r = t.chip_radius();
    let grid_col = t.hairline();

    let gpu_cards = div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(12.0))
        .children(snap.gpus.iter().enumerate().map(|(idx, gpu)| {
            let vendor_label = match gpu.vendor {
                GpuVendor::Nvidia => "NVIDIA NVML",
                GpuVendor::Intel => "Intel DRM",
                GpuVendor::Amd => "AMD DRM",
                GpuVendor::Unknown => "GPU",
            };
            let vram_pct = if gpu.vram_total_bytes > 0 {
                (gpu.vram_used_bytes as f64 / gpu.vram_total_bytes as f64 * 100.0) as f32
            } else {
                0.0
            };

            div()
                .flex_1()
                .min_w(px(360.0))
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
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text())
                                        .child(gpu.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.muted())
                                        .child(format!(
                                            "{} · {}",
                                            vendor_label,
                                            gpu.pstate.as_deref().unwrap_or("Active")
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.heat(gpu.util_pct))
                                .child(format!("{:.0}%", gpu.util_pct)),
                        ),
                )
                .when(idx == 0, |el| {
                    el.child(telemetry_chart(
                        app.gpu_hist.to_vec(),
                        100.0,
                        t.accent_hex(),
                        t.bg_well(),
                        grid_col,
                        78.0,
                        card_r,
                    ))
                })
                .when(gpu.vram_total_bytes > 0, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .text_size(px(11.0))
                                    .child(div().text_color(t.muted()).child("VRAM Usage"))
                                    .child(div().text_color(t.text()).child(format!(
                                        "{} / {} ({:.1}%)",
                                        format_bytes(gpu.vram_used_bytes),
                                        format_bytes(gpu.vram_total_bytes),
                                        vram_pct
                                    ))),
                            )
                            .child(meter_bar(vram_pct, t.accent(), t.surface0(), 5.0)),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(stat_pill(
                            "Temp",
                            gpu.temp_c
                                .map(|c| format!("{c:.0} °C"))
                                .unwrap_or_else(|| "-".into()),
                            gpu.temp_c
                                .map(|c| t.temp_color(c))
                                .unwrap_or_else(|| t.muted()),
                            chip_r,
                            t,
                        ))
                        .child(stat_pill(
                            "Power",
                            match (gpu.power_w, gpu.power_limit_w) {
                                (Some(w), Some(lim)) => format!("{w:.1}W / {lim:.0}W"),
                                (Some(w), None) => format!("{w:.1} W"),
                                _ => "-".into(),
                            },
                            t.text(),
                            chip_r,
                            t,
                        ))
                        .child(stat_pill(
                            "Core Clock",
                            gpu.clock_mhz
                                .map(|m| format!("{m} MHz"))
                                .unwrap_or_else(|| "-".into()),
                            t.text(),
                            chip_r,
                            t,
                        ))
                        .child(stat_pill(
                            "Mem Clock",
                            gpu.mem_clock_mhz
                                .map(|m| format!("{m} MHz"))
                                .unwrap_or_else(|| "-".into()),
                            t.text(),
                            chip_r,
                            t,
                        ))
                        .child(stat_pill(
                            "Fan",
                            gpu.fan_pct
                                .map(|f| format!("{f}%"))
                                .unwrap_or_else(|| "-".into()),
                            t.text(),
                            chip_r,
                            t,
                        )),
                )
        }));

    let temps: Vec<_> = snap
        .sensors
        .iter()
        .filter(|s| s.kind == SensorKind::Temperature)
        .collect();
    let fans: Vec<_> = snap
        .sensors
        .iter()
        .filter(|s| s.kind == SensorKind::FanRpm)
        .collect();
    let powers: Vec<_> = snap
        .sensors
        .iter()
        .filter(|s| s.kind == SensorKind::PowerWatt)
        .collect();

    let sensors_panel = div()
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
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text())
                        .child("Hardware Sensors"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.muted())
                        .child(format!(
                            "{} temps · {} fans · {} power",
                            temps.len(),
                            fans.len(),
                            powers.len()
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .children(temps.into_iter().map(|s| {
                    div()
                        .w(px(210.0))
                        .p(px(9.0))
                        .rounded(chip_r)
                        .bg(t.bg_well())
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text())
                                        .child(s.label.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted())
                                        .child(s.chip.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.temp_color(s.value))
                                .child(format!("{:.1}°C", s.value)),
                        )
                }))
                .children(fans.into_iter().map(|s| {
                    div()
                        .w(px(210.0))
                        .p(px(9.0))
                        .rounded(chip_r)
                        .bg(t.bg_well())
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text())
                                        .child(s.label.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted())
                                        .child(s.chip.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text())
                                .child(format!("{:.0} RPM", s.value)),
                        )
                }))
                .children(powers.into_iter().map(|s| {
                    div()
                        .w(px(210.0))
                        .p(px(9.0))
                        .rounded(chip_r)
                        .bg(t.bg_well())
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text())
                                        .child(s.label.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted())
                                        .child(s.chip.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text())
                                .child(format!("{:.1} W", s.value)),
                        )
                })),
        );

    div()
        .id("gpu-sensors-scroll")
        .size_full()
        .overflow_y_scroll()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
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
                        .child("GPU & Hardware Sensors"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.muted())
                        .child("Real-time NVIDIA NVML, Intel DRM, and Linux hwmon telemetry"),
                ),
        )
        .child(gpu_cards)
        .child(sensors_panel)
        .into_any_element()
}

fn stat_pill(
    label: &str,
    val: String,
    color: Hsla,
    radius: Pixels,
    t: &crate::theme::AppTheme,
) -> AnyElement {
    div()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(radius)
        .bg(t.bg_well())
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(10.0))
                .text_color(t.muted())
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(val),
        )
        .into_any_element()
}
