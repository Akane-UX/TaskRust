//! Modern GPU-accelerated data visualizations: Monify-style column/bar charts, dual split charts,
//! vector Donut/Pie charts, and tactile pill meters.

use std::f32::consts::{FRAC_PI_2, TAU};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

/// Modern SaaS / Monify-style vertical column chart with subtle gridlines and highlighted latest bars.
pub fn telemetry_chart(
    samples: Vec<f32>,
    max_val: f32,
    accent_hex: u32,
    bg_color: Hsla,
    grid_color: Hsla,
    height_px: f32,
    radius: Pixels,
) -> AnyElement {
    let max_v = max_val.max(0.001);
    let body_col: Hsla = rgba((accent_hex << 8) | 0x45).into();
    let recent_col: Hsla = rgba((accent_hex << 8) | 0xC8).into();
    let cap_col: Hsla = rgb(accent_hex).into();

    div()
        .w_full()
        .h(px(height_px))
        .rounded(radius)
        .bg(bg_color)
        .overflow_hidden()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    if w <= 4.0 || h <= 4.0 {
                        return;
                    }

                    // Faint horizontal reference rules
                    for frac in [0.25_f32, 0.5, 0.75] {
                        let y = bounds.origin.y + px(h * frac);
                        window.paint_quad(fill(
                            Bounds::new(point(bounds.origin.x, y), size(px(w), px(1.0))),
                            grid_color,
                        ));
                    }

                    if samples.is_empty() {
                        return;
                    }

                    let n = samples.len();
                    let pad_x = 6.0;
                    let pad_y = 6.0;
                    let inner_w = (w - pad_x * 2.0).max(2.0);
                    let usable_h = (h - pad_y * 2.0).max(2.0);
                    let slot_w = inner_w / (n as f32);
                    let bar_w = (slot_w - 1.6).max(1.5);

                    for (i, &val) in samples.iter().enumerate() {
                        let norm = (val / max_v).clamp(0.0, 1.0);
                        let bar_h = (norm * usable_h).max(if val > 0.0 { 2.5 } else { 0.0 });
                        if bar_h <= 0.0 {
                            continue;
                        }
                        let x = bounds.origin.x + px(pad_x + (i as f32) * slot_w);
                        let y_top = bounds.origin.y + px(h - pad_y - bar_h);
                        let is_tail = i + 6 >= n;

                        let col = if is_tail { recent_col } else { body_col };
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(x, y_top), size(px(bar_w), px(bar_h))),
                            corner_radii: Corners::all(px(2.0)),
                            background: col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });

                        if !is_tail {
                            let cap_h = bar_h.min(2.0);
                            window.paint_quad(fill(
                                Bounds::new(point(x, y_top), size(px(bar_w), px(cap_h))),
                                cap_col,
                            ));
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Dual-series split column chart (Read/Write or Download/Upload).
pub fn dual_telemetry_chart(
    top_samples: Vec<f32>,
    bottom_samples: Vec<f32>,
    top_hex: u32,
    bottom_hex: u32,
    bg_color: Hsla,
    grid_color: Hsla,
    height_px: f32,
    radius: Pixels,
) -> AnyElement {
    let top_fill: Hsla = rgba((top_hex << 8) | 0x99).into();
    let bot_fill: Hsla = rgba((bottom_hex << 8) | 0x7A).into();

    let max_val = top_samples
        .iter()
        .chain(bottom_samples.iter())
        .copied()
        .fold(1024.0_f32, f32::max);

    div()
        .w_full()
        .h(px(height_px))
        .rounded(radius)
        .bg(bg_color)
        .overflow_hidden()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    if w <= 4.0 || h <= 6.0 {
                        return;
                    }
                    let mid_y = h * 0.5;
                    let half_h = (mid_y - 5.0).max(2.0);

                    window.paint_quad(fill(
                        Bounds::new(
                            point(bounds.origin.x, bounds.origin.y + px(mid_y)),
                            size(px(w), px(1.0)),
                        ),
                        grid_color,
                    ));

                    let n = top_samples.len().max(bottom_samples.len()).max(1);
                    let pad_x = 6.0;
                    let slot_w = (w - pad_x * 2.0).max(2.0) / (n as f32);
                    let bar_w = (slot_w - 1.4).max(1.4);

                    for (i, &v) in top_samples.iter().enumerate() {
                        let norm = (v / max_val).clamp(0.0, 1.0);
                        let bh = (norm * half_h).max(if v > 0.0 { 2.0 } else { 0.0 });
                        if bh <= 0.0 {
                            continue;
                        }
                        let x = bounds.origin.x + px(pad_x + (i as f32) * slot_w);
                        let y = bounds.origin.y + px(mid_y - bh - 1.0);
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(x, y), size(px(bar_w), px(bh))),
                            corner_radii: Corners::all(px(1.5)),
                            background: top_fill.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    for (i, &v) in bottom_samples.iter().enumerate() {
                        let norm = (v / max_val).clamp(0.0, 1.0);
                        let bh = (norm * half_h).max(if v > 0.0 { 2.0 } else { 0.0 });
                        if bh <= 0.0 {
                            continue;
                        }
                        let x = bounds.origin.x + px(pad_x + (i as f32) * slot_w);
                        let y = bounds.origin.y + px(mid_y + 2.0);
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(x, y), size(px(bar_w), px(bh))),
                            corner_radii: Corners::all(px(1.5)),
                            background: bot_fill.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Crisp vector GPU Donut / Pie chart for partition usage and circular gauges.
#[allow(clippy::too_many_arguments)]
pub fn donut_chart(
    pct: f32,
    diameter_px: f32,
    stroke_px: f32,
    used_color: Hsla,
    free_color: Hsla,
    center_primary: String,
    center_secondary: String,
    primary_text_color: Hsla,
    secondary_text_color: Hsla,
) -> AnyElement {
    let clamped = pct.clamp(0.0, 100.0);

    div()
        .relative()
        .size(px(diameter_px))
        .flex()
        .items_center()
        .justify_center()
        .child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    let w: f32 = bounds.size.width.into();
                    let h: f32 = bounds.size.height.into();
                    let cx = f32::from(bounds.origin.x) + w * 0.5;
                    let cy = f32::from(bounds.origin.y) + h * 0.5;
                    let radius = (w.min(h) * 0.5 - stroke_px * 0.5 - 1.5).max(4.0);

                    let steps = 72usize;
                    let mut track = PathBuilder::stroke(px(stroke_px));
                    for i in 0..=steps {
                        let angle = -FRAC_PI_2 + (i as f32 / steps as f32) * TAU;
                        let pt = point(px(cx + radius * angle.cos()), px(cy + radius * angle.sin()));
                        if i == 0 {
                            track.move_to(pt);
                        } else {
                            track.line_to(pt);
                        }
                    }
                    if let Ok(path) = track.build() {
                        window.paint_path(path, free_color);
                    }

                    if clamped > 0.2 {
                        let sweep = (clamped / 100.0) * TAU;
                        let arc_steps = ((clamped / 100.0) * 72.0).ceil().max(4.0) as usize;
                        let mut arc = PathBuilder::stroke(px(stroke_px));
                        for i in 0..=arc_steps {
                            let angle = -FRAC_PI_2 + (i as f32 / arc_steps as f32) * sweep;
                            let pt =
                                point(px(cx + radius * angle.cos()), px(cy + radius * angle.sin()));
                            if i == 0 {
                                arc.move_to(pt);
                            } else {
                                arc.line_to(pt);
                            }
                        }
                        if let Ok(path) = arc.build() {
                            window.paint_path(path, used_color);
                        }
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px((diameter_px * 0.20).clamp(11.0, 20.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(primary_text_color)
                        .child(center_primary),
                )
                .when(!center_secondary.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px((diameter_px * 0.105).clamp(8.5, 10.5)))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(secondary_text_color)
                            .child(center_secondary),
                    )
                }),
        )
        .into_any_element()
}

/// Clean recessed pill progress meter.
pub fn meter_bar(pct: f32, fill_color: Hsla, track_color: Hsla, height_px: f32) -> AnyElement {
    let frac = (pct / 100.0).clamp(0.0, 1.0);
    div()
        .w_full()
        .h(px(height_px))
        .rounded(px(height_px * 0.5))
        .bg(track_color)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(frac))
                .rounded(px(height_px * 0.5))
                .bg(fill_color),
        )
        .into_any_element()
}
