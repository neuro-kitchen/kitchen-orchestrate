//! Data Explorer workspace: SQLite catalog database view over native files in `data/`,
//! Data Chores (`Batch rename`, `Fill missing metadata`), and dynamic `Open with` installed apps.

use gpui::assets::IconName;
use gpui::component::button::{Button, ButtonVariants as _};
use gpui::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kitchen_ui::theme::{self, color};
use orchestrate_viewmodels::{RunState, VolumeStats};

use crate::{SharedVm, WorkbenchEvent, muted, primary_btn_box, state_pill};

pub struct DataExplorerScreen {
    wb: SharedVm,
}

impl DataExplorerScreen {
    pub fn new(wb: SharedVm, cx: &mut Context<Self>) -> Self {
        cx.observe(&wb, |_, _, cx| cx.notify()).detach();
        Self { wb }
    }
}

impl Render for DataExplorerScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vm = &self.wb.read(cx).vm;
        let files = vm.active_files.clone();
        let apps = vm.runtime.config.apps.clone();
        let sel_id = vm.selected_file_id;
        let sel_file = sel_id.and_then(|id| files.iter().find(|f| f.id == id)).or_else(|| files.first()).cloned();

        let wb_ren = self.wb.clone();
        let wb_fill = self.wb.clone();
        let wb_sync = self.wb.clone();
        let wb_back = self.wb.clone();

        let chore_bar = h_flex()
            .flex_none()
            .h(px(42.0))
            .px(px(14.0))
            .gap(px(8.0))
            .items_center()
            .bg(color::panel())
            .border_b_1()
            .border_color(color::border())
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Data Explorer"))
            .child(muted(format!("{} files indexed in SQLite catalog", files.len())))
            .child(div().flex_1())
            .child(Button::new("de-sync").outline().xsmall().icon(Icon::new(IconName::RotateCcw).xsmall()).label("Rescan folder").on_click(move |_, _, cx| {
                wb_sync.update(cx, |w, cx| { w.vm.refresh_active_project(); cx.notify(); });
            }))
            .child(Button::new("de-rename").outline().xsmall().label("Batch rename").on_click(move |_, _, cx| {
                wb_ren.update(cx, |w, cx| { w.vm.batch_rename_files("cohort"); cx.notify(); });
            }))
            .child(primary_btn_box("de-fill-meta", None, "Fill missing genotype", move |_, cx| {
                wb_fill.update(cx, |w, cx| { w.vm.fill_missing_metadata("genotype", "WT"); cx.notify(); });
            }));

        let mut table = v_flex().flex_1().min_w_0().id("de-table-scroll").overflow_y_scroll().p(px(12.0)).gap(px(5.0));
        if files.is_empty() {
            table = table.child(
                v_flex()
                    .p(px(28.0))
                    .items_center()
                    .gap(px(6.0))
                    .bg(color::panel())
                    .border_1()
                    .border_color(color::border())
                    .rounded(px(theme::RADIUS))
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("No files in data/ yet"))
                    .child(muted("Copy recordings, OME-TIFF slides, or Parquet tables into the project's data/ folder and click Rescan folder.")),
            );
        } else {
            for (idx, f) in files.iter().enumerate() {
                let fid = f.id;
                let is_sel = sel_file.as_ref().is_some_and(|s| s.id == fid);
                let wb_s = self.wb.clone();
                table = table.child(
                    h_flex()
                        .id(SharedString::from(format!("de-row-{idx}")))
                        .px(px(10.0))
                        .py(px(8.0))
                        .gap(px(12.0))
                        .items_center()
                        .bg(if is_sel { color::selection() } else { color::panel() })
                        .border_1()
                        .border_color(if is_sel { color::accent() } else { color::border() })
                        .rounded(px(theme::RADIUS_SM))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            wb_s.update(cx, |w, cx| { w.vm.selected_file_id = Some(fid); cx.notify(); });
                        })
                        .child(div().flex_1().font_family(theme::fonts::MONO).text_xs().text_color(color::text()).child(f.file_name.clone()))
                        .child(div().w(px(80.0)).text_xs().text_color(color::text_muted()).child(f.dtype.label()))
                        .child(div().w(px(90.0)).font_family(theme::fonts::MONO).text_xs().text_color(color::text()).child(if f.subject.is_empty() { "—".into() } else { f.subject.clone() }))
                        .child(div().w(px(75.0)).text_xs().text_color(if f.genotype.is_empty() { color::warning() } else { color::text() }).child(if f.genotype.is_empty() { "missing".into() } else { f.genotype.clone() }))
                        .child(div().w(px(70.0)).font_family(theme::fonts::MONO).text_xs().text_color(color::text_muted()).child(VolumeStats::human_bytes(f.size_bytes)))
                        .child(state_pill(if f.valid_for_next { RunState::Succeeded } else { RunState::Warning }, f.validation_note.clone())),
                );
            }
        }

        // Right File Metadata & Open With Inspector
        let mut insp = v_flex().gap(px(12.0));
        if let Some(f) = sel_file {
            insp = insp
                .child(div().font_family(theme::fonts::MONO).text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child(f.file_name.clone()))
                .child(muted(format!("Datatype: {} · Hash: {}", f.dtype.label(), f.sha256)))
                .child(
                    v_flex()
                        .p(px(10.0))
                        .gap(px(6.0))
                        .bg(color::raised())
                        .border_1()
                        .border_color(color::border())
                        .rounded(px(theme::RADIUS))
                        .child(muted(format!("Subject: {}", f.subject)))
                        .child(muted(format!("Genotype: {}", if f.genotype.is_empty() { "(missing)" } else { &f.genotype })))
                        .child(muted(format!("Size: {}", VolumeStats::human_bytes(f.size_bytes)))),
                )
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("Open with installed app"));

            for (ai, app) in apps.iter().enumerate() {
                let app_id = app.id.clone();
                let rel = f.rel_path.clone();
                let installed = app.installed;
                let wb_open = self.wb.clone();
                insp = insp.child(
                    h_flex()
                        .id(SharedString::from(format!("de-open-app-{ai}")))
                        .px(px(10.0))
                        .py(px(8.0))
                        .justify_between()
                        .bg(color::raised())
                        .border_1()
                        .border_color(if installed { color::border() } else { color::chrome() })
                        .rounded(px(theme::RADIUS_SM))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            if installed {
                                wb_open.update(cx, |w, cx| { w.vm.open_file_with(&app_id, &rel); cx.notify(); });
                            }
                        })
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(if installed { color::text() } else { color::text_muted() }).child(format!("Open in {}", app.label)))
                        .child(muted(if installed { "installed" } else { "not installed" })),
                );
            }
        } else {
            insp = insp.child(muted("Select a file to inspect metadata and available apps."));
        }

        let right_panel = v_flex()
            .flex_none()
            .w(px(320.0))
            .h_full()
            .bg(color::panel())
            .border_l_1()
            .border_color(color::border())
            .child(
                h_flex()
                    .h(px(38.0))
                    .px(px(12.0))
                    .justify_between()
                    .border_b_1()
                    .border_color(color::border())
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color::text()).child("File metadata"))
                    .child(Button::new("de-back-wf").ghost().xsmall().label("Workflow").on_click(move |_, _, cx| {
                        wb_back.update(cx, |_, cx| cx.emit(WorkbenchEvent::ShowWorkflow));
                    })),
            )
            .child(v_flex().flex_1().p(px(12.0)).child(insp));

        v_flex()
            .size_full()
            .min_h_0()
            .bg(color::chrome())
            .child(chore_bar)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(table)
                    .child(right_panel),
            )
            .into_any_element()
    }
}
