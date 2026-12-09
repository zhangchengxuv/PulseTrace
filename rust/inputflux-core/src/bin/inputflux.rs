#![windows_subsystem = "windows"]

fn main() {
    #[cfg(all(windows, feature = "sqlite"))]
    std::process::exit(inputflux_core::desktop_app::run_desktop());
}
