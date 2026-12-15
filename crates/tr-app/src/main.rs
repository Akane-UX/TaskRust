mod app;
mod charts;
mod theme;
mod views;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::app::TaskRustApp;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);

            let display_bounds = cx
                .primary_display()
                .map(|d| d.bounds())
                .unwrap_or_else(|| Bounds::new(point(px(0.0), px(0.0)), size(px(1440.0), px(900.0))));
            let win_size = size(px(1320.0), px(820.0));
            let origin = point(
                display_bounds.origin.x + (display_bounds.size.width - win_size.width) * 0.5,
                display_bounds.origin.y + (display_bounds.size.height - win_size.height) * 0.5,
            );

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, win_size))),
                window_min_size: Some(size(px(860.0), px(540.0))),
                app_id: Some("taskrust".to_string()),
                window_background: WindowBackgroundAppearance::Transparent,
                ..TitleBar::window_options()
            };

            if let Err(e) = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| TaskRustApp::new(window, cx))
            }) {
                log::error!("Failed to open TaskRust window: {e:#}");
                cx.quit();
            }
        });
}
