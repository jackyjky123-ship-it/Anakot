#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = anakot_lib::maybe_run_cli(&args, anakot_lib::is_headless_cli_env()) {
        std::process::exit(code);
    }
    anakot_lib::run()
}
