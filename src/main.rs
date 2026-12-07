mod adb;
mod capture;
mod desktop;
mod media;
mod process;
mod session;

use std::process::ExitCode;

const HELP: &str = "Usage: mintcam [gui [--synthetic] | devices | --help]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        [] | ["gui"] => desktop::run(false),
        ["gui", "--synthetic"] => desktop::run(true),
        ["devices"] => adb::devices(),
        ["--help"] | ["-h"] => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    if let Err(message) = result {
        eprintln!("mintcam: {message}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
