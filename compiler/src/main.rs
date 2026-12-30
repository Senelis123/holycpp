//! The HolyC++ compiler, phase 1: the front end reads source and reports tokens.
//!
//! The command line is deliberately small. `holycpp lex <file>` prints one token
//! per line with its position, which is the shape a conformance test can diff.

mod decode;
mod lexer;
mod token;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("lex") => match args.get(2) {
            Some(path) => lex_file(path),
            None => {
                eprintln!("usage: holycpp lex <file>");
                ExitCode::from(2)
            }
        },
        Some("--version") | None => {
            println!("holycpp {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command {:?}; try: holycpp lex <file>", other);
            ExitCode::from(2)
        }
    }
}

fn lex_file(path: &str) -> ExitCode {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{}: {}", path, e);
            return ExitCode::from(1);
        }
    };
    let (src, encoding) = match decode::decode(path, &bytes) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("{}: {}", path, e);
            return ExitCode::from(1);
        }
    };
    if encoding == decode::Encoding::Cp437 {
        eprintln!("{}: legacy source, decoded as CP437", path);
    }
    match lexer::lex(&src) {
        Ok(tokens) => {
            for t in &tokens {
                println!(
                    "{}:{} {:?} {:?}",
                    t.span.start.line, t.span.start.column, t.kind, t.text
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}: {}", path, e);
            ExitCode::from(1)
        }
    }
}
