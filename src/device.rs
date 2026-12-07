use crate::report::Check;
use crate::{diag, process};
use std::path::Path;

pub const ADB: &str = "/usr/bin/adb";
const SCRCPY_VERSION: &str = "5.0.1";

fn entries(output: &str) -> impl Iterator<Item = (&str, &str, impl Iterator<Item = &str>)> {
    output
        .lines()
        .skip_while(|line| line.trim() != "List of devices attached")
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (serial, state) = (fields.next()?, fields.next()?);
            Some((serial, state, fields))
        })
}

fn parse_devices(output: &str) -> impl Iterator<Item = (&str, &str)> {
    entries(output).map(|(serial, state, _)| (serial, state))
}

#[cfg(feature = "studio")]
pub fn authorized_network_devices() -> Result<Vec<(String, Option<String>)>, String> {
    let output = device_list()?;
    Ok(entries(&output)
        .filter(|(serial, state, _)| {
            *state == "device"
                && (serial.ends_with("._adb-tls-connect._tcp")
                    || serial.parse::<std::net::SocketAddr>().is_ok())
        })
        .map(|(serial, _, mut fields)| {
            let model = fields
                .find_map(|field| field.strip_prefix("model:"))
                .map(|model| model.replace('_', " "));
            (serial.to_owned(), model)
        })
        .collect())
}

fn device_list() -> Result<String, String> {
    let output = process::run(ADB, &["devices", "-l"], 8)
        .map_err(|_| "Could not start ADB discovery.".to_owned())?;
    if output.code != 0 || output.truncated {
        return Err(format!(
            "ADB discovery unavailable (exit {}). Run adb devices -l locally for details.",
            output.code
        ));
    }
    Ok(output.stdout)
}

fn public_state(state: &str) -> &str {
    match state {
        "device" => "authorized",
        "unauthorized" => "unauthorized",
        "offline" => "offline",
        "no" => "no permissions",
        _ => "unavailable",
    }
}

pub fn devices() -> Result<(), String> {
    let output = device_list()?;
    let mut devices = parse_devices(&output).peekable();
    if devices.peek().is_none() {
        println!("No ADB devices visible.");
        return Ok(());
    }
    for (index, (_, state)) in devices.enumerate() {
        println!("Device {} — {}", index + 1, public_state(state));
    }
    println!("Use adb devices -l in your terminal to select the exact serial.");
    Ok(())
}

pub fn selected(serial: &str) -> Result<(), String> {
    if serial.is_empty() || serial.starts_with('-') || serial.chars().any(char::is_whitespace) {
        return Err("Provide the exact serial from adb devices -l.".into());
    }
    let output = device_list()?;
    let mut matches = parse_devices(&output).filter(|(candidate, _)| *candidate == serial);
    match (matches.next(), matches.next()) {
        (Some((_, "device")), None) => Ok(()),
        (Some((_, state)), None) => Err(format!("Selected device is {}.", public_state(state))),
        (None, _) => Err("Selected device is absent from the ADB list.".into()),
        _ => Err("Selected serial is ambiguous.".into()),
    }
}

fn capability_lines(value: &str) -> impl Iterator<Item = &str> {
    value.lines().filter_map(|line| {
        if let Some((_, detail)) = line.split_once("List of ") {
            if ["cameras:", "video encoders:", "audio encoders:"].contains(&detail) {
                return line.get(line.len() - detail.len() - "List of ".len()..);
            }
        }
        let line = line.strip_prefix("    ")?;
        let line = line.trim_start();
        if line.starts_with("--camera-id=")
            || line.starts_with("High speed capture (--camera-high-speed):")
            || line.strip_prefix("- ").is_some_and(|size| {
                size.bytes()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit())
            })
            || line.starts_with("--video-codec=")
            || line.starts_with("--audio-codec=")
        {
            Some(line)
        } else {
            None
        }
    })
}

