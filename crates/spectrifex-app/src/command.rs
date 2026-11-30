//! What the user asks for on the command line, and what the program prints.
//! Reading the arguments is a decision, so it is here and tested, not in `main`.

use std::path::PathBuf;

use spectrifex_domain::ports::{DecodeBencher, MediaOpener};
use spectrifex_domain::texts;

/// The frames `decode-bench` decodes when not told how many.
const BENCH_FRAMES: u32 = 2_000;

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Open the player, with a file or without one.
    Window(Option<PathBuf>),
    Probe {
        path: PathBuf,
        json: bool,
    },
    /// Decode without painting, to measure the decoder.
    DecodeBench {
        path: PathBuf,
        frames: u32,
        software: bool,
    },
    /// The install contract checks it (`fexarium.json`): it needs no window and no FFmpeg.
    Version,
    Help,
}

/// What the program should write, and whether it went well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub text: String,
    pub ok: bool,
}

impl Output {
    pub fn done(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ok: true,
        }
    }

    pub fn failed(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ok: false,
        }
    }
}

pub const HELP: &str = "Spectrifex: El reproductor de vídeo de la familia Fexarium

Uso:
  spectrifex [archivo]                 Abre el reproductor
  spectrifex probe <archivo> [--json]  Escribe las pistas de un archivo
  spectrifex decode-bench <archivo> [--frames N] [--software]
                                       Mide la decodificación sin pintar
  spectrifex --version                 Escribe la versión
  spectrifex help                      Esta ayuda
";

impl Command {
    /// Reads the arguments after the program's name. Without any, or with only
    /// a file, it is the player that is asked for.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Self, String> {
        let mut args = args.iter().map(AsRef::as_ref);
        let Some(first) = args.next() else {
            return Ok(Self::Window(None));
        };
        match first {
            "help" | "--help" | "-h" => Ok(Self::Help),
            "--version" => nothing_else(args).map(|()| Self::Version),
            "probe" => parse_probe(args),
            "decode-bench" => parse_decode_bench(args),
            option if option.starts_with('-') => Err(unknown_option(option)),
            file => nothing_else(args).map(|()| Self::Window(Some(file.into()))),
        }
    }

    /// Runs an order of the console. The window is the program's to open.
    pub fn run<E: MediaOpener + DecodeBencher>(&self, engine: &E) -> Output {
        match self {
            Self::Version => Output::done(concat!("spectrifex ", env!("CARGO_PKG_VERSION"))),
            Self::Help => Output::done(HELP),
            Self::Probe { path, json } => match engine.open(path) {
                Ok(session) => Output::done(if *json {
                    session.info().to_json()
                } else {
                    session.info().to_text()
                }),
                Err(reason) => {
                    let name = path.display().to_string();
                    Output::failed(format!("{}: {reason}", texts::cannot_open(&name)))
                }
            },
            Self::DecodeBench {
                path,
                frames,
                software,
            } => match engine.decode_bench(path, *frames, *software) {
                Ok(report) => Output::done(report.to_text()),
                Err(reason) => Output::failed(reason),
            },
            Self::Window(_) => Output::failed("la ventana la abre el programa"),
        }
    }
}

fn unknown_option(option: &str) -> String {
    format!("opción desconocida: {option}")
}

fn nothing_else<'a>(mut rest: impl Iterator<Item = &'a str>) -> Result<(), String> {
    match rest.next() {
        None => Ok(()),
        Some(other) => Err(format!("sobra: {other}")),
    }
}

/// The one file an order works on, given what is left that is not an option.
fn one_file(file: Option<PathBuf>, order: &str) -> Result<PathBuf, String> {
    file.ok_or_else(|| format!("{order}: falta el archivo"))
}

fn take_file(file: &mut Option<PathBuf>, argument: &str) -> Result<(), String> {
    if argument.starts_with('-') {
        return Err(unknown_option(argument));
    }
    match file.replace(argument.into()) {
        None => Ok(()),
        Some(_) => Err(format!("sobra: {argument}")),
    }
}

