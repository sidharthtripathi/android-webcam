use gst::prelude::*;
use gstreamer as gst;
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const QUEUE_FRAMES: usize = 4;

#[derive(Clone)]
pub enum AudioInput {
    Monitor(String),
    TestTone,
}

struct Input {
    frames: mpsc::SyncSender<gst::Buffer>,
    overflow: Arc<AtomicBool>,
}

#[derive(Default, Clone)]
pub struct Recorder {
    input: Arc<Mutex<Option<Input>>>,
}

impl Recorder {
    pub fn push(&self, frame: &gst::BufferRef) {
        if let Some(input) = self.input.lock().expect("recording input").as_ref() {
            if let Err(mpsc::TrySendError::Full(_)) = input.frames.try_send(frame.to_owned()) {
                input.overflow.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn stop(&self) {
        self.input.lock().expect("recording input").take();
    }

    pub fn start(
        &self,
        parent: &Path,
        caps: gst::Caps,
        audio: Option<AudioInput>,
    ) -> Result<JoinHandle<Result<PathBuf, String>>, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let directory = parent.join(format!("mintcam-processed-{}-{stamp}", std::process::id()));
        DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .map_err(|error| format!("Cannot create recording directory: {error}"))?;
        let (frames, receiver) = mpsc::sync_channel(QUEUE_FRAMES);
        let overflow = Arc::new(AtomicBool::new(false));
        let check_overflow = Arc::clone(&overflow);
        let worker = thread::Builder::new()
            .name("mintcam-recording".into())
            .spawn(move || {
                save(
                    &directory,
                    &caps,
                    &receiver,
                    &check_overflow,
                    audio.as_ref(),
                )
                .map_err(|error| {
                    format!(
                        "{error} Inspect the private recording directory {}.",
                        directory.display()
                    )
                })
            })
            .map_err(|error| error.to_string())?;
        *self.input.lock().expect("recording input") = Some(Input { frames, overflow });
        Ok(worker)
    }
}

fn save(
    directory: &Path,
    caps: &gst::Caps,
    frames: &mpsc::Receiver<gst::Buffer>,
    overflow: &AtomicBool,
    audio: Option<&AudioInput>,
) -> Result<PathBuf, String> {
    let partial = directory.join("processed.mkv.partial");
    let output = directory.join("processed.mkv");
    let audio_branch = match audio {
        Some(AudioInput::Monitor(_)) => "pulsesrc name=audio provide-clock=false",
        Some(AudioInput::TestTone) => "audiotestsrc name=audio is-live=true",
        None => "",
    };
    let mut description = String::from(
        "appsrc name=input format=time is-live=true block=false max-buffers=4          ! videoconvert ! video/x-raw,format=I420          ! x264enc speed-preset=ultrafast tune=zerolatency          ! h264parse ! matroskamux name=mux ! filesink name=file sync=false",
    );
    if audio.is_some() {
        description.push(' ');
        description.push_str(audio_branch);
        description.push_str(
            " ! audioconvert ! audioresample ! audio/x-raw,rate=48000              ! queue max-size-time=200000000 max-size-bytes=0 max-size-buffers=0              ! opusenc ! mux.",
        );
    }
    let pipeline = gst::parse::launch(&description)
        .map_err(|error| error.to_string())?
        .downcast::<gst::Pipeline>()
        .map_err(|_| "Expected recording pipeline.")?;
    let input = pipeline.by_name("input").ok_or("Missing appsrc.")?;
    let file = pipeline.by_name("file").ok_or("Missing filesink.")?;
    let bus = pipeline.bus().ok_or("Missing recording bus.")?;
    file.set_property(
        "location",
        partial.to_str().ok_or("Use a UTF-8 recording path.")?,
    );
    input.set_property("caps", caps);
    let audio_element = pipeline.by_name("audio");
    if let Some(AudioInput::Monitor(device)) = audio {
        audio_element
            .as_ref()
            .ok_or("Missing the microphone source.")?
            .set_property("device", device.as_str());
    }
    let result = pipeline
        .set_state(gst::State::Playing)
        .map_err(|_| "Cannot start the recording pipeline.".into())
        .and_then(|_| feed(&input, audio_element.as_ref(), &bus, frames, overflow));
    let _ = pipeline.set_state(gst::State::Null);
    result?;
    fs::rename(&partial, &output).map_err(|error| format!("Cannot finalize recording: {error}"))?;
    Ok(output)
}

fn feed(
    input: &gst::Element,
    audio: Option<&gst::Element>,
    bus: &gst::Bus,
    frames: &mpsc::Receiver<gst::Buffer>,
    overflow: &AtomicBool,
) -> Result<(), String> {
    let mut first_pts = None;
    loop {
        if overflow.load(Ordering::Relaxed) {
            return Err("Recording could not keep up with the webcam.".into());
        }
        if let Some(message) = bus.pop_filtered(&[gst::MessageType::Error]) {
            if let gst::MessageView::Error(error) = message.view() {
                return Err(error.error().to_string());
            }
        }
        let mut frame = match frames.recv_timeout(Duration::from_millis(100)) {
            Ok(frame) => frame,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let pts = frame.pts().ok_or("Processed frame had no timestamp.")?;
        let start = *first_pts.get_or_insert(pts);
        let timestamp = pts
            .checked_sub(start)
            .ok_or("Processed timestamps moved backwards.")?;
        frame.make_mut().set_pts(timestamp);
        if input.property::<u64>("current-level-buffers") >= QUEUE_FRAMES as u64 {
            return Err("The recording encoder could not keep up.".into());
        }
        let result = input.emit_by_name::<gst::FlowReturn>("push-buffer", &[&frame]);
        result.into_result().map_err(|error| error.to_string())?;
    }
    first_pts.ok_or("Recording stopped before a frame arrived.")?;
    let eos = input.emit_by_name::<gst::FlowReturn>("end-of-stream", &[]);
    eos.into_result().map_err(|error| error.to_string())?;
    if audio.is_some_and(|source| !source.send_event(gst::event::Eos::new())) {
        return Err("Could not finalize the recording audio stream.".into());
    }
    let message = bus
        .timed_pop_filtered(
            gst::ClockTime::from_seconds(8),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        )
        .ok_or("Timed out finalizing the recording.")?;
    match message.view() {
        gst::MessageView::Error(error) => Err(error.error().to_string()),
        _ => Ok(()),
    }
}
