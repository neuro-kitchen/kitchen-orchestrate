//! Settings → Orchestrator section: default execution runtime (Kiri / Docker / Local / Slurm)
//! and detected locally installed neuro-kitchen desktop apps.

use gpui::assets::IconName;
use gpui::component::{h_flex, v_flex};
use gpui::{App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, px};
use kitchen_shell::SettingsSection;
use kitchen_ui::theme::{self, color};
use kitchen_ui::widgets::{MenuSelect, Section};
use orchestrate_viewmodels::{ExecutorKind, RunState};

use crate::{SharedVm, muted, state_pill};

pub fn orchestrate_settings_section(wb: SharedVm) -> SettingsSection {
    SettingsSection::new("Orchestrator", IconName::Package, move |_window: &mut Window, cx: &mut App| {
        let vm = &wb.read(cx).vm;
        let exec_idx = ExecutorKind::ALL.iter().position(|e| *e == vm.executor).unwrap_or(0);
        let exec_opts: Vec<SharedString> = ExecutorKind::ALL.iter().map(|e| SharedString::from(e.label())).collect();
        let apps = vm.runtime.config.apps.clone();
        let wb_e = wb.clone();

        let mut app_rows = v_flex().gap(px(6.0));
        for app in &apps {
            app_rows = app_rows.child(
                h_flex()
                    .justify_between()
                    .p(px(8.0))
                    .bg(color::raised())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS_SM))
                    .child(div().font_family(theme::fonts::MONO).text_xs().text_color(color::text()).child(app.label.clone()))
                    .child(state_pill(if app.installed { RunState::Succeeded } else { RunState::Queued }, if app.installed { "installed" } else { "not found" })),
            );
        }

        v_flex()
            .gap(px(theme::LG))
            .child(
                Section::new("Execution target")
                    .child(muted("Select where chains and neuro-kitchen containers run by default."))
                    .child(MenuSelect::new("set-exec-sel", exec_opts, Some(exec_idx), move |i, _, cx| {
                        if let Some(&k) = ExecutorKind::ALL.get(i) {
                            wb_e.update(cx, |w, cx| { w.vm.set_executor(k); cx.notify(); });
                        }
                    })),
            )
            .child(
                Section::new("Installed neuro-kitchen apps")
                    .child(muted("Detected from PATH and saved in orchestrate.toml for Data Explorer's Open with menu."))
                    .child(app_rows),
            )
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text_muted()).child(format!("Config: {}", vm.runtime.config_path.display())))
            .into_any_element()
    })
}
