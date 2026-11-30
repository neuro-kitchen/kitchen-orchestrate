//! Kiri-inspired Container & Kitchen App OCI Image Manager view.

use gpui::assets::IconName;
use gpui::component::button::Button;
use gpui::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui::{Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px};
use kitchen_ui::theme::{self, color};
use orchestrate_viewmodels::{ContainerState, RunState};

use crate::{SharedVm, header_bar, muted, state_pill};

pub struct ContainersScreen {
    wb: SharedVm,
}

impl ContainersScreen {
    pub fn new(wb: SharedVm, cx: &mut Context<Self>) -> Self {
        cx.observe(&wb, |_, _, cx| cx.notify()).detach();
        Self { wb }
    }
}

impl Render for ContainersScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.wb.read(cx).vm;
        let containers = vm.containers.clone();
        let images = vm.images.clone();
        let engine = vm.engine.clone();
        let wb_ref = self.wb.clone();

        let mut cont_list = v_flex().gap(px(6.0));
        if containers.is_empty() {
            cont_list = cont_list.child(
                div()
                    .p(px(16.0))
                    .bg(color::panel())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS))
                    .child(muted("No active neuro-kitchen containers running right now. Launch a chain in Workflow to spin up warm containers.")),
            );
        } else {
            for c in &containers {
                let st = match c.state {
                    ContainerState::Running => RunState::Running,
                    ContainerState::Warm => RunState::Succeeded,
                    ContainerState::Stopped => RunState::Queued,
                    ContainerState::Failed => RunState::Failed,
                };
                cont_list = cont_list.child(
                    h_flex()
                        .px(px(12.0))
                        .py(px(9.0))
                        .gap(px(12.0))
                        .items_center()
                        .bg(color::panel())
                        .border_1()
                        .border_color(color::border())
                        .rounded(px(theme::RADIUS))
                        .child(div().flex_1().font_family(theme::fonts::MONO).text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(c.name.clone()))
                        .child(state_pill(st, c.state.label()))
                        .child(muted(c.project_name.clone()))
                        .child(muted(c.uptime.clone())),
                );
            }
        }

        let mut img_list = v_flex().gap(px(6.0));
        for img in &images {
            img_list = img_list.child(
                h_flex()
                    .px(px(12.0))
                    .py(px(9.0))
                    .gap(px(12.0))
                    .items_center()
                    .bg(color::panel())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS))
                    .child(div().w(px(120.0)).text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(img.app.clone()))
                    .child(div().flex_1().font_family(theme::fonts::MONO).text_xs().text_color(color::text_muted()).child(format!("{}:{}", img.repository, img.tag)))
                    .child(muted(format!("{} MB", img.size_mb)))
                    .child(state_pill(if img.pulled { RunState::Succeeded } else { RunState::Queued }, if img.pulled { "pulled" } else { "not pulled" })),
            );
        }

        v_flex()
            .size_full()
            .min_h_0()
            .bg(color::chrome())
            .child(
                header_bar("Containers & Images", engine.summary)
                    .child(div().flex_1())
                    .child(Button::new("cont-refresh").outline().xsmall().icon(Icon::new(IconName::RotateCcw).xsmall()).label("Refresh").on_click(move |_, _, cx| {
                        wb_ref.update(cx, |w, cx| { w.vm.refresh_engine(); cx.notify(); });
                    })),
            )
            .child(
                v_flex()
                    .id("cont-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(16.0))
                    .gap(px(16.0))
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Running & warm containers"))
                    .child(cont_list)
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Kitchen app OCI images"))
                    .child(img_list),
            )
            .into_any_element()
    }
}
