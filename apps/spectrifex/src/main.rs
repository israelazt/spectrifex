//! Spectrifex: the program. It creates the real adapters, hands them to the
//! application and prints what it returns. The decisions are not here.
//! See `ARCHITECTURE.md`.

mod os;

#[cfg(windows)]
fn main() {
    use spectrifex_app::Command;
    use spectrifex_platform::{install_stderr_log, FfmpegOpener};

    install_stderr_log();
    // Before anything that could load a DLL.
    if let Err(error) = os::search_dlls_safely() {
        spectrifex_domain::log_warn!("{error}");
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match Command::parse(&args) {
        Ok(command) => command,
        Err(error) => {
            spectrifex_domain::log_error!("{error}");
            std::process::exit(2);
        }
    };
    let output = command.run(&FfmpegOpener::new());
    println!("{}", output.text);
    std::process::exit(if output.ok { 0 } else { 1 });
}

/// Spectrifex only has its system adapters for Windows so far.
#[cfg(not(windows))]
fn main() {
    spectrifex_platform::install_stderr_log();
    spectrifex_domain::log_error!("Spectrifex does not have an adapter for this system yet.");
    std::process::exit(1);
}
