use crate::framing::{Framing, Profile, COMMANDS};
#[cfg(feature = "recording-tests")]
use crate::recording::{AudioInput, Recorder};
use gst::prelude::*;
use gstreamer as gst;
use std::fs;
use std::io::{self, BufRead, Read};
use std::os::fd::AsRawFd;
#[cfg(feature = "studio")]
use std::os::fd::BorrowedFd;
use std::os::unix::fs::OpenOptionsExt;
#[cfg(feature = "recording-tests")]
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SOURCE_NODE: &str = "/dev/video20";
const LEGACY_WEBCAM_NUMBER: u32 = 21;
pub const PREVIEW_WIDTH: i32 = 640;
pub const PREVIEW_HEIGHT: i32 = 360;
const YUY2_FRAME_BYTES: usize = 1920 * 1080 * 2;
const PAGE_BYTES: usize = 4096;
const OUTPUT_CAPS: &str =
    "video/x-raw,format=YUY2,width=1920,height=1080,framerate=30/1,pixel-aspect-ratio=1/1";

const LINUX_NONBLOCK: i32 = 0o4000;

#[cfg(feature = "studio")]
#[derive(Clone, Copy)]
pub struct DesktopPipeline<'a> {
    pub video: Option<BorrowedFd<'a>>,
    pub size: [i32; 2],
    pub output: Option<u32>,
    pub requests: &'a mpsc::Receiver<String>,
    pub events: &'a mpsc::SyncSender<crate::studio::Event>,
    pub latest: &'a Mutex<Option<Vec<u8>>>,
    pub preview_enabled: &'a AtomicBool,
    pub received_video: &'a AtomicBool,
}

struct LoopbackReader {
    running: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<Result<(), String>>>,
}

impl LoopbackReader {
    fn start(appsrc: gst::Element, [width, height]: [i32; 2]) -> Result<Self, String> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(LINUX_NONBLOCK)
            .open(SOURCE_NODE)
            .map_err(|error| format!("Cannot open the phone video source: {error}"))?;
        let running = Arc::new(AtomicBool::new(true));
        let worker_running = Arc::clone(&running);
        let bytes = width as usize * height as usize * 3 / 2;
        let worker = thread::spawn(move || read_loopback(file, &appsrc, bytes, &worker_running));
        Ok(Self {
            running,
            worker: Some(worker),
        })
    }

    fn finished(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(thread::JoinHandle::is_finished)
    }

    fn stop(&mut self) -> Result<(), String> {
        self.running.store(false, Ordering::Relaxed);
        self.worker.take().map_or(Ok(()), |worker| {
            worker
                .join()
                .map_err(|_| "The phone video reader stopped unexpectedly.")?
        })
    }
}

impl Drop for LoopbackReader {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn read_loopback(
    mut source: impl Read,
    appsrc: &gst::Element,
    frame_bytes: usize,
    running: &AtomicBool,
) -> Result<(), String> {
    let mut frame = vec![0; frame_bytes];
    while running.load(Ordering::Relaxed) {
        match source.read(&mut frame) {
            Ok(length) if length == frame_bytes => {
                let buffer = gst::Buffer::from_mut_slice(std::mem::replace(
                    &mut frame,
                    vec![0; frame_bytes],
                ));
                let flow = appsrc.emit_by_name::<gst::FlowReturn>("push-buffer", &[&buffer]);
                flow.into_result()
                    .map_err(|error| format!("Could not forward a phone frame: {error}"))?;
            }
            Ok(0) => thread::sleep(Duration::from_millis(4)),
            Ok(length) => {
                return Err(format!(
                    "Phone delivered {length} bytes, expected {frame_bytes} for one I420 frame."
                ))
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => (),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(4))
            }
            Err(error) => return Err(format!("Cannot read the phone video source: {error}")),
        }
    }
    Ok(())
}

struct LoopbackWriter {
    child: Child,
    input: Option<ChildStdin>,
}

impl LoopbackWriter {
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
}

