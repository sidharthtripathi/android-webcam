use gst::prelude::*;
use gstreamer as gst;
use std::fs;
use std::os::fd::AsRawFd;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const LABEL: &str = "MintCam Webcam";
const YUY2_FRAME_BYTES: usize = 1920 * 1080 * 2;
const PAGE_BYTES: usize = 4096;

#[derive(Clone, Copy)]
pub struct Device(u32);

impl Device {
    pub fn find() -> Result<Self, String> {
        let outputs = fs::read_dir("/sys/class/video4linux")
            .into_iter()
            .flatten()
            .filter_map(Result::ok);
        let mut matching = outputs.filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_prefix("video")?.parse().ok()?;
            let actual = fs::read_to_string(entry.path().join("name")).ok()?;
            (actual.trim() == LABEL).then_some(Self(number))
        });
        match (matching.next(), matching.next()) {
            (Some(device), None) => Ok(device),
            (None, _) => Err("MintCam Webcam is missing. Run the webcam setup first.".into()),
            _ => {
                Err("More than one device is named MintCam Webcam. Keep one MintCam output.".into())
            }
        }
    }

    pub(super) fn active(self) -> bool {
        fs::read_to_string(format!("/sys/class/video4linux/video{}/format", self.0))
            .is_ok_and(|format| !format.trim().is_empty())
    }

    pub(super) fn sink(self) -> Result<(String, Option<Writer>), String> {
        let number = self.0;
        let actual = fs::read_to_string(format!("/sys/class/video4linux/video{number}/name"));
        if !actual.is_ok_and(|name| name.trim() == LABEL) {
            return Err(format!("Expected {LABEL} at /dev/video{number}."));
        }
        if let Some(buffers) = loopback_buffer_count(number) {
            let writer = Writer::start(number, buffers)?;
            let sink = writer.sink()?;
            Ok((sink, Some(writer)))
        } else {
            Ok((
                format!("v4l2sink name=output device=/dev/video{number} io-mode=mmap sync=false"),
                None,
            ))
        }
    }
}

pub(super) struct Writer {
    child: Child,
    input: Option<ChildStdin>,
}

impl Writer {
    fn start(number: u32, buffers: u32) -> Result<Self, String> {
        let mut child = Command::new("/usr/bin/v4l2-ctl")
            .args([
                "--device",
                &format!("/dev/video{number}"),
                "--set-fmt-video-out=width=1920,height=1080,pixelformat=YUYV",
                "--set-output-parm=30",
                &format!("--stream-out-mmap={buffers}"),
                "--stream-from=-",
                "--silent",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|error| format!("Cannot start the V4L2 webcam writer: {error}"))?;
        let input = child.stdin.take();
        Ok(Self { child, input })
    }

    fn sink(&self) -> Result<String, String> {
        let descriptor = self
            .input
            .as_ref()
            .ok_or("Missing webcam writer pipe.")?
            .as_raw_fd();
        Ok(format!("fdsink name=output fd={descriptor} sync=false"))
    }

    pub(super) fn check(&mut self) -> Result<(), String> {
        match self.child.try_wait() {
            Ok(Some(status)) => Err(format!("The V4L2 webcam writer exited ({status}).")),
            Ok(None) => Ok(()),
            Err(error) => Err(format!("Cannot monitor the V4L2 webcam writer: {error}")),
        }
    }

    pub(super) fn pad_frames(output: &gst::Element) -> Result<(), String> {
        let pad = output
            .static_pad("sink")
            .ok_or("Missing webcam sink pad.")?;
        let padding = loopback_padding();
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(frame) = info.buffer_mut() {
                pad_loopback_frame(frame, &padding);
            }
            gst::PadProbeReturn::Ok
        });
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.input.take();
        reap_bridge(&mut self.child);
    }
}

fn reap_bridge(child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if child.try_wait().ok().flatten().is_some() {
            return;
        }
        thread::sleep(Duration::from_millis(30));
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn loopback_buffer_count(number: u32) -> Option<u32> {
    fs::read_to_string(format!("/sys/class/video4linux/video{number}/buffers"))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|count| (1..4).contains(count))
}

fn loopback_padding() -> gst::Memory {
    let padding = (PAGE_BYTES - YUY2_FRAME_BYTES % PAGE_BYTES) % PAGE_BYTES;
    gst::Buffer::from_slice(vec![0; padding])
        .peek_memory(0)
        .to_owned()
}

fn pad_loopback_frame(frame: &mut gst::Buffer, padding: &gst::Memory) {
    if frame.size() == YUY2_FRAME_BYTES {
        frame.make_mut().append_memory(padding.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_only_the_writer_copy() {
        gst::init().unwrap();
        let frame = gst::Buffer::from_slice(vec![1; YUY2_FRAME_BYTES]);
        let mut output = frame.clone();
        let padding = loopback_padding();
        pad_loopback_frame(&mut output, &padding);
        assert_eq!(frame.size(), YUY2_FRAME_BYTES);
        assert_eq!(output.size(), 4_149_248);
        let map = output.map_readable().unwrap();
        assert!(map.as_slice()[YUY2_FRAME_BYTES..]
            .iter()
            .all(|byte| *byte == 0));
    }
}
