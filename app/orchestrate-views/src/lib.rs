//! GPUI views for `kitchen-orchestrate` on `kitchen-shell` (`Palette::AMBER`).
//!
//! Strict MVVM: views read `SharedVm` (`Entity<Workbench>`) and emit `WorkbenchEvent`s;
//! they never touch `orchestrate-runtime`, `orchestrate-executors`, or `orchestrate-scheduler`.

extern crate gpui_kit as gpui;

pub mod artifacts_view;
pub mod containers_view;
pub mod explorer_view;
pub mod projects_view;
pub mod settings_view;
pub mod workflow_view;

use std::path::PathBuf;

use gpui::assets::IconName;
use gpui::component::{Icon, Sizable as _, h_flex};
use gpui::{
    AnyWindowHandle, App, AppContext as _, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
    WindowOptions, div, px,
};
use kitchen_shell::{
    CommandSpec, FileKind, MenuItem, OpenSpec, Registry, Shell, ShellSpec, WorkspaceSpec,
};
use kitchen_ui::icons::standard;
use kitchen_ui::theme::{self, color};
use orchestrate_viewmodels::{OrchestrateViewModel, RunState};

pub struct Workbench {
    pub vm: OrchestrateViewModel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkbenchEvent {
    OpenProjectPicker,
    ShowProjects,
    ShowWorkflow,
    ShowDataExplorer,
    ShowArtifacts,
    ShowContainers,
}

impl gpui::EventEmitter<WorkbenchEvent> for Workbench {}

pub type SharedVm = Entity<Workbench>;

pub(crate) fn muted(text: impl Into<gpui::SharedString>) -> impl IntoElement {
    div().text_xs().text_color(color::text_muted()).child(text.into())
}

pub(crate) fn state_pill(state: RunState, label: impl Into<gpui::SharedString>) -> impl IntoElement {
    let (fg, bg) = match state {
        RunState::Succeeded => (color::success(), color::control()),
        RunState::Running => (color::accent_mark(), color::selection()),
        RunState::Reused => (color::accent_mark(), color::control()),
        RunState::Warning => (color::warning(), color::control()),
        RunState::Failed => (color::danger(), color::control()),
        RunState::Queued => (color::text_muted(), color::control()),
    };
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(99.0))
        .bg(bg)
        .border_1()
        .border_color(color::border())
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(label.into())
}

pub(crate) fn primary_btn_box(
    id: &'static str,
    icon: Option<IconName>,
    label: impl Into<gpui::SharedString>,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let mut d = div()
        .id(id)
        .px(px(11.0))
        .py(px(5.0))
        .rounded(px(theme::RADIUS_SM))
        .bg(color::accent())
        .text_color(color::on_accent())
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(5.0))
        .on_click(move |_, window, cx| on_click(window, cx));
    if let Some(ic) = icon {
        d = d.child(Icon::new(ic).xsmall());
    }
    d.child(label.into())
}

pub(crate) fn header_bar(title: impl Into<gpui::SharedString>, subtitle: impl Into<gpui::SharedString>) -> gpui::Div {
    h_flex()
        .flex_none()
        .h(px(42.0))
        .px(px(14.0))
        .gap(px(10.0))
        .items_center()
        .bg(color::panel())
        .border_b_1()
        .border_color(color::border())
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color::text())
                .child(title.into()),
        )
        .child(muted(subtitle))
}

fn cmd(id: &'static str, title: &'static str, action: impl Fn(&mut Window, &mut App) + 'static) -> CommandSpec {
    CommandSpec::new(id, title, IconName::Dash, action).group("orchestrate")
}