pub fn probe(serial: &str, scrcpy: &str) -> Result<Vec<Check>, String> {
    if !Path::new(scrcpy).is_absolute() || !Path::new(scrcpy).is_file() {
        return Err("Provide the absolute path to the verified scrcpy executable.".into());
    }
    let version = process::run(scrcpy, &["--version"], 5)
        .map_err(|_| "Could not start scrcpy.".to_owned())?;
    if version.code != 0
        || version
            .stdout
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            != Some(SCRCPY_VERSION)
    {
        return Err(format!(
            "Expected verified scrcpy {SCRCPY_VERSION}. See the Phase 1 setup guide."
        ));
    }
    let help = process::run(scrcpy, &["--help"], 5)
        .map_err(|_| "Could not read scrcpy help.".to_owned())?;
    let help_text = format!("{}\n{}", help.stdout, help.stderr);
    let flags = ["--list-cameras", "--list-camera-sizes", "--list-encoders"];
    if help.code != 0 || !flags.iter().all(|flag| help_text.contains(flag)) {
        return Err(
            "The selected scrcpy executable does not advertise the required list options.".into(),
        );
    }
    selected(serial)?;

    let mut checks = vec![
        Check {
            command: "scrcpy --version".into(),
            status: "PASS",
            code: Some(version.code),
            detail: format!("scrcpy {SCRCPY_VERSION}"),
        },
        Check {
            command: "scrcpy --help".into(),
            status: "PASS",
            code: Some(help.code),
            detail: flags.join(", "),
        },
    ];
    for property in [
        "ro.product.model",
        "ro.product.device",
        "ro.soc.model",
        "ro.build.version.release",
        "ro.build.version.sdk",
        "ro.build.version.incremental",
    ] {
        checks.push(diag::command(
            ADB,
            &["-s", serial, "shell", "getprop", property],
            &format!("adb -s <redacted> shell getprop {property}"),
            8,
            |out| out.stdout.trim().replace(serial, "<redacted>"),
        ));
    }
    for flag in flags {
        let mut check = diag::command(
            scrcpy,
            &["--serial", serial, flag],
            &format!("scrcpy --serial=<redacted> {flag}"),
            20,
            |out| {
                capability_lines(&out.stdout)
                    .chain(capability_lines(&out.stderr))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .replace(serial, "<redacted>")
            },
        );
        if check.status == "PASS" {
            let entry_prefix = if flag == "--list-encoders" {
                "--video-codec="
            } else {
                "--camera-id="
            };
            let has_entry = check
                .detail
                .lines()
                .any(|line| line.starts_with(entry_prefix));
            let has_sizes = flag != "--list-camera-sizes"
                || check.detail.lines().any(|line| line.starts_with("- "));
            if !has_entry || !has_sizes {
                check.status = "FAIL";
                check.detail =
                    "No recognized entries returned. Inspect the selected command locally.".into();
            } else {
                check.status = "ADVERTISED";
            }
        }
        checks.push(check);
    }
    Ok(checks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_device_states_without_including_metadata() {
        let output = "* daemon started successfully\nList of devices attached\nserial-a unauthorized usb:1\nhost:123 offline\nserial-b device transport_id:2\n\n";
        assert_eq!(
            parse_devices(output).collect::<Vec<_>>(),
            [
                ("serial-a", "unauthorized"),
                ("host:123", "offline"),
                ("serial-b", "device")
            ]
        );
    }

    #[test]
    fn retains_capability_lines_and_drops_connection_details() {
        let output = "INFO: Connected to 10.0.0.1:12345\n[server] INFO: List of cameras:\n    --camera-id=0 (back)\n        - 1920x1080 (fps=[30])\n    --video-codec=h264 --video-encoder=example\n";
        assert_eq!(
            capability_lines(output).collect::<Vec<_>>(),
            [
                "List of cameras:",
                "--camera-id=0 (back)",
                "- 1920x1080 (fps=[30])",
                "--video-codec=h264 --video-encoder=example"
            ]
        );
    }
}
