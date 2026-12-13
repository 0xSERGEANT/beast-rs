//! The beast-rs engine as a UCI program: a session on stdin and stdout with the default
//! configuration.

use std::io::{self, BufReader};
use std::process::ExitCode;

use beast_engine::{Engine, EngineConfig};

fn main() -> ExitCode {
    let engine = Engine::new(EngineConfig::default());
    match beast_uci::run(BufReader::new(io::stdin()), io::stdout(), engine) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("beast-uci: {error}");
            ExitCode::FAILURE
        }
    }
}
