//! `KeySwitch` for Linux.

#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
#[cfg_attr(coverage_nightly, coverage(off))] // The whole program: the live tests start it.
fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let status = ks_linux::linux_app::main(&arguments);
    // The last lines of the log are in the file before the program ends.
    ks_config::logsetup::uninstall_handler();
    std::process::exit(status);
}
