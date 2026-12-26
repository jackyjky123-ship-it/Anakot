#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--tts-cli") {
        let cli_args = args.get(2..).unwrap_or(&[]);
        std::process::exit(anakot_lib::tts::cli::run_from_args(cli_args));
    }
    anakot_lib::run()
}
