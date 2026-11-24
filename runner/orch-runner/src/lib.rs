//! orch runner: the worker that runs tools. It takes a queued run from the database, starts the
//! tool as a headless process (kitchen-tool), commits what it wrote to the store with its
//! provenance, and reports the run finished.
//!
//! The front ends reach it only through `orch worker` (the CLI) and the container image; the app
//! shows the runs it records, never its types.