/// Opens the `kitchen-orchestrate` desktop shell with `Projects`, `Workflow`, `Data Explorer`,
/// `Artifacts`, and `Containers & Images`.
pub fn open_shell(vm: OrchestrateViewModel, options: WindowOptions, cx: &mut App) -> (AnyWindowHandle, Entity<Shell>) {
    let wb: SharedVm = cx.new(|_| Workbench { vm });

    let (window, shell) = gpui_kit::open_window(options, cx, |window, cx| {
        let projects_view = cx.new(|cx| projects_view::ProjectsScreen::new(wb.clone(), cx));
        let workflow_view = cx.new(|cx| workflow_view::WorkflowScreen::new(wb.clone(), cx));
        let explorer_view = cx.new(|cx| explorer_view::DataExplorerScreen::new(wb.clone(), cx));
        let artifacts_view = cx.new(|cx| artifacts_view::ArtifactsScreen::new(wb.clone(), cx));
        let containers_view = cx.new(|cx| containers_view::ContainersScreen::new(wb.clone(), cx));

        let wb_run = wb.clone();
        let wb_ref = wb.clone();
        let registry = Registry::new(vec![
            cmd("orch.run", "Run active chain", move |_, cx| {
                wb_run.update(cx, |w, cx| {
                    w.vm.run_active_chain(false);
                    cx.notify();
                });
            }),
            cmd("orch.refresh", "Refresh projects & containers", move |_, cx| {
                wb_ref.update(cx, |w, cx| {
                    w.vm.refresh_projects();
                    w.vm.refresh_engine();
                    w.vm.refresh_active_project();
                    cx.notify();
                });
            }),
        ]);

        let workspaces = vec![
            WorkspaceSpec::new("projects", "Projects", standard::HOME, projects_view)
                .hint("Projects, volumes, health & progressive disclosure"),
            WorkspaceSpec::new("workflow", "Workflow", standard::PIPELINE, workflow_view)
                .hint("Merged Review, Runs, Versioned Chain & rustic backup"),
            WorkspaceSpec::new("explorer", "Data Explorer", standard::FILE_TABLE, explorer_view)
                .hint("SQLite catalog over native files, Data Chores & Open with"),
            WorkspaceSpec::new("artifacts", "Artifacts", standard::ANALYSIS, artifacts_view)
                .hint("Versioned outputs, provenance & rustic snapshots"),
            WorkspaceSpec::new("containers", "Containers", IconName::Package, containers_view)
                .hint("Kiri / Docker container & kitchen app OCI image manager"),
        ];

        let mut spec = ShellSpec::new("kitchen-orchestrate", registry, workspaces);
        let wb_open = wb.clone();
        spec.open = Some(OpenSpec::new(
            vec![FileKind::new("Project folder", &["toml"])],
            move |path: PathBuf, _, cx| {
                let dir = if path.is_file() {
                    path.parent().map(PathBuf::from).unwrap_or(path)
                } else {
                    path
                };
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Project".into());
                wb_open.update(cx, |w, cx| {
                    w.vm.open_project(&dir, &name);
                    cx.emit(WorkbenchEvent::ShowWorkflow);
                    cx.notify();
                });
            },
        ));
        spec.file_menu = vec![
            MenuItem::command("orch.run"),
            MenuItem::command("orch.refresh"),
        ];
        spec.help_menu = vec![MenuItem::Label(format!("kitchen-orchestrate {}", env!("CARGO_PKG_VERSION")).into())];
        spec.settings.push(settings_view::orchestrate_settings_section(wb.clone()));
        spec.meters = true;

        let shell_entity = cx.new(|cx| Shell::new(spec, window, cx));
        let shell_w = shell_entity.downgrade();
        window
            .subscribe(&wb, cx, move |_, e: &WorkbenchEvent, window, cx| {
                let e = *e;
                let _ = shell_w.update(cx, |s, cx| match e {
                    WorkbenchEvent::OpenProjectPicker => s.open_picker(window, cx),
                    WorkbenchEvent::ShowProjects => { s.set_workspace("projects", cx); }
                    WorkbenchEvent::ShowWorkflow => { s.set_workspace("workflow", cx); }
                    WorkbenchEvent::ShowDataExplorer => { s.set_workspace("explorer", cx); }
                    WorkbenchEvent::ShowArtifacts => { s.set_workspace("artifacts", cx); }
                    WorkbenchEvent::ShowContainers => { s.set_workspace("containers", cx); }
                });
            })
            .detach();

        shell_entity
    })
    .expect("failed to open kitchen-orchestrate window");

    (window.into(), shell)
}
