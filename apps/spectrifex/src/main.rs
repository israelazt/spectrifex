//! Spectrifex: the program. It creates the real adapters, hands them to the
//! application and prints what it returns. The decisions are not here.
//! See `ARCHITECTURE.md`.

mod os;

#[cfg(windows)]
fn main() {
    use spectrifex_app::Command;
    use spectrifex_platform::install_stderr_log;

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
    let output = command.run(&NoEngine);
    println!("{}", output.text);
    std::process::exit(if output.ok { 0 } else { 1 });
}

/// Stands where the FFmpeg engine goes until task 4.2 brings it.
#[cfg(windows)]
struct NoEngine;

#[cfg(windows)]
impl spectrifex_domain::ports::MediaOpener for NoEngine {
    fn open(
        &self,
        _: &std::path::Path,
    ) -> Result<Box<dyn spectrifex_domain::ports::MediaSession>, String> {
        Err("el motor llega en la tarea 4.2".into())
    }
}

/// Spectrifex only has its system adapters for Windows so far.
#[cfg(not(windows))]
fn main() {
    spectrifex_platform::install_stderr_log();
    spectrifex_domain::log_error!("Spectrifex does not have an adapter for this system yet.");
    std::process::exit(1);
}