impl Drop for LoopbackWriter {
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

fn source_size() -> Result<[i32; 2], String> {
    check_device_label(20, "MintCam Source (internal)")?;
    let format = fs::read_to_string("/sys/class/video4linux/video20/format")
        .map_err(|error| format!("Cannot read the active source format: {error}"))?;
    let size = format
        .trim()
        .split_once(':')
        .and_then(|(_, format)| format.split_once('@'))
        .and_then(|(size, _)| size.split_once('x'))
        .and_then(|(w, h)| Some([w.parse::<i32>().ok()?, h.parse::<i32>().ok()?]))
        .filter(|size| {
            size.iter()
                .all(|value| (2..=8192).contains(value) && value % 2 == 0)
        })
        .ok_or("Start the MintCam phone producer with an even-sized source first.")?;
    Ok(size)
}

fn check_device_label(number: u32, label: &str) -> Result<(), String> {
    let actual = fs::read_to_string(format!("/sys/class/video4linux/video{number}/name"));
    if actual.is_ok_and(|name| name.trim() == label) {
        Ok(())
    } else {
        Err(format!("Expected {label} at /dev/video{number}."))
    }
}

#[cfg(feature = "studio")]
pub fn desktop_output() -> Result<u32, String> {
    let outputs = fs::read_dir("/sys/class/video4linux")
        .into_iter()
        .flatten()
        .filter_map(Result::ok);
    let mut matching = outputs.filter_map(|entry| {
        let name = entry.file_name();
        let number = name.to_str()?.strip_prefix("video")?.parse().ok()?;
        check_device_label(number, "MintCam Webcam").ok()?;
        Some(number)
    });
    match (matching.next(), matching.next()) {
        (Some(number), None) => Ok(number),
        (None, _) => Err("MintCam Webcam is missing. Run the webcam setup first.".into()),
        _ => Err("More than one device is named MintCam Webcam. Keep one MintCam output.".into()),
    }
}

fn usb_source(fd: i32) -> String {
    format!("fdsrc fd={fd} ! h264parse ! avdec_h264 max-threads=1 ! videoconvert")
}

fn terminal_commands() -> mpsc::Receiver<String> {
    let (send, receive) = mpsc::sync_channel(8);
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    receive
}

#[cfg(feature = "studio")]
struct DesktopPreview<'a> {
    desktop: &'a DesktopPipeline<'a>,
    gate: &'a gst::Element,
    sink: gst::Element,
    started: Instant,
    got_frame: bool,
    ready: bool,
    enabled: bool,
}

#[cfg(feature = "studio")]
impl<'a> DesktopPreview<'a> {
    fn new(desktop: &'a DesktopPipeline<'a>, gate: &'a gst::Element, sink: gst::Element) -> Self {
        Self {
            desktop,
            gate,
            sink,
            started: Instant::now(),
            got_frame: false,
            ready: false,
            enabled: true,
        }
    }

    fn update(&mut self, synthetic: bool) -> Result<(), String> {
        let wanted = self.desktop.preview_enabled.load(Ordering::Relaxed);
        if self.ready && wanted != self.enabled {
            self.gate.set_property("drop", !wanted);
            self.enabled = wanted;
        }
        if let Some(sample) = self
            .sink
            .emit_by_name::<Option<gst::Sample>>("try-pull-sample", &[&0u64])
        {
            let mapped = sample
                .buffer()
                .and_then(|buffer| buffer.map_readable().ok());
            if let Some(frame) = mapped {
                self.got_frame = true;
                if wanted {
                    *self.desktop.latest.lock().expect("preview slot") =
                        Some(frame.as_slice().to_vec());
                }
            }
        }
        if !self.ready {
            let output_active = synthetic
                || self.desktop.output.is_some_and(|number| {
                    fs::read_to_string(format!("/sys/class/video4linux/video{number}/format"))
                        .is_ok_and(|format| !format.trim().is_empty())
                });
            if self.got_frame && output_active {
                self.ready = true;
                let _ = self
                    .desktop
                    .events
                    .try_send(crate::studio::Event::Ready(self.desktop.size));
            } else if self.started.elapsed() > Duration::from_secs(9) {
                return Err(
                    "The webcam did not become active. Check the MintCam Webcam device.".into(),
                );
            }
        }
        Ok(())
    }
}

