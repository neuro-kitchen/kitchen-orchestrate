//! Projects (Volumes) landing workspace with progressive disclosure and Kiri-style Engine card.

use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::assets::IconName;
use gpui::component::button::{Button, ButtonVariants as _};
use gpui::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kitchen_ui::icons::standard;
use kitchen_ui::theme::{self, color};
use orchestrate_viewmodels::{RunState, VolumeStats};

use crate::{SharedVm, WorkbenchEvent, muted, primary_btn_box, state_pill};

pub struct ProjectsScreen {
    wb: SharedVm,
    expanded: BTreeSet<PathBuf>,
}

impl ProjectsScreen {
    pub fn new(wb: SharedVm, cx: &mut Context<Self>) -> Self {
        cx.observe(&wb, |_, _, cx| cx.notify()).detach();
        Self { wb, expanded: BTreeSet::new() }
    }
}

impl Render for ProjectsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.wb.read(cx).vm;
        let projects = vm.projects.clone();
        let engine = vm.engine.clone();
        let healthy = projects.iter().filter(|p| p.state == RunState::Succeeded).count();
        let warnings = projects.iter().filter(|p| p.state != RunState::Succeeded).count();

        let wb_new = self.wb.clone();
        let wb_pick = self.wb.clone();
        let wb_cont = self.wb.clone();

        // Left Engine Card & quick nav (Kiri-inspired)
        let left_rail = v_flex()
            .flex_none()
            .w(px(230.0))
            .h_full()
            .p(px(12.0))
            .gap(px(10.0))
            .bg(color::panel())
            .border_r_1()
            .border_color(color::border())
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color::text())
                    .child("Lab workspace"),
            )
            .child(
                v_flex()
                    .gap(px(4.0))
                    .child(
                        h_flex()
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(theme::RADIUS_SM))
                            .bg(color::selection())
                            .border_1()
                            .border_color(color::accent())
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(Icon::new(standard::HOME).xsmall().text_color(color::accent_mark()))
                                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Projects (Volumes)")),
                            )
                            .child(muted(format!("{}", projects.len()))),
                    )
                    .child(
                        h_flex()
                            .id("proj-nav-containers")
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(theme::RADIUS_SM))
                            .cursor_pointer()
                            .justify_between()
                            .on_click(move |_, _, cx| wb_cont.update(cx, |_, cx| cx.emit(WorkbenchEvent::ShowContainers)))
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(Icon::new(IconName::Package).xsmall().text_color(color::text_muted()))
                                    .child(div().text_xs().text_color(color::text_muted()).child("Containers & Images")),
                            )
                            .child(muted(format!("{}", engine.total_containers))),
                    ),
            )
            .child(div().flex_1())
            .child(
                v_flex()
                    .p(px(10.0))
                    .gap(px(6.0))
                    .bg(color::raised())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(engine.kind.label()))
                            .child(state_pill(
                                if engine.available { RunState::Succeeded } else { RunState::Warning },
                                if engine.available { "ready" } else { "fallback" },
                            )),
                    )
                    .child(muted(engine.summary)),
            );

        // Center Projects list with progressive disclosure
        let mut rows = v_flex().gap(px(8.0));
        if projects.is_empty() {
            rows = rows.child(
                v_flex()
                    .p(px(28.0))
                    .gap(px(10.0))
                    .items_center()
                    .bg(color::panel())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS_LG))
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("No projects yet"))
                    .child(muted("Create a starter project folder or open an existing project directory."))
                    .child(primary_btn_box("proj-empty-new", Some(IconName::Plus), "Create sample project", move |_, cx| {
                        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("sample-cohort-2026");
                        wb_new.update(cx, |w, cx| {
                            w.vm.open_project(&base, "Sample Cohort 2026");
                            cx.emit(WorkbenchEvent::ShowWorkflow);
                            cx.notify();
                        });
                    })),
            );
        } else {
            for (idx, p) in projects.iter().enumerate() {
                let is_exp = self.expanded.contains(&p.path);
                let path_exp = p.path.clone();
                let path_open = p.path.clone();
                let name_open = p.name.clone();
                let me = cx.entity().clone();
                let wb_o = self.wb.clone();

                let mut card = v_flex()
                    .bg(color::panel())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS))
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .id(SharedString::from(format!("proj-row-{idx}")))
                            .px(px(12.0))
                            .py(px(11.0))
                            .gap(px(12.0))
                            .items_center()
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                wb_o.update(cx, |w, cx| {
                                    w.vm.open_project(&path_open, &name_open);
                                    cx.emit(WorkbenchEvent::ShowWorkflow);
                                    cx.notify();
                                });
                            })
                            .child(
                                Button::new(SharedString::from(format!("proj-exp-{idx}")))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(if is_exp { IconName::ChevronDown } else { IconName::ChevronRight }).xsmall())
                                    .on_click(move |_, _, cx| {
                                        me.update(cx, |s, cx| {
                                            if !s.expanded.remove(&path_exp) {
                                                s.expanded.insert(path_exp.clone());
                                            }
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.0))
                                    .child(
                                        h_flex()
                                            .gap(px(8.0))
                                            .items_baseline()
                                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(p.name.clone()))
                                            .child(div().font_family(theme::fonts::MONO).text_xs().text_color(color::text_muted()).child(p.active_version.clone())),
                                    )
                                    .child(muted(p.description.clone())),
                            )
                            .child(state_pill(p.state, p.state_label.clone()))
                            .child(muted(format!(
                                "{} raw · {} derived ({})",
                                p.volume.raw_files,
                                p.volume.derived_files + p.volume.outputs_files,
                                VolumeStats::human_bytes(p.volume.raw_bytes + p.volume.derived_bytes)
                            )))
                            .child(muted(p.schedule_summary.clone())),
                    );

                if is_exp {
                    let mut notes = v_flex().gap(px(4.0));
                    if p.warnings.is_empty() {
                        notes = notes.child(muted("All files validated and ready for the next chain stage."));
                    } else {
                        for w in &p.warnings {
                            notes = notes.child(div().text_xs().text_color(color::warning()).child(format!("• {w}")));
                        }
                    }
                    card = card.child(
                        div()
                            .px(px(42.0))
                            .py(px(10.0))
                            .bg(color::canvas())
                            .border_t_1()
                            .border_color(color::border())
                            .child(notes),
                    );
                }
                rows = rows.child(card);
            }
        }

        let wb_new2 = self.wb.clone();
        let center = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(20.0))
            .gap(px(14.0))
            .bg(color::chrome())
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        v_flex()
                            .gap(px(2.0))
                            .child(div().text_lg().font_weight(FontWeight::BOLD).text_color(color::text()).child("Projects"))
                            .child(muted(format!("{} projects · {} healthy · {} with warnings", projects.len(), healthy, warnings))),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(Button::new("proj-open-folder").outline().small().icon(Icon::new(standard::OPEN).xsmall()).label("Open folder…").on_click(move |_, _, cx| {
                                wb_pick.update(cx, |_, cx| cx.emit(WorkbenchEvent::OpenProjectPicker));
                            }))
                            .child(primary_btn_box("proj-new-btn", Some(IconName::Plus), "New project", move |_, cx| {
                                let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("cohort-project");
                                wb_new2.update(cx, |w, cx| {
                                    w.vm.open_project(&base, "Cohort Project");
                                    cx.emit(WorkbenchEvent::ShowWorkflow);
                                    cx.notify();
                                });
                            })),
                    ),
            )
            .child(v_flex().id("proj-scroll").flex_1().min_h_0().overflow_y_scroll().child(rows));

        div()
            .flex()
            .flex_row()
            .items_stretch()
            .size_full()
            .child(left_rail)
            .child(center)
            .into_any_element()
    }
}
