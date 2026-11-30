//! Versioned Artifacts & Provenance view (plots, JSON results, merged Parquet, rustic snapshots).

use gpui::component::{h_flex, v_flex};
use gpui::{Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px};
use kitchen_ui::theme::{self, color};
use orchestrate_viewmodels::{RunState, VolumeStats};

use crate::{SharedVm, header_bar, muted, state_pill};

pub struct ArtifactsScreen {
    wb: SharedVm,
}

impl ArtifactsScreen {
    pub fn new(wb: SharedVm, cx: &mut Context<Self>) -> Self {
        cx.observe(&wb, |_, _, cx| cx.notify()).detach();
        Self { wb }
    }
}

impl Render for ArtifactsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.wb.read(cx).vm;
        let arts = vm.active_artifacts.clone();

        let mut list = v_flex().id("art-scroll").flex_1().min_h_0().overflow_y_scroll().p(px(16.0)).gap(px(8.0));
        if arts.is_empty() {
            list = list.child(
                v_flex()
                    .p(px(28.0))
                    .items_center()
                    .gap(px(6.0))
                    .bg(color::panel())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS))
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("No produced artifacts yet"))
                    .child(muted("Run the project chain in Workflow to generate versioned Parquet tables, plots, and JSON summaries.")),
            );
        } else {
            for a in &arts {
                list = list.child(
                    h_flex()
                        .px(px(12.0))
                        .py(px(10.0))
                        .gap(px(14.0))
                        .items_center()
                        .bg(color::panel())
                        .border_1()
                        .border_color(color::border())
                        .rounded(px(theme::RADIUS))
                        .child(div().flex_1().font_family(theme::fonts::MONO).text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(a.name.clone()))
                        .child(div().w(px(110.0)).text_xs().text_color(color::text_muted()).child(a.kind.clone()))
                        .child(state_pill(RunState::Running, a.chain_version.clone()))
                        .child(div().w(px(110.0)).font_family(theme::fonts::MONO).text_xs().text_color(color::text_muted()).child(a.sha256.clone()))
                        .child(div().w(px(75.0)).font_family(theme::fonts::MONO).text_xs().text_color(color::text_muted()).child(VolumeStats::human_bytes(a.size_bytes)))
                        .child(state_pill(
                            if a.rustic_snapshot.is_some() { RunState::Succeeded } else { RunState::Queued },
                            a.rustic_snapshot.clone().unwrap_or_else(|| "not backed up".into()),
                        )),
                );
            }
        }

        v_flex()
            .size_full()
            .min_h_0()
            .bg(color::chrome())
            .child(header_bar("Artifacts", format!("{} versioned outputs in catalog", arts.len())))
            .child(list)
            .into_any_element()
    }
}
