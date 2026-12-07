pub mod wifi;

use crate::process;

pub const ADB: &str = "/usr/bin/adb";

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
}
