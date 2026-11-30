//! Merged Workflow workspace: collapsible Attention bar (Review), interactive versioned Chain
//! canvas (Data Folder + App Stages + Polars Data Ops + Rustic Backup), contextual right
//! inspector, and collapsible bottom Runs & Logs drawer.

use gpui::assets::IconName;
use gpui::component::button::{Button, ButtonVariants as _};
use gpui::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kitchen_ui::icons::standard;
use kitchen_ui::theme::{self, color};
use kitchen_ui::widgets::MenuSelect;
use orchestrate_viewmodels::{ChainNodeKind, ExecutorKind, RunState};

use crate::{SharedVm, WorkbenchEvent, muted, primary_btn_box, state_pill};

pub struct WorkflowScreen {
    wb: SharedVm,
    runs_open: bool,
}

impl WorkflowScreen {
    pub fn new(wb: SharedVm, cx: &mut Context<Self>) -> Self {
        cx.observe(&wb, |_, _, cx| cx.notify()).detach();
        Self { wb, runs_open: false }
    }
}

impl Render for WorkflowScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.wb.read(cx).vm;
        let Some(proj) = &vm.active_project else {
            let wb_p = self.wb.clone();
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .bg(color::chrome())
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("No project open"))
                .child(muted("Open or create a project from the Projects view first."))
                .child(primary_btn_box("wf-go-proj", None, "Go to Projects", move |_, cx| {
                    wb_p.update(cx, |_, cx| cx.emit(WorkbenchEvent::ShowProjects));
                }))
                .into_any_element();
        };

        let proj_name = proj.manifest.name.clone();
        let chain = proj.chain.clone();
        let triggers = proj.manifest.triggers.clone();
        let missing = vm.missing_metadata_count();
        let files = vm.active_files.clone();
        let runs = vm.active_runs.clone();
        let sel_node_id = vm.selected_node_id.clone();
        let dispatch_preview = vm.selected_node_dispatch_preview();
        let last_log = vm.last_log.clone();
        let exec_idx = ExecutorKind::ALL.iter().position(|e| *e == vm.executor).unwrap_or(0);

        let wb_exec = self.wb.clone();
        let wb_run = self.wb.clone();
        let wb_cache = self.wb.clone();
        let wb_ver = self.wb.clone();
        let wb_fix = self.wb.clone();

        let exec_opts: Vec<SharedString> = ExecutorKind::ALL.iter().map(|e| SharedString::from(e.label())).collect();

        // Top toolbar
        let toolbar = h_flex()
            .flex_none()
            .h(px(42.0))
            .px(px(14.0))
            .gap(px(10.0))
            .items_center()
            .bg(color::panel())
            .border_b_1()
            .border_color(color::border())
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(proj_name))
            .child(state_pill(RunState::Running, chain.version.clone()))
            .child(MenuSelect::new("wf-exec-sel", exec_opts, Some(exec_idx), move |i, _, cx| {
                if let Some(&k) = ExecutorKind::ALL.get(i) {
                    wb_exec.update(cx, |w, cx| { w.vm.set_executor(k); cx.notify(); });
                }
            }))
            .child(div().flex_1())
            .child(Button::new("wf-bump-ver").outline().xsmall().label("Save new version").on_click(move |_, _, cx| {
                wb_ver.update(cx, |w, cx| {
                    w.vm.bump_chain_version("Updated workflow parameters");
                    cx.notify();
                });
            }))
            .child(Button::new("wf-rerun-cache").outline().xsmall().label("Re-run (cache)").on_click(move |_, _, cx| {
                wb_cache.update(cx, |w, cx| { w.vm.run_active_chain(true); cx.notify(); });
            }))
            .child(primary_btn_box("wf-run-btn", Some(IconName::Play), "Run chain", move |_, cx| {
                wb_run.update(cx, |w, cx| { w.vm.run_active_chain(false); cx.notify(); });
            }));

        // Progressive disclosure attention bar
        let attention = if missing > 0 {
            Some(
                h_flex()
                    .flex_none()
                    .px(px(14.0))
                    .py(px(7.0))
                    .gap(px(10.0))
                    .items_center()
                    .bg(color::selection())
                    .border_b_1()
                    .border_color(color::accent())
                    .child(state_pill(RunState::Warning, format!("{missing} file(s) need metadata")))
                    .child(muted("Open Data Explorer to inspect or auto-fill missing metadata before running."))
                    .child(div().flex_1())
                    .child(Button::new("wf-open-exp").outline().xsmall().label("Open Data Explorer").on_click(move |_, _, cx| {
                        wb_fix.update(cx, |_, cx| cx.emit(WorkbenchEvent::ShowDataExplorer));
                    })),
            )
        } else {
            None
        };

        // Center Chain Stage (horizontal node cards wired in order)
        let mut flow = h_flex().gap(px(14.0)).items_center().p(px(24.0));
        for (i, node) in chain.nodes.iter().enumerate() {
            let nid = node.id.clone();
            let is_sel = nid == sel_node_id;
            let is_data = matches!(node.kind, ChainNodeKind::DataFolder { .. });
            let wb_sel = self.wb.clone();
            let wb_dbl = self.wb.clone();

            let card = v_flex()
                .id(SharedString::from(format!("wf-node-{i}")))
                .w(px(195.0))
                .p(px(12.0))
                .gap(px(6.0))
                .bg(color::panel())
                .border_1()
                .border_color(if is_sel { color::accent() } else { color::border() })
                .rounded(px(theme::RADIUS_LG))
                .cursor_pointer()
                .on_click(move |ev, _, cx| {
                    if ev.click_count() >= 2 && is_data {
                        wb_dbl.update(cx, |_, cx| cx.emit(WorkbenchEvent::ShowDataExplorer));
                    } else {
                        wb_sel.update(cx, |w, cx| {
                            w.vm.selected_node_id = nid.clone();
                            cx.notify();
                        });
                    }
                })
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(node.title.clone()))
                        .child(state_pill(node.state, node.state.label())),
                )
                .child(muted(node.subtitle.clone()))
                .child(
                    div()
                        .mt(px(4.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(color::canvas())
                        .font_family(theme::fonts::MONO)
                        .text_xs()
                        .text_color(color::text_muted())
                        .child(format!("out: {}", node.output_port)),
                );

            flow = flow.child(card);
            if i + 1 < chain.nodes.len() {
                flow = flow.child(Icon::new(IconName::ArrowRight).small().text_color(color::accent_mark()));
            }
        }

        // Bottom collapsible Runs & Logs drawer
        let me_dr = cx.entity().clone();
        let mut runs_drawer = v_flex()
            .flex_none()
            .bg(color::panel())
            .border_t_1()
            .border_color(color::border())
            .child(
                h_flex()
                    .id("wf-runs-toggle")
                    .h(px(34.0))
                    .px(px(14.0))
                    .gap(px(10.0))
                    .items_center()
                    .cursor_pointer()
                    .on_click(move |_, _, cx| me_dr.update(cx, |s, cx| { s.runs_open = !s.runs_open; cx.notify(); }))
                    .child(Icon::new(if self.runs_open { IconName::ChevronDown } else { IconName::ChevronRight }).xsmall())
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Runs & worker logs"))
                    .child(muted(format!("{} recorded run(s)", runs.len()))),
            );

        if self.runs_open {
            let mut run_list = v_flex().flex_1().p(px(10.0)).gap(px(6.0)).border_r_1().border_color(color::border());
            for r in runs.iter().take(6) {
                run_list = run_list.child(
                    h_flex()
                        .justify_between()
                        .p(px(6.0))
                        .rounded(px(theme::RADIUS_SM))
                        .bg(color::raised())
                        .child(h_flex().gap(px(8.0)).child(state_pill(r.state, r.state.label())).child(div().text_xs().text_color(color::text()).child(r.name.clone())))
                        .child(muted(format!("{} · {} ms", r.chain_version, r.duration_ms))),
                );
            }
            let log_box = div()
                .flex_1()
                .p(px(10.0))
                .bg(color::canvas())
                .font_family(theme::fonts::MONO)
                .text_xs()
                .text_color(color::text_muted())
                .child(if last_log.is_empty() { "Run the chain to inspect worker output.".into() } else { last_log });

            runs_drawer = runs_drawer.child(
                div()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .h(px(170.0))
                    .border_t_1()
                    .border_color(color::border())
                    .child(run_list)
                    .child(log_box),
            );
        }

        // Right contextual inspector
        let sel_node = chain.nodes.iter().find(|n| n.id == sel_node_id);
        let mut insp = v_flex().gap(px(12.0));
        if let Some(node) = sel_node {
            insp = insp
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(node.title.clone()))
                .child(muted(node.subtitle.clone()));

            if matches!(node.kind, ChainNodeKind::DataFolder { .. }) {
                let wb_de = self.wb.clone();
                insp = insp.child(primary_btn_box("wf-insp-exp", Some(standard::FILE_TABLE), "Open Data Explorer", move |_, cx| {
                    wb_de.update(cx, |_, cx| cx.emit(WorkbenchEvent::ShowDataExplorer));
                }));
                for f in files.iter().take(12) {
                    insp = insp.child(
                        h_flex()
                            .justify_between()
                            .p(px(6.0))
                            .bg(color::raised())
                            .border_1()
                            .border_color(if f.valid_for_next { color::border() } else { color::warning() })
                            .rounded(px(theme::RADIUS_SM))
                            .child(div().font_family(theme::fonts::MONO).text_xs().text_color(color::text()).child(f.file_name.clone()))
                            .child(state_pill(if f.valid_for_next { RunState::Succeeded } else { RunState::Warning }, if f.valid_for_next { f.dtype.label() } else { "missing meta" })),
                    );
                }
            } else {
                insp = insp.child(
                    div()
                        .p(px(10.0))
                        .bg(color::canvas())
                        .border_1()
                        .border_color(color::border())
                        .rounded(px(theme::RADIUS))
                        .font_family(theme::fonts::MONO)
                        .text_xs()
                        .text_color(color::text())
                        .child(dispatch_preview),
                );
            }
        }

        // Triggers section in inspector
        let mut trig_box = v_flex().gap(px(6.0)).child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Triggers & schedules"));
        for (ti, t) in triggers.iter().enumerate() {
            let tid = t.id.clone();
            let wb_t = self.wb.clone();
            trig_box = trig_box.child(
                h_flex()
                    .justify_between()
                    .p(px(7.0))
                    .bg(color::raised())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS_SM))
                    .child(muted(t.label.clone()))
                    .child(Button::new(SharedString::from(format!("wf-trig-{ti}"))).outline().xsmall().label(if t.enabled { "On" } else { "Off" }).on_click(move |_, _, cx| {
                        wb_t.update(cx, |w, cx| { w.vm.toggle_trigger(&tid); cx.notify(); });
                    })),
            );
        }
        insp = insp.child(trig_box);

        let right_panel = v_flex()
            .flex_none()
            .w(px(330.0))
            .h_full()
            .bg(color::panel())
            .border_l_1()
            .border_color(color::border())
            .child(
                h_flex()
                    .h(px(38.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(color::border())
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Node inspector")),
            )
            .child(v_flex().id("wf-insp-scroll").flex_1().min_h_0().overflow_y_scroll().p(px(12.0)).child(insp));

        v_flex()
            .size_full()
            .min_h_0()
            .bg(color::chrome())
            .child(toolbar)
            .children(attention)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(div().id("wf-canvas").flex_1().min_h_0().overflow_scroll().bg(color::canvas()).child(flow))
                            .child(runs_drawer),
                    )
                    .child(right_panel),
            )
            .into_any_element()
    }
}
