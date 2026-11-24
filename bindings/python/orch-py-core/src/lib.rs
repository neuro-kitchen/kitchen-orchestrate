//! Python bindings of the orch library crates. Each module adds its functions to a submodule of
//! the `orch._native` extension through [`register`]; the pure-Python package `orch` arranges
//! them.

pub mod pipeline;

use pyo3::prelude::*;

/// Adds the `pipeline` submodule to the extension module `m`.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    orch::init();
    let sub = PyModule::new(m.py(), "pipeline")?;
    pipeline::register(&sub)?;
    m.add_submodule(&sub)?;
    Ok(())
}
