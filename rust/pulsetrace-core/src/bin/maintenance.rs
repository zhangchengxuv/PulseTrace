fn main() {
    #[cfg(all(windows, feature = "sqlite"))]
    std::process::exit(pulsetrace_core::desktop_app::run_maintenance_cli());
}
