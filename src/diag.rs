use crate::process::{self, Output};
use crate::report::Check;
use std::fs;
use std::path::Path;

pub fn command(
    program: &str,
    args: &[&str],
    label: &str,
    seconds: u32,
    select: impl FnOnce(&Output) -> String,
) -> Check {
    match process::run(program, args, seconds) {
        Ok(output) => {
            let (status, detail) = match output.code {
                0 if !output.truncated => ("PASS", select(&output)),
                0 => ("FAIL", "Diagnostic output exceeded its limit.".into()),
                124 | 137 => ("FAIL", "Probe timed out or was killed.".into()),
                127 => (
                    "BLOCKED",
                    "Tool unavailable. Check the Phase 1 setup guide.".into(),
                ),
                _ => ("FAIL", "Probe failed. Inspect locally if needed.".into()),
            };
            Check {
                command: label.into(),
                status,
                code: Some(output.code),
                detail,
            }
        }
        Err(error) => Check {
            command: label.into(),
            status: "BLOCKED",
            code: None,
            detail: format!("Could not run probe: {:?}", error.kind()),
        },
    }
}

fn lines(output: &Output, prefixes: &[&str]) -> String {
    output
        .stdout
        .lines()
        .filter(|line| prefixes.iter().any(|prefix| line.starts_with(prefix)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn nodes(directory: &str, prefix: &str) -> Check {
    let mut names: Vec<_> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            name.strip_prefix(prefix).is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
        })
        .collect();
    names.sort();
    let (status, detail) = if names.is_empty() {
        ("BLOCKED", "No matching device nodes visible.".into())
    } else {
        ("PASS", names.join(", "))
    };

    Check {
        command: format!("{directory}/{prefix}*"),
        status,
        code: None,
        detail,
    }
}

pub fn host() -> Vec<Check> {
    let video_nodes = nodes("/dev", "video");
    let video_available = video_nodes.status == "PASS";
    let mut checks = vec![
        command(
            "cat",
            &["/etc/os-release"],
            "cat /etc/os-release",
            3,
            |out| lines(out, &["PRETTY_NAME=", "UBUNTU_CODENAME="]),
        ),
        command("uname", &["-rm"], "uname -rm", 3, |out| {
            out.stdout.trim().into()
        }),
        command("lscpu", &[], "lscpu", 3, |out| {
            lines(out, &["Architecture:", "CPU(s):", "Model name:"])
        }),
        command("free", &["-h"], "free -h", 3, |out| lines(out, &["Mem:"])),
        video_nodes,
        nodes("/dev/dri", "card"),
        nodes("/dev/dri", "renderD"),
        nodes("/dev/bus/usb", ""),
        command("lsusb", &["-t"], "lsusb -t", 4, |out| {
            out.stdout.trim().into()
        }),
        command(
            "modinfo",
            &["-n", "v4l2loopback"],
            "modinfo -n v4l2loopback",
            4,
            |out| out.stdout.trim().into(),
        ),
        command("dkms", &["status"], "dkms status", 5, |out| {
            lines(out, &["v4l2loopback/"])
        }),
        command("mokutil", &["--sb-state"], "mokutil --sb-state", 4, |out| {
            lines(out, &["SecureBoot", "Platform is"])
        }),
        command("pactl", &["info"], "pactl info", 4, |out| {
            lines(out, &["Server Name:", "Server Version:"])
        }),
    ];

    for kind in ["sinks", "sources"] {
        checks.push(command(
            "pactl",
            &["list", "short", kind],
            &format!("pactl list short {kind}"),
            4,
            |out| format!("{} entries", out.stdout.lines().count()),
        ));
    }

    if Path::new("/dev/dri/renderD128").exists() {
        checks.push(command(
            "vainfo",
            &["--display", "drm", "--device", "/dev/dri/renderD128"],
            "vainfo --display drm --device /dev/dri/renderD128",
            5,
            |out| lines(out, &["vainfo:", "      VAProfile"]),
        ));
    }
    if video_available {
        checks.push(command(
            "v4l2-ctl",
            &["--list-devices"],
            "v4l2-ctl --list-devices",
            5,
            |out| lines(out, &["\t/dev/video", "\t/dev/media"]),
        ));
    }

    for (program, flag, prefixes) in [
        ("rustc", "--version", &["rustc "][..]),
        ("cargo", "--version", &["cargo "][..]),
        (
            "/usr/bin/adb",
            "version",
            &["Android Debug Bridge version", "Version "][..],
        ),
        (
            "gst-launch-1.0",
            "--version",
            &["gst-launch", "GStreamer "][..],
        ),
        ("v4l2-ctl", "--version", &["v4l2-ctl "][..]),
        ("ffprobe", "-version", &["ffprobe version"][..]),
        ("ffmpeg", "-version", &["ffmpeg version"][..]),
    ] {
        checks.push(command(
            program,
            &[flag],
            &format!("{program} {flag}"),
            5,
            |out| lines(out, prefixes),
        ));
    }

    for package in ["gtk4", "gstreamer-1.0", "gstreamer-video-1.0"] {
        checks.push(command(
            "pkg-config",
            &["--modversion", package],
            &format!("pkg-config --modversion {package}"),
            4,
            |out| out.stdout.trim().into(),
        ));
    }

    let elements = [
        "v4l2src",
        "v4l2sink",
        "queue",
        "tee",
        "videocrop",
        "videoflip",
        "videoscale",
        "videoconvert",
        "videorate",
        "capsfilter",
        "videotestsrc",
        "fakesink",
        "gtk4paintablesink",
        "pulsesrc",
        "audioconvert",
        "audioresample",
        "volume",
        "level",
        "matroskamux",
        "h264parse",
        "opusenc",
        "splitmuxsink",
        "vah264enc",
        "x264enc",
        "vapostproc",
    ];
    checks.push(command(
        "gst-inspect-1.0",
        &[],
        "gst-inspect-1.0 (element registry)",
        15,
        |out| {
            let factories: std::collections::HashSet<_> = out
                .stdout
                .lines()
                .filter_map(|line| line.split(':').nth(1).map(str::trim))
                .collect();
            elements
                .iter()
                .map(|element| {
                    let availability = if factories.contains(element) {
                        "available"
                    } else {
                        "missing"
                    };
                    format!("{element}: {availability}")
                })
                .collect::<Vec<_>>()
                .join("\n")
        },
    ));

    checks
}
