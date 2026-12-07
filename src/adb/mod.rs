pub mod wifi;

use crate::process;

pub const ADB: &str = "/usr/bin/adb";

pub fn usb_serial() -> Result<String, String> {
    let output = process::run(ADB, &["-d", "get-serialno"], 5)
        .map_err(|_| "Android USB support is unavailable. Try reinstalling MintCam.")?;
    usb_serial_from(output)
}

fn usb_serial_from(output: process::Output) -> Result<String, String> {
    let serial = output.stdout.trim();
    if output.code == 0 && !output.truncated && !serial.is_empty() && serial != "unknown" {
        return Ok(serial.to_owned());
    }
    let detail = output.stderr.to_ascii_lowercase();
    let message = if detail.contains("unauthorized") {
        "Unlock your phone, tap Allow USB debugging, then click Start USB again."
    } else if detail.contains("more than one") {
        "Leave only the phone you want to use connected by USB, then try again."
    } else if detail.contains("offline") || detail.contains("permission") {
        "Unlock your phone, reconnect the USB cable, and approve USB debugging if asked."
    } else {
        "Connect your phone with a USB data cable, turn on USB debugging, and try again."
    };
    Err(message.into())
}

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
            "Could not load the phone list (ADB exit {}). Reopen MintCam and try again.",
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
        return Err("MintCam could not identify the selected phone.".into());
    }
    let output = device_list()?;
    let mut matches = parse_devices(&output).filter(|(candidate, _)| *candidate == serial);
    match (matches.next(), matches.next()) {
        (Some((_, "device")), None) => Ok(()),
        (Some((_, "unauthorized")), None) => {
            Err("Unlock your phone and approve debugging access, then try again.".into())
        }
        (Some((_, state)), None) => Err(format!(
            "The selected phone is {}. Reconnect and try again.",
            public_state(state)
        )),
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

    #[test]
    fn usb_authorization_failure_gives_phone_side_instructions() {
        let result = usb_serial_from(process::Output {
            code: 1,
            stdout: String::new(),
            stderr: "adb: device unauthorized.".into(),
            truncated: false,
        });
        assert!(result.unwrap_err().contains("tap Allow USB debugging"));
    }
}
