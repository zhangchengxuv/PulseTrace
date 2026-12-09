fn main() {
    #[cfg(all(windows, feature = "sqlite"))]
    std::process::exit(inputflux_core::desktop_app::run_maintenance_cli());
}
