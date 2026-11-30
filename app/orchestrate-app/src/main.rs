//! `orchestrate-app`: desktop GPUI binary for `kitchen-orchestrate` (`Palette::AMBER`).

extern crate gpui_kit as gpui;

use std::path::PathBuf;

use gpui::component::TitleBar;
use gpui::{
    Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};
use kitchen_ui::icons::AppAssets;
use kitchen_ui::theme::{self, Look, Palette};
use orchestrate_runtime::OrchestrateRuntime;
use orchestrate_viewmodels::OrchestrateViewModel;

fn main() -> anyhow::Result<()> {
    let arg_dir = std::env::args().nth(1).filter(|a| !a.starts_with('-')).map(PathBuf::from);
    let light = std::env::args().any(|a| a == "--light");

    let runtime = OrchestrateRuntime::open_default();
    let mut vm = OrchestrateViewModel::new(runtime);
    if let Some(dir) = arg_dir {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Project".into());
        vm.open_project(&dir, &name);
    }

    gpui_kit::application().with_assets(AppAssets::new().all_icons()).run(move |cx| {
        gpui_kit::init(cx);
        theme::fonts::load(cx);
        theme::use_look(Look::new(Palette::AMBER).with_dark(!light), cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("kitchen-orchestrate".into()),
                ..TitleBar::title_bar_options()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1280.0), px(820.0)),
                cx,
            ))),
            window_min_size: Some(size(px(540.0), px(400.0))),
            app_id: Some("org.neuro-kitchen.orchestrate".into()),
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            ..TitleBar::window_options()
        };
        let _ = orchestrate_views::open_shell(vm, options, cx);
        cx.activate(true);
    });
    Ok(())
}
