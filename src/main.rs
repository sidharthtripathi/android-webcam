#[cfg(feature = "studio")]
mod capture;
mod device;
mod diag;
mod framing;
#[cfg(feature = "studio")]
mod gui;
mod process;
#[cfg(feature = "recording-tests")]
mod recording;
mod report;
#[cfg(feature = "studio")]
mod studio;
#[cfg(feature = "studio")]
mod tray;
mod webcam;
#[cfg(feature = "studio")]
mod wifi;
#[cfg(feature = "studio")]
mod wifi_window;

use std::process::ExitCode;

const HELP: &str = "\
Usage:
  mintcam diag [--json]
  mintcam devices
  mintcam gui [--synthetic]
  mintcam webcam [--synthetic]
  mintcam probe <serial> <verified-absolute-scrcpy-path> [--json]

diag only probes the host. devices queries ADB after you request it.
probe queries the selected device and runs official scrcpy enumeration.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["diag"] | ["diag", "--json"] => {
            report::print(&diag::host(), args.len() == 2);
            Ok(())
        }
        #[cfg(feature = "studio")]
        ["gui"] | ["gui", "--synthetic"] => gui::run(args.len() == 2),
        #[cfg(not(feature = "studio"))]
        ["gui"] | ["gui", "--synthetic"] => {
            Err("Build with --features studio to open the desktop app.".into())
        }
        ["devices"] => device::devices(),
        ["webcam"] | ["webcam", "--synthetic"] => webcam::run(args.len() == 2, false),
        ["webcam", "--preview"] => webcam::run(false, true),
        ["webcam", "--synthetic", "--preview"] => webcam::run(true, true),
        #[cfg(feature = "recording-tests")]
        ["webcam", "--recording-test"] => webcam::run_recording_test(false, None),
        #[cfg(feature = "recording-tests")]
        ["webcam", "--synthetic", "--recording-test"] => webcam::run_recording_test(true, None),
        #[cfg(feature = "recording-tests")]
        ["webcam", "--synthetic", "--test-tone"] => {
            webcam::run_recording_test(true, Some(recording::AudioInput::TestTone))
        }
        #[cfg(feature = "recording-tests")]
        ["webcam", "--mic-source", monitor] => {
            if monitor.starts_with("mintcam_") && monitor.ends_with(".monitor") {
                webcam::run_recording_test(
                    false,
                    Some(recording::AudioInput::Monitor((*monitor).into())),
                )
            } else {
                Err("Provide the dedicated MintCam monitor source.".into())
            }
        }
        ["probe", serial, scrcpy] | ["probe", serial, scrcpy, "--json"] => {
            device::probe(serial, scrcpy).and_then(|checks| {
                report::print(&checks, args.len() == 4);
                if checks
                    .iter()
                    .any(|check| matches!(check.status, "FAIL" | "BLOCKED"))
                {
                    Err("Some device probes failed.".into())
                } else {
                    Ok(())
                }
            })
        }
        [] | ["--help"] | ["-h"] => {
            println!("{HELP}");
            Ok(())
        }
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("mintcam: {message}");
            ExitCode::FAILURE
        }
    }
}