fn set_margins(element: &gst::Element, margins: [i32; 4]) {
    for (name, value) in ["left", "right", "top", "bottom"].into_iter().zip(margins) {
        element.set_property(name, value);
    }
}

pub fn run(synthetic: bool, preview: bool) -> Result<(), String> {
    run_pipeline(
        synthetic,
        preview,
        #[cfg(feature = "studio")]
        None,
        #[cfg(feature = "recording-tests")]
        None,
    )
}

#[cfg(feature = "recording-tests")]
pub fn run_recording_test(synthetic: bool, audio: Option<AudioInput>) -> Result<(), String> {
    run_pipeline(
        synthetic,
        false,
        #[cfg(feature = "studio")]
        None,
        Some(RecordingTest { audio }),
    )
}

#[cfg(feature = "studio")]
pub fn run_desktop(options: DesktopPipeline<'_>) -> Result<(), String> {
    run_pipeline(
        options.video.is_none(),
        false,
        Some(options),
        #[cfg(feature = "recording-tests")]
        None,
    )
}

#[cfg(feature = "recording-tests")]
struct RecordingTest {
    audio: Option<AudioInput>,
}

fn run_pipeline(
    synthetic: bool,
    stdout_preview: bool,
    #[cfg(feature = "studio")] desktop: Option<DesktopPipeline<'_>>,
    #[cfg(feature = "recording-tests")] test: Option<RecordingTest>,
) -> Result<(), String> {
    #[cfg(feature = "recording-tests")]
    let audio = test.as_ref().and_then(|test| test.audio.clone());
    gst::init().map_err(|error| error.to_string())?;
    #[cfg(feature = "studio")]
    let usb_fd = desktop
        .as_ref()
        .and_then(|desktop| desktop.video)
        .map(|fd| fd.as_raw_fd());
    #[cfg(not(feature = "studio"))]
    let usb_fd: Option<i32> = None;
    #[cfg(feature = "studio")]
    let desktop_preview = desktop.is_some();
    #[cfg(not(feature = "studio"))]
    let desktop_preview = false;
    let preview = stdout_preview || desktop_preview;
    let use_read = usb_fd.is_none() && !synthetic && loopback_buffer_count(20).is_some();
    #[cfg(feature = "studio")]
    let phone_size = desktop
        .as_ref()
        .filter(|desktop| desktop.video.is_some())
        .map(|desktop| desktop.size);
    #[cfg(not(feature = "studio"))]
    let phone_size: Option<[i32; 2]> = None;
    let size = if let Some(size) = phone_size {
        size
    } else if synthetic {
        [640, 360]
    } else {
        source_size()?
    };
    let [width, height] = size;
    let source = if let Some(fd) = usb_fd {
        usb_source(fd)
    } else if synthetic {
        "videotestsrc pattern=smpte100 is-live=true".to_owned()
    } else if use_read {
        status(
            preview,
            "Using the read interface for the phone video source.",
        );
        format!(
            "appsrc name=phone_input is-live=true format=time do-timestamp=true block=false \
             max-buffers=2 leaky-type=downstream caps=video/x-raw,format=I420,width={width},height={height},framerate=30/1,colorimetry=2:4:7:1"
        )
    } else {
        format!("v4l2src device={SOURCE_NODE} io-mode=mmap")
    };
    let mut writer = None;
    let sink = if synthetic {
        "fakesink name=output sync=false".to_owned()
    } else {
        #[cfg(feature = "studio")]
        let number = desktop
            .as_ref()
            .and_then(|desktop| desktop.output)
            .unwrap_or(LEGACY_WEBCAM_NUMBER);
        #[cfg(not(feature = "studio"))]
        let number = LEGACY_WEBCAM_NUMBER;
        check_device_label(number, "MintCam Webcam")?;
        if let Some(buffers) = loopback_buffer_count(number) {
            status(
                preview,
                format!("Using the V4L2 writer with {buffers} buffers."),
            );
            let output = LoopbackWriter::start(number, buffers)?;
            let sink = output.sink()?;
            writer = Some(output);
            sink
        } else {
            format!("v4l2sink name=output device=/dev/video{number} io-mode=mmap sync=false")
        }
    };
    let mut profile = Profile::new([width, height]);
    let destination = if preview {
        let preview_sink = if desktop_preview {
            "appsink name=preview drop=true max-buffers=1 wait-on-eos=false sync=false async=false"
        } else {
            "fdsink fd=1 sync=false async=false"
        };
        format!(
            "tee name=processed processed. ! queue max-size-buffers=2 max-size-bytes=0 \
             max-size-time=0 leaky=downstream ! {sink} \
             processed. ! queue max-size-buffers=1 max-size-bytes=0 max-size-time=0 leaky=downstream \
             ! valve name=preview_gate drop-mode=forward-sticky-events \
             ! videoscale ! videoconvert ! video/x-raw,format=RGBA,width={PREVIEW_WIDTH},height={PREVIEW_HEIGHT} \
             ! {preview_sink}"
        )
    } else {
        sink
    };
    let pipeline = gst::parse::launch(&format!(
        "{source} ! video/x-raw,format=I420,width={width},height={height} \
         ! queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 leaky=downstream \
         ! videocrop name=crop ! videoflip name=rotation ! videoflip name=flip \
         ! videocrop name=fill ! videoscale add-borders=true ! videoconvert ! videorate \
         ! {OUTPUT_CAPS} ! {destination}"
    ))
    .map_err(|error| error.to_string())?
    .downcast::<gst::Pipeline>()
    .map_err(|_| "Expected a GStreamer pipeline.")?;
    let element = |name| pipeline.by_name(name).ok_or("Missing pipeline element.");
    let crop = element("crop")?;
    let rotation = element("rotation")?;
    let flip = element("flip")?;
    let fill = element("fill")?;
    let input = crop.static_pad("sink").ok_or("Missing crop sink pad.")?;
    let output = element("output")?
        .static_pad("sink")
        .ok_or("Missing webcam sink pad.")?;
    let preview_gate = pipeline.by_name("preview_gate");
    #[cfg(feature = "studio")]
    let mut desktop_display = desktop.as_ref().map(|desktop| {
        DesktopPreview::new(
            desktop,
            preview_gate.as_ref().expect("desktop preview valve"),
            element("preview").expect("desktop preview sink"),
        )
    });
    let pending = Arc::new(Mutex::new(None::<Framing>));
    let frame_update = Arc::clone(&pending);
    let started = Instant::now();
    let last_frame_ms = Arc::new(AtomicU64::new(0));
    let source_frame_ms = Arc::clone(&last_frame_ms);
    input
        .add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            let arrived = started.elapsed();
            source_frame_ms.store(arrived.as_millis() as u64 + 1, Ordering::Relaxed);
            // An input read can contain part of an access unit or several units.
            // Timestamp decoded frames individually so videorate always has a PTS.
            if usb_fd.is_some() {
                if let Some(frame) = info.buffer_mut() {
                    let frame = frame.make_mut();
                    frame.set_pts(gst::ClockTime::from_nseconds(arrived.as_nanos() as u64));
                    frame.set_dts(gst::ClockTime::NONE);
                }
            }
            let settings = frame_update.lock().expect("framing state").take();
            if let Some(settings) = settings {
                set_margins(&crop, settings.crop);
                rotation.set_property_from_str("video-direction", settings.rotation);
                flip.set_property_from_str("video-direction", settings.flip);
                set_margins(&fill, settings.fill);
                status(preview, "Applied framing.");
            }
            gst::PadProbeReturn::Ok
        })
        .ok_or("Failed to install the framing update probe.")?;
    output.add_probe(gst::PadProbeType::BUFFER, move |pad, _| {
        if let Some(caps) = pad.current_caps() {
            status(preview, format!("Webcam output streaming with {caps}"));
        }
        gst::PadProbeReturn::Remove
    });

    #[cfg(feature = "recording-tests")]
    let recorder = test.as_ref().map(|_| Recorder::default());
    #[cfg(feature = "recording-tests")]
    if let Some(recorder) = recorder.as_ref() {
        let video_recorder = recorder.clone();
        output.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(frame) = info.buffer() {
                video_recorder.push(frame);
            }
            gst::PadProbeReturn::Ok
        });
    }
    if writer.is_some() {
        let padding = loopback_padding();
        output.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(frame) = info.buffer_mut() {
                pad_loopback_frame(frame, &padding);
            }
            gst::PadProbeReturn::Ok
        });
    }
    #[cfg(feature = "recording-tests")]
    let mut recording = None;
    let terminal = (!desktop_preview).then(terminal_commands);
    #[cfg(feature = "studio")]
    let external = desktop.as_ref().map(|desktop| desktop.requests);
    #[cfg(not(feature = "studio"))]
    let external = None;
    let receive = terminal.as_ref().or(external).expect("webcam commands");
    status(
        preview,
        format!("Source {width}×{height}. Commands: {COMMANDS}"),
    );
    if pipeline.set_state(gst::State::Playing).is_err() {
        let _ = pipeline.set_state(gst::State::Null);
        return Err("Failed to start the webcam pipeline.".into());
    }
    let bus = pipeline.bus().ok_or("Missing GStreamer message bus.")?;
    let phone_input = pipeline.by_name("phone_input");
    let mut reader = match phone_input.as_ref() {
        Some(input) => match LoopbackReader::start(input.clone(), [width, height]) {
            Ok(reader) => Some(reader),
            Err(error) => {
                let _ = pipeline.set_state(gst::State::Null);
                return Err(error);
            }
        },
        None => None,
    };
    let result = loop {
        #[cfg(feature = "studio")]
        if let Some(preview) = desktop_display.as_mut() {
            if let Err(error) = preview.update(synthetic) {
                break Err(error);
            }
        }
        if let Some(input) = reader.as_mut() {
            if input.finished() {
                break input
                    .stop()
                    .and(Err("The phone video reader ended.".into()));
            }
        }
        if let Some(output) = writer.as_mut() {
            match output.child.try_wait() {
                Ok(Some(status)) => {
                    break Err(format!("The V4L2 webcam writer exited ({status})."))
                }
                Ok(None) => (),
                Err(error) => break Err(format!("Cannot monitor the V4L2 webcam writer: {error}")),
            }
        }
        let elapsed = started.elapsed().as_millis() as u64;
        let last_frame = last_frame_ms.load(Ordering::Relaxed);
        #[cfg(feature = "studio")]
        if last_frame != 0 {
            if let Some(desktop) = &desktop {
                desktop.received_video.store(true, Ordering::Relaxed);
            }
        }
        if last_frame == 0 && elapsed > 8_000 {
            break Err("No frames arrived from the source in eight seconds.".into());
        }
        if last_frame != 0 && elapsed.saturating_sub(last_frame) > 3_000 {
            break Err("The source stopped delivering video.".into());
        }
        #[cfg(feature = "recording-tests")]
        if recording
            .as_ref()
            .is_some_and(thread::JoinHandle::is_finished)
        {
            if let Some(recorder) = recorder.as_ref() {
                recorder.stop();
            }
            if let Some(worker) = recording.take() {
                record_result(worker, preview);
            }
        }
        match receive.try_recv() {
            Ok(command) if command.trim() == "quit" => break Ok(()),
            #[cfg(feature = "recording-tests")]
            Ok(command) if command.trim() == "stop" && recorder.is_some() => {
                if let Some(recorder) = recorder.as_ref() {
                    recorder.stop();
                }
            }
            #[cfg(feature = "recording-tests")]
            Ok(command) if command.trim_start().starts_with("record ") && recorder.is_some() => {
                let recorder = recorder.as_ref().expect("recording test enabled");
                if recording.is_some() {
                    eprintln!("mintcam: A recording is active or finalizing.");
                } else if let Some(caps) = output.current_caps() {
                    let directory = command.trim_start()["record ".len()..].trim();
                    if directory.is_empty() {
                        eprintln!("mintcam: Supply an existing recording directory.");
                    } else {
                        match recorder.start(Path::new(directory), caps, audio.clone()) {
                            Ok(worker) => {
                                recording = Some(worker);
                                if audio.is_some() {
                                    status(preview, "Processed recording started with audio.");
                                } else {
                                    status(preview, "Processed video recording started.");
                                }
                            }
                            Err(error) => eprintln!("mintcam: {error}"),
                        }
                    }
                } else {
                    eprintln!("mintcam: Wait for the webcam output before recording.");
                }
            }
            Ok(command) => match profile.update(&command) {
                Ok(framing) => {
                    *pending.lock().expect("framing state") = Some(framing);
                    status(preview, "Queued framing change.");
                }
                Err(error) => {
                    #[cfg(feature = "studio")]
                    if let Some(desktop) = desktop.as_ref() {
                        let _ = desktop
                            .events
                            .try_send(crate::studio::Event::Status(error.to_owned()));
                    }
                    eprintln!("mintcam: {error}");
                }
            },
            Err(mpsc::TryRecvError::Disconnected) => break Ok(()),
            Err(mpsc::TryRecvError::Empty) => (),
        }
        if let Some(message) = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(if desktop_preview { 16 } else { 50 }),
            &[gst::MessageType::Error, gst::MessageType::Eos],
        ) {
            match message.view() {
                gst::MessageView::Error(error) => {
                    let detail = error.debug().unwrap_or_default();
                    break Err(format!("{} {detail}", error.error()));
                }
                gst::MessageView::Eos(_) if usb_fd.is_some() => {
                    break Err("The phone video stream ended.".into());
                }
                gst::MessageView::Eos(_) => break Ok(()),
                _ => (),
            }
        }
    };
    #[cfg(feature = "recording-tests")]
    if let Some(recorder) = recorder.as_ref() {
        recorder.stop();
    }
    if let Some(input) = reader.as_mut() {
        let _ = input.stop();
    }
    if result.is_ok() && usb_fd.is_none() {
        status(preview, "Draining webcam output.");
        if let Some(gate) = &preview_gate {
            gate.set_property("drop", false);
        }
        let eos = phone_input.as_ref().map_or_else(
            || pipeline.send_event(gst::event::Eos::new()),
            |source| {
                source
                    .emit_by_name::<gst::FlowReturn>("end-of-stream", &[])
                    .into_result()
                    .is_ok()
            },
        );
        if eos {
            let _ = bus.timed_pop_filtered(
                gst::ClockTime::from_seconds(2),
                &[gst::MessageType::Eos, gst::MessageType::Error],
            );
        }
    }
    status(preview, "Closing webcam devices.");
    let stop = pipeline.set_state(gst::State::Null);
    if stop.is_ok() {
        status(preview, "Webcam stopped.");
    }
    #[cfg(feature = "recording-tests")]
    if let Some(worker) = recording {
        record_result(worker, preview);
    }
    result.and_then(|()| {
        stop.map(|_| ())
            .map_err(|_| "Failed to stop the webcam.".into())
    })
}

