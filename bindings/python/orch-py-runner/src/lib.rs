//! `orch.runner`: the domain from Python, a submodule of the one extension.

use pyo3::prelude::*;

/// Adds the `runner` submodule to the extension module `m`.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let sub = PyModule::new(m.py(), "runner")?;
    // sub.add_function(wrap_pyfunction!(my_function, &sub)?)?;
    m.add_submodule(&sub)?;
    Ok(())
}
