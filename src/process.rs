use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::thread;

const OUTPUT_LIMIT: usize = 128 * 1024;

pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

pub fn run(program: &str, args: &[&str], seconds: u32) -> io::Result<Output> {
    run_with_input(program, args, seconds, None)
}

pub fn run_with_input(
    program: &str,
    args: &[&str],
    seconds: u32,
    input: Option<&[u8]>,
) -> io::Result<Output> {
    let mut child = Command::new("/usr/bin/timeout")
        .args(["--signal=INT", "--kill-after=3s", &format!("{seconds}s")])
        .arg(program)
        .args(args)
        .env("LC_ALL", "C")
        .env("ADB", "/usr/bin/adb")
        .env_remove("SCRCPY_SERVER_PATH")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let (status, stdout, stderr) = thread::scope(|scope| {
        let stdout = scope.spawn(move || read_capped(stdout));
        let stderr = scope.spawn(move || read_capped(stderr));
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            // The reader may exit before using stdin. Its exit status and
            // diagnostics take precedence over the resulting broken pipe.
            let _ = stdin.write_all(input);
        }
        (
            child.wait(),
            stdout.join().expect("stdout reader panicked"),
            stderr.join().expect("stderr reader panicked"),
        )
    });

    let status = status?;
    let (stdout, stdout_truncated) = stdout?;
    let (stderr, stderr_truncated) = stderr?;
    Ok(Output {
        code: status.code().unwrap_or_else(|| {
            use std::os::unix::process::ExitStatusExt;
            128 + status.signal().unwrap_or(0)
        }),
        stdout,
        stderr,
        truncated: stdout_truncated || stderr_truncated,
    })
}

fn read_capped(mut input: impl Read) -> io::Result<(String, bool)> {
    let mut retained = Vec::new();
    let mut buffer = [0; 8192];
    let mut truncated = false;
    loop {
        let length = input.read(&mut buffer)?;
        if length == 0 {
            return Ok((String::from_utf8_lossy(&retained).into_owned(), truncated));
        }
        let keep = length.min(OUTPUT_LIMIT - retained.len());
        retained.extend_from_slice(&buffer[..keep]);
        truncated |= keep < length;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "studio")]
    #[test]
    fn writes_short_input_and_closes_stdin() {
        let data = b"123456\n";
        let output = run_with_input("/usr/bin/cat", &[], 5, Some(data)).unwrap();
        assert_eq!(output.code, 0);
        assert_eq!(output.stdout.as_bytes(), data);
    }

    #[test]
    fn timeout_interrupts_a_stalled_probe() {
        let output = run("/usr/bin/sleep", &["10"], 1).unwrap();
        assert_eq!(output.code, 124);
    }

    #[test]
    fn drains_both_pipes_past_the_limit() {
        let output = run(
            "/bin/sh",
            &[
                "-c",
                "head -c 200000 /dev/zero; head -c 200000 /dev/zero >&2",
            ],
            5,
        )
        .unwrap();
        assert_eq!(output.code, 0);
        assert_eq!(output.stdout.len(), OUTPUT_LIMIT);
        assert_eq!(output.stderr.len(), OUTPUT_LIMIT);
        assert!(output.truncated);
    }
}