#[cfg(feature = "recording-tests")]
fn record_result(worker: thread::JoinHandle<Result<std::path::PathBuf, String>>, preview: bool) {
    match worker.join() {
        Ok(Ok(path)) => status(
            preview,
            format!("Processed recording completed: {}", path.display()),
        ),
        Ok(Err(error)) => eprintln!("mintcam: {error}"),
        Err(_) => eprintln!("mintcam: Recording worker stopped unexpectedly."),
    }
}

fn status(preview: bool, message: impl std::fmt::Display) {
    if preview {
        eprintln!("{message}");
    } else {
        println!("{message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "studio")]
    #[test]
    fn decodes_live_annex_b_from_a_socket_through_the_desktop_pipeline() {
        use crate::studio::Event;
        use std::os::fd::AsFd;
        use std::os::unix::net::UnixStream;

        gst::init().unwrap();
        let (stream, source) = UnixStream::pair().unwrap();
        let generator = gst::parse::launch(&format!(
            "videotestsrc is-live=true num-buffers=180 ! video/x-raw,format=I420,width=1280,height=720,framerate=30/1 \
             ! x264enc tune=zerolatency speed-preset=ultrafast ! video/x-h264,stream-format=byte-stream \
             ! fdsink sync=false fd={}",
            source.as_raw_fd()
        ))
        .unwrap();
        let (commands, requests) = mpsc::sync_channel(4);
        let (events, state) = mpsc::sync_channel(4);
        let latest = Mutex::new(None);
        let preview_enabled = AtomicBool::new(true);
        let received_video = AtomicBool::new(false);
        generator.set_state(gst::State::Playing).unwrap();
        thread::scope(|scope| {
            let preview_enabled = &preview_enabled;
            let latest_slot = &latest;
            let received_video = &received_video;
            let run = scope.spawn(move || {
                run_pipeline(
                    true,
                    false,
                    Some(DesktopPipeline {
                        video: Some(stream.as_fd()),
                        size: [1280, 720],
                        output: None,
                        requests: &requests,
                        events: &events,
                        latest: latest_slot,
                        preview_enabled,
                        received_video,
                    }),
                    #[cfg(feature = "recording-tests")]
                    None,
                )
            });
            let ready = state.recv_timeout(Duration::from_secs(5));
            let frame_size = latest.lock().unwrap().as_ref().map(Vec::len);
            let _ = commands.send("quit".into());
            let result = run.join().unwrap();
            generator.set_state(gst::State::Null).unwrap();
            assert_eq!(result, Ok(()));
            assert!(matches!(ready, Ok(Event::Ready([1280, 720]))));
            assert_eq!(
                frame_size,
                Some((PREVIEW_WIDTH * PREVIEW_HEIGHT * 4) as usize)
            );
        });
    }

    #[test]
    fn loopback_reader_queues_complete_frames_and_rejects_short_reads() {
        gst::init().unwrap();
        let appsrc = gst::ElementFactory::make("appsrc")
            .property("is-live", true)
            .build()
            .unwrap();
        appsrc.set_state(gst::State::Paused).unwrap();
        let source = io::Cursor::new([1, 2, 3, 4, 5, 6, 7]);
        let error = read_loopback(source, &appsrc, 4, &AtomicBool::new(true)).unwrap_err();
        let queued_bytes = appsrc.property::<u64>("current-level-bytes");
        appsrc.set_state(gst::State::Null).unwrap();
        assert_eq!(queued_bytes, 4);
        assert_eq!(
            error,
            "Phone delivered 3 bytes, expected 4 for one I420 frame."
        );
    }

    #[test]
    fn pads_only_the_writer_copy_without_changing_the_recording_buffer() {
        gst::init().unwrap();
        let packed = gst::Buffer::from_slice(vec![1; YUY2_FRAME_BYTES]);
        let mut output = packed.clone();
        let padding = loopback_padding();
        pad_loopback_frame(&mut output, &padding);
        assert_eq!(packed.size(), YUY2_FRAME_BYTES);
        assert_eq!(output.size(), 4_149_248);
        let map = output.map_readable().unwrap();
        assert!(map.as_slice()[YUY2_FRAME_BYTES..]
            .iter()
            .all(|byte| *byte == 0));
    }
}
