//! Calm Serpantinum `systemd` Service Manager (System & User units) + `journalctl` log viewer.

use gpui_kit::*;
use tr_core::SystemdScope;
use tr_linux::SystemdAction;

use crate::app::{SystemdFilter, TaskRustApp};

pub fn render(app: &TaskRustApp, cx: &mut Context<TaskRustApp>) -> AnyElement {
    let t = &app.theme;
    let card_r = t.card_radius();
    let chip_r = t.chip_radius();

    let filtered: Vec<_> = app
        .systemd_units
        .iter()
        .filter(|u| match app.systemd_filter {
            SystemdFilter::All => true,
            SystemdFilter::Active => u.active_state == "active",
            SystemdFilter::Failed => u.active_state == "failed",
            SystemdFilter::Inactive => u.active_state == "inactive",
        })
        .collect();

    let scope_btn = |scope: SystemdScope, label: &'static str| {
        let active = app.systemd_scope == scope;
        div()
            .id(SharedString::from(format!("sysd-scope-{label}")))
            .px(px(10.0))
            .py(px(4.0))
            .rounded(chip_r)
            .bg(if active {
                t.accent()
            } else {
                t.surface0_soft()
            })
            .text_size(px(11.5))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(if active { t.on_accent() } else { t.subtext() })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.systemd_scope = scope;
                this.selected_unit = None;
                this.unit_logs.clear();
                this.refresh_systemd(cx);
            }))
            .child(label)
    };

    let filter_pills = [
        (SystemdFilter::All, "All"),
        (SystemdFilter::Active, "Active"),
        (SystemdFilter::Failed, "Failed"),
        (SystemdFilter::Inactive, "Inactive"),
    ];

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
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(scope_btn(SystemdScope::System, "System"))
                .child(scope_btn(SystemdScope::User, "User (--user)"))
                .child(div().w(px(8.0)))
                .children(filter_pills.into_iter().map(|(f, label)| {
                    let active = app.systemd_filter == f;
                    div()
                        .id(SharedString::from(format!("sysd-f-{label}")))
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded(chip_r)
                        .bg(if active {
                            t.surface1_soft()
                        } else {
                            t.surface0_soft()
                        })
                        .text_size(px(11.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active { t.text() } else { t.muted() })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.systemd_filter = f;
                            cx.notify();
                        }))
                        .child(label)
                }))
                .child(
                    div()
                        .pl(px(4.0))
                        .text_size(px(11.0))
                        .text_color(t.muted())
                        .child(format!("{} units", filtered.len())),
                ),
        )
        .child(
            div()
                .id("sysd-refresh")
                .px(px(10.0))
                .py(px(4.0))
                .rounded(chip_r)
                .bg(t.surface0_soft())
                .hover(|s| s.bg(t.surface1_soft()))
                .text_size(px(11.5))
                .text_color(t.text())
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_systemd(cx);
                }))
                .child("Refresh"),
        );

    let unit_list = div()
        .id("sysd-units-scroll")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children(filtered.into_iter().map(|u| {
            let name = u.name.clone();
            let is_sel = app.selected_unit.as_deref() == Some(u.name.as_str());
            let state_col = match u.active_state.as_str() {
                "active" => t.accent(),
                "failed" => t.danger(),
                "activating" | "reloading" => t.warning(),
                _ => t.muted(),
            };
            div()
                .id(SharedString::from(format!("unit-{}", u.name)))
                .px(px(11.0))
                .py(px(7.0))
                .rounded(card_r)
                .bg(if is_sel {
                    t.surface0()
                } else {
                    t.bg_card()
                })
                .border_1()
                .border_color(if is_sel { t.accent() } else { t.hairline() })
                .hover(|s| s.bg(t.surface0_soft()))
                .active(|s| s.opacity(0.8))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_systemd_unit(name.clone(), cx);
                }))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text())
                                .child(u.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.muted())
                                .child(u.description.clone()),
                        ),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .bg(t.bg_well())
                        .text_size(px(10.5))
                        .text_color(state_col)
                        .child(format!("{} ({})", u.active_state, u.sub_state)),
                )
        }));

    let detail_pane = {
        let mut pane = div()
            .w(px(480.0))
            .h_full()
            .bg(t.bg_card())
            .border_l_1()
            .border_color(t.hairline())
            .flex()
            .flex_col();

        if let Some(unit_name) = app.selected_unit.clone() {
            let actions = [
                (SystemdAction::Start, "Start", false),
                (SystemdAction::Stop, "Stop", true),
                (SystemdAction::Restart, "Restart", false),
                (SystemdAction::Reload, "Reload", false),
                (SystemdAction::Enable, "Enable", false),
                (SystemdAction::Disable, "Disable", false),
            ];

            pane = pane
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
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text())
                                .child(unit_name.clone()),
                        )
                        .child(div().flex().flex_wrap().gap(px(5.0)).children(
                            actions.into_iter().map(|(act, label, is_danger)| {
                                let uname = unit_name.clone();
                                div()
                                    .id(SharedString::from(format!("sysd-act-{label}")))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(chip_r)
                                    .bg(if is_danger {
                                        t.ca(t.raw.red, 28)
                                    } else {
                                        t.surface0_soft()
                                    })
                                    .hover(|s| s.bg(t.surface1_soft()))
                                    .text_size(px(11.0))
                                    .text_color(if is_danger { t.danger() } else { t.text() })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.trigger_systemd_action(uname.clone(), act, cx);
                                    }))
                                    .child(label)
                            }),
                        )),
                )
                .child(
                    div()
                        .id("sysd-logs-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p(px(12.0))
                        .bg(t.bg_well())
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.muted())
                                .pb(px(4.0))
                                .child("JOURNALD LOGS (latest 80 lines)"),
                        )
                        .children(app.unit_logs.iter().map(|line| {
                            div()
                                .text_size(px(10.5))
                                .text_color(t.subtext())
                                .child(line.clone())
                        })),
                );
        } else {
            pane = pane.child(
                div()
                    .p(px(16.0))
                    .text_size(px(12.0))
                    .text_color(t.muted())
                    .child("Select a systemd unit to manage it and view journald logs."),
            );
        }
        pane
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
                .child(unit_list)
                .child(detail_pane),
        )
        .into_any_element()
}
