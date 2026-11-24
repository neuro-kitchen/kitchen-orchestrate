//! The orch desktop app: the workbench (orch-app-core) with the plugins it is built with.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use gpui_kit::component::TitleBar;
use gpui_kit::{App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use orch_app_core::plugin::{self, AppPlugin};
use orch_app_core::workbench::Workbench;
use orch_session::Document;

#[derive(Parser, Debug)]
#[command(
    name = "orch-app",
    version,
    about = "The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance"
)]
struct Args {
    /// A session to open (.json); without it, a new one
    session: Option<PathBuf>,
}

/// The plugins this build has (features).
fn register_plugins() {
    #[allow(unused_mut)]
    let mut plugins: Vec<Arc<dyn AppPlugin>> = Vec::new();
    #[cfg(feature = "runner")]
    plugins.push(Arc::new(orch_app_runner::Plugin));
    plugin::register(plugins);
}

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    orch_core::init();
    register_plugins();
    let args = Args::parse();
    let document = match &args.session {
        Some(path) => orch_session::open(path)?,
        None => Document::new("untitled"),
    };

    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        // One main window: closing it ends the app (Linux / Windows convention)
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("kitchen-orchestrate".into()),
                ..TitleBar::title_bar_options()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1200.), px(800.)), cx))),
            window_min_size: Some(size(px(640.), px(480.))),
            app_id: Some("org.neuro-kitchen.orch-app".into()),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Workbench::new(document, window, cx)))
            .expect("failed to open the main window");
        cx.activate(true);
    });
    Ok(())
}