fn parse_probe<'a>(args: impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let (mut file, mut json) = (None, false);
    for argument in args {
        match argument {
            "--json" => json = true,
            other => take_file(&mut file, other)?,
        }
    }
    let path = one_file(file, "probe")?;
    Ok(Command::Probe { path, json })
}

fn parse_decode_bench<'a>(mut args: impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let (mut file, mut frames, mut software) = (None, BENCH_FRAMES, false);
    while let Some(argument) = args.next() {
        match argument {
            "--software" => software = true,
            "--frames" => {
                let count = args.next().ok_or("--frames: falta el número")?;
                frames = count
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| format!("--frames: {count} no es un número válido"))?;
            }
            other => take_file(&mut file, other)?,
        }
    }
    let path = one_file(file, "decode-bench")?;
    Ok(Command::DecodeBench {
        path,
        frames,
        software,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeOpener;

    fn parse(args: &[&str]) -> Result<Command, String> {
        Command::parse(args)
    }

    #[test]
    fn without_arguments_or_with_a_file_the_player_opens() {
        assert_eq!(parse(&[]), Ok(Command::Window(None)));
        assert_eq!(
            parse(&["a movie.mkv"]),
            Ok(Command::Window(Some("a movie.mkv".into())))
        );
    }

    #[test]
    fn help_and_version_are_orders_of_their_own() {
        for word in ["help", "--help", "-h"] {
            assert_eq!(parse(&[word]), Ok(Command::Help));
        }
        assert_eq!(parse(&["--version"]), Ok(Command::Version));
    }

    #[test]
    fn probe_takes_a_file_and_may_answer_in_json() {
        let expected = Command::Probe {
            path: "x".into(),
            json: true,
        };
        assert_eq!(parse(&["probe", "--json", "x"]), Ok(expected));
    }

    #[test]
    fn decode_bench_takes_its_options_in_any_order() {
        let expected = |frames, software| Command::DecodeBench {
            path: "x".into(),
            frames,
            software,
        };
        assert_eq!(parse(&["decode-bench", "x"]), Ok(expected(2_000, false)));
        assert_eq!(
            parse(&["decode-bench", "--software", "x", "--frames", "5"]),
            Ok(expected(5, true))
        );
    }

    #[test]
    fn what_it_does_not_understand_is_an_error_that_names_it() {
        let wrong: [(&[&str], &str); 8] = [
            (&["--fly"], "--fly"),
            (&["a", "b"], "b"),
            (&["--version", "--json"], "--json"),
            (&["probe"], "falta el archivo"),
            (&["probe", "x", "--fast"], "--fast"),
            (&["probe", "x", "y"], "y"),
            (&["decode-bench", "x", "--frames"], "falta el número"),
            (&["decode-bench", "x", "--frames", "0"], "0"),
        ];
        for (args, word) in wrong {
            let error = parse(args).unwrap_err();
            assert!(error.contains(word), "{args:?}: {error}");
        }
    }

    #[test]
    fn version_writes_the_line_the_install_contract_expects() {
        let out = Command::Version.run(&FakeOpener::default());
        assert!(out.ok);
        assert_eq!(
            out.text,
            format!("spectrifex {}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn decode_bench_writes_what_was_measured() {
        let order = Command::DecodeBench {
            path: "x".into(),
            frames: 7,
            software: true,
        };
        let out = order.run(&FakeOpener::default());
        assert!(out.ok && out.text.contains("7 fotogramas"), "{}", out.text);
    }

    #[test]
    fn probe_writes_what_the_file_has_or_why_it_cannot_be_opened() {
        let opener = FakeOpener::default();
        let probe = Command::Probe {
            path: "x".into(),
            json: false,
        };
        let out = probe.run(&opener);
        assert!(out.ok && out.text.contains("duración"), "{}", out.text);
        *opener.failure.borrow_mut() = Some("roto".into());
        let out = probe.run(&opener);
        assert_eq!(out, Output::failed("No se puede abrir x: roto"));
    }
}
