//! The orch app without a domain: the workbench (the window's content) over a session document,
//! and [`plugin::AppPlugin`], through which a domain adds itself. The app binary
//! (`orch-app`) and the web build (`orch-app-web`) register the plugins they are built with,
//! then open a [`workbench::Workbench`]; this crate never names a domain crate (ARCHITECTURE.md:
//! kitchen.toml puts it below the plugins).
//!
//! Every change the workbench makes to the document is a `orch_session::Command`: the same
//! changes, recorded and undoable, that the command line and an agent make.

pub mod plugin;
pub mod workbench;
