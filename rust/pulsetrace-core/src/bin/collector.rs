#![cfg_attr(windows, windows_subsystem = "windows")]
fn main() {
    #[cfg(windows)]
    {
        let args: Vec<_> = std::env::args().skip(1).collect();
        let result = match args.as_slice() {
            [command, id, owner] if command == "--service" => {
                pulsetrace_core::collector::run_service(id, owner)
            }
            [command, id, owner]
                if matches!(command.as_str(), "--install" | "--stop" | "--remove") =>
            {
                pulsetrace_core::collector::manage(command, id, owner)
            }
            _ => Err("COLLECTOR_INVALID_ARGUMENTS".into()),
        };
        if result.is_err() {
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    std::process::exit(1);
}
