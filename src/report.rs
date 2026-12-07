use std::fmt::Write;

pub struct Check {
    pub command: String,
    pub status: &'static str,
    pub code: Option<i32>,
    pub detail: String,
}

pub fn print(checks: &[Check], json: bool) {
    if json {
        println!("{{\"schema\":1,\"checks\":[");
        for (index, check) in checks.iter().enumerate() {
            let separator = if index + 1 == checks.len() { "" } else { "," };
            println!(
                "  {{\"command\":{},\"status\":{},\"exit_code\":{},\"detail\":{}}}{separator}",
                quoted(&check.command),
                quoted(check.status),
                check
                    .code
                    .map_or("null".to_owned(), |code| code.to_string()),
                quoted(&check.detail),
            );
        }
        println!("]}}");
    } else {
        for check in checks {
            let exit = check
                .code
                .map_or(String::new(), |code| format!(" (exit {code})"));
            println!("{} {}{exit}", check.status, check.command);
            for line in check.detail.lines() {
                println!("  {line}");
            }
        }
    }
}

fn quoted(value: &str) -> String {
    let mut result = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            control if control <= '\u{001f}' => {
                write!(result, "\\u{:04x}", u32::from(control)).unwrap();
            }
            other => result.push(other),
        }
    }
    result.push('"');
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_json_control_characters() {
        assert_eq!(quoted("a\t\n\r\\\"\0é"), r#""a\t\n\r\\\"\u0000é""#);
    }
}
