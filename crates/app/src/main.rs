//! Desktop entry point. The Android activity loads the same crate as
//! `librugen.so` (`android_main` in `lib.rs`).

fn main() -> anyhow::Result<()> {
    rugen::run_cli()
}
