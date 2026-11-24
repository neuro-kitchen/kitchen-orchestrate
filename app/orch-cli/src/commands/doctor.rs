/// Version, and the versions of the documents it reads and writes.
pub fn run() -> anyhow::Result<()> {
    println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
    println!("pipeline spec: version {}", orch::pipeline::SCHEMA_VERSION);
    println!("session document: version {}", orch::session::SCHEMA_VERSION);
    Ok(())
}
