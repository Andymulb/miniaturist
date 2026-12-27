//! Builds this crate again when the interface for the browser has changed.

const INTERFACE: &str = "../../web/dist";

fn main() -> std::io::Result<()> {
    // Without the folder, cargo would build this crate every time.
    std::fs::create_dir_all(INTERFACE)?;
    println!("cargo:rerun-if-changed={INTERFACE}");
    Ok(())
}
