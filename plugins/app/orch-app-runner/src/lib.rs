//! runner in the orch app: the domain crate's formats and operations, and its panel. The
//! app core never names this crate; the app binary registers it ([`Plugin`]).

use gpui_kit::{AnyElement, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
use orch_app_core::plugin::AppPlugin;
use orch_io::Formats;
use orch_pipeline::run::Registry;
use orch_session::Document;

pub struct Plugin;

impl AppPlugin for Plugin {
    fn id(&self) -> &'static str {
        "runner"
    }

    fn name(&self) -> &'static str {
        "runner"
    }

    fn register_formats(&self, formats: &mut Formats) {
        orch_runner::register_formats(formats);
    }

    fn register_ops(&self, registry: &mut Registry) {
        orch_runner::register_ops(registry);
    }

    fn panel(&self, document: &Document, _window: &mut Window, _cx: &mut App) -> Option<(&'static str, AnyElement)> {
        // What this plugin keeps in the session: `views[i].plugins.runner`
        let views = document.views.iter().filter(|v| v.plugins.contains_key(self.id())).count();
        let text = SharedString::from(format!("{views} of {} views carry runner data", document.views.len()));
        Some(("runner", div().text_xs().child(text).into_any_element()))
    }
}
