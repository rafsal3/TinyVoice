#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--tinyvoice-worker") {
        let catalog = match tinyvoice_core::catalog::Catalog::official() {
            Ok(catalog) => catalog,
            Err(err) => {
                eprintln!("TinyVoice worker catalog error: {err}");
                std::process::exit(1);
            }
        };
        if let Err(err) = tinyvoice_core::process_worker::run_stdio_worker(&catalog) {
            eprintln!("TinyVoice worker error: {err}");
            std::process::exit(1);
        }
        return;
    }

    tinyvoice_lib::run();
}
