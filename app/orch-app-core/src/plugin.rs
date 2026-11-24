//! What a domain plugin adds to the core app: a panel of the workbench for the open session, and
//! its own data in the session document.
//!
//! | Extension | The core asks | e.g. |
//! |---|---|---|
//! | [`AppPlugin::panel`] | a panel of the workbench, for the open session | the runs of a pipeline |
//! | the session document | `views[i].plugins.<id>` (any JSON, the plugin's own) | a linked result file |
//!
//! Plugins are compiled in (Rust has no stable plugin ABI): the binary registers the ones it is
//! built with ([`register`]) before the app starts. Programs under another licence stay separate
//! processes a plugin runs (plugins/cli/); they are never linked.

use std::sync::{Arc, OnceLock};

use gpui_kit::{AnyElement, App, Window};
use orch_session::Document;

pub trait AppPlugin: Send + Sync + 'static {
    /// Its key in the session document (`views[i].plugins.<id>`) and in logs.
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;

    /// A panel of the workbench for `document`: its title and body.
    fn panel(&self, _document: &Document, _window: &mut Window, _cx: &mut App) -> Option<(&'static str, AnyElement)> {
        None
    }
}

static PLUGINS: OnceLock<Vec<Arc<dyn AppPlugin>>> = OnceLock::new();

/// Registers the plugins the app is built with (once, before it starts).
pub fn register(plugins: Vec<Arc<dyn AppPlugin>>) {
    if PLUGINS.set(plugins).is_err() {
        tracing::warn!("plugins are registered once");
    }
}

/// The registered plugins (none when [`register`] was not called: tests, a core-only build).
pub fn plugins() -> &'static [Arc<dyn AppPlugin>] {
    PLUGINS.get().map_or(&[], Vec::as_slice)
}
