pub mod framing;
mod v4l2;

use crate::session::Event;
use framing::{Framing, Profile, Update};
use gst::prelude::*;
use gstreamer as gst;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

pub use v4l2::Device;

pub const PREVIEW_WIDTH: i32 = 640;
pub const PREVIEW_HEIGHT: i32 = 360;
const OUTPUT_CAPS: &str =
    "video/x-raw,format=YUY2,width=1920,height=1080,framerate=30/1,pixel-aspect-ratio=1/1";
const START_TIMEOUT: Duration = Duration::from_secs(8);
const FRAME_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    PhoneStartup(String),
    Device(String),
    Other(String),
}

impl RunError {
    pub fn into_message(self) -> String {
        match self {
            Self::PhoneStartup(message) | Self::Device(message) | Self::Other(message) => message,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Source<'a> {
    Pattern,
    Phone(BorrowedFd<'a>),
}

#[derive(Clone, Copy)]
pub struct Pipeline<'a> {
    pub source: Source<'a>,
    pub size: [i32; 2],
    pub output: Option<Device>,
    pub requests: &'a mpsc::Receiver<Update>,
    pub stop_requested: &'a AtomicBool,
    pub events: &'a mpsc::SyncSender<Event>,
    pub latest: &'a Mutex<Option<Vec<u8>>>,
    pub preview_enabled: &'a AtomicBool,
    pub received_video: &'a AtomicBool,
}

struct Preview {
    gate: gst::Element,
    sink: gst::Element,
    started: Instant,
    got_frame: bool,
    ready: bool,
    enabled: bool,
}

impl Preview {
    fn update(&mut self, session: &Pipeline<'_>) -> Result<(), RunError> {
        let wanted = session.preview_enabled.load(Ordering::Relaxed);
        if self.ready && wanted != self.enabled {
            self.gate.set_property("drop", !wanted);
            self.enabled = wanted;
        }
        if let Some(sample) = self
            .sink
            .emit_by_name::<Option<gst::Sample>>("try-pull-sample", &[&0u64])
        {
            if let Some(frame) = sample
                .buffer()
                .and_then(|buffer| buffer.map_readable().ok())
            {
                if frame.size() == (PREVIEW_WIDTH * PREVIEW_HEIGHT * 4) as usize {
                    self.got_frame = true;
                    if wanted {
                        *session.latest.lock().expect("preview slot") =
                            Some(frame.as_slice().to_vec());
                    }
                }
            }
        }
        if !self.ready {
            if self.got_frame && session.output.map_or(true, Device::active) {
                self.ready = true;
                let _ = session.events.try_send(Event::Ready(session.size));
            } else if self.started.elapsed() > START_TIMEOUT + Duration::from_secs(1) {
                let message =
                    "The webcam did not become active. Check the MintCam Webcam device.".into();
                return Err(if session.output.is_some() {
                    RunError::Device(message)
                } else {
                    RunError::Other(message)
                });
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

fn classify_bus_error(
    src_name: Option<&str>,
    message: &str,
    detail: &str,
    from_phone: bool,
    received_video: bool,
) -> RunError {
    let text = if detail.is_empty() {
        message.to_owned()
    } else {
        format!("{message} {detail}")
    };
    match src_name {
        Some("output") => RunError::Device(text),
        Some("phone_source" | "phone_parser" | "phone_decoder")
            if from_phone && !received_video =>
        {
            RunError::PhoneStartup(text)
        }
        _ => RunError::Other(text),
    }
}

pub fn run(session: Pipeline<'_>) -> Result<(), RunError> {
    gst::init().map_err(|error| RunError::Other(error.to_string()))?;
    let [width, height] = session.size;
    let source = match session.source {
        Source::Pattern => "videotestsrc pattern=smpte100 is-live=true".to_owned(),
        Source::Phone(fd) => format!(
            "fdsrc name=phone_source fd={} ! h264parse name=phone_parser ! avdec_h264 name=phone_decoder max-threads=1 ! videoconvert",
            fd.as_raw_fd()
        ),
    };
    let (sink, mut writer) = match session.output {
        Some(device) => device.sink().map_err(RunError::Device)?,
        None => ("fakesink name=output sync=false".into(), None),
    };
    let pipeline = gst::parse::launch(&format!(
        "{source} ! video/x-raw,format=I420,width={width},height={height} \
         ! queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 leaky=downstream \
         ! videocrop name=crop ! videoflip name=rotation ! videoflip name=flip \
         ! videocrop name=fill ! videoscale add-borders=true ! videoconvert ! videorate \
         ! {OUTPUT_CAPS} ! tee name=processed \
         processed. ! queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 leaky=downstream ! {sink} \
         processed. ! queue max-size-buffers=1 max-size-bytes=0 max-size-time=0 leaky=downstream \
         ! valve name=preview_gate drop-mode=forward-sticky-events \
         ! videoscale ! videoconvert ! video/x-raw,format=RGBA,width={PREVIEW_WIDTH},height={PREVIEW_HEIGHT} \
         ! appsink name=preview drop=true max-buffers=1 wait-on-eos=false sync=false async=false"
    ))
    .map_err(|error| RunError::Other(error.to_string()))?
    .downcast::<gst::Pipeline>()
    .map_err(|_| RunError::Other("Expected a GStreamer pipeline.".into()))?;
    let element = |name| {
        pipeline
            .by_name(name)
            .ok_or_else(|| RunError::Other("Missing webcam pipeline element.".into()))
    };
    let crop = element("crop")?;
    let rotation = element("rotation")?;
    let flip = element("flip")?;
    let fill = element("fill")?;
    let input = crop
        .static_pad("sink")
        .ok_or_else(|| RunError::Other("Missing crop sink pad.".into()))?;
    if writer.is_some() {
        v4l2::Writer::pad_frames(&element("output")?).map_err(RunError::Device)?;
    }
    let mut preview = Preview {
        gate: element("preview_gate")?,
        sink: element("preview")?,
        started: Instant::now(),
        got_frame: false,
        ready: false,
        enabled: true,
    };
    let bus = pipeline
        .bus()
        .ok_or_else(|| RunError::Other("Missing GStreamer message bus.".into()))?;
    let mut profile = Profile::new(session.size);
    let pending = Arc::new(Mutex::new(None::<Framing>));
    let frame_update = Arc::clone(&pending);
    let started = Instant::now();
    let last_frame_ms = Arc::new(AtomicU64::new(0));
    let observed_frame = Arc::clone(&last_frame_ms);
    let from_phone = matches!(session.source, Source::Phone(_));
    input
        .add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            let arrived = started.elapsed();
            observed_frame.store(arrived.as_millis() as u64 + 1, Ordering::Relaxed);
            // Socket reads need not align with frames, so timestamp after decoding.
            if from_phone {
                if let Some(frame) = info.buffer_mut() {
                    let frame = frame.make_mut();
                    frame.set_pts(gst::ClockTime::from_nseconds(arrived.as_nanos() as u64));
                    frame.set_dts(gst::ClockTime::NONE);
                }
            }
            if let Some(settings) = frame_update.lock().expect("framing state").take() {
                set_margins(&crop, settings.crop);
                rotation.set_property_from_str("video-direction", settings.rotation);
                flip.set_property_from_str("video-direction", settings.flip);
                set_margins(&fill, settings.fill);
            }
            gst::PadProbeReturn::Ok
        })
        .ok_or_else(|| RunError::Other("Failed to install the framing update probe.".into()))?;

    let result = (|| {
        if pipeline.set_state(gst::State::Playing).is_err() {
            if let Some(message) = bus.pop_filtered(&[gst::MessageType::Error]) {
                if let gst::MessageView::Error(error) = message.view() {
                    return Err(classify_bus_error(
                        error.src().map(|src| src.name().to_string()).as_deref(),
                        &error.error().to_string(),
                        &error.debug().unwrap_or_default(),
                        from_phone,
                        session.received_video.load(Ordering::Relaxed),
                    ));
                }
            }
            return Err(RunError::Other(
                "Failed to start the webcam pipeline.".into(),
            ));
        }
        loop {
            if session.stop_requested.load(Ordering::Relaxed) {
                break Ok(());
            }
            let last_frame = last_frame_ms.load(Ordering::Relaxed);
            if last_frame != 0 {
                session.received_video.store(true, Ordering::Relaxed);
            }
            match session.requests.try_recv() {
                Err(mpsc::TryRecvError::Disconnected) => break Ok(()),
                Ok(update) => match profile.update(update) {
                    Ok(framing) => *pending.lock().expect("framing state") = Some(framing),
                    Err(error) => {
                        let _ = session.events.try_send(Event::Status(error.into()));
                    }
                },
                Err(mpsc::TryRecvError::Empty) => (),
            }

            preview.update(&session)?;
            if let Some(writer) = &mut writer {
                writer.check().map_err(RunError::Device)?;
            }
            let elapsed = started.elapsed();
            if last_frame == 0 && elapsed > START_TIMEOUT {
                let message = "No frames arrived from the source in eight seconds.".to_owned();
                break Err(if from_phone {
                    RunError::PhoneStartup(message)
                } else {
                    RunError::Other(message)
                });
            }
            if last_frame != 0
                && elapsed.saturating_sub(Duration::from_millis(last_frame)) > FRAME_TIMEOUT
            {
                break Err(RunError::Other(
                    "The source stopped delivering video.".into(),
                ));
            }
            if let Some(message) = bus.timed_pop_filtered(
                gst::ClockTime::from_mseconds(16),
                &[gst::MessageType::Error, gst::MessageType::Eos],
            ) {
                match message.view() {
                    gst::MessageView::Error(error) => {
                        break Err(classify_bus_error(
                            error.src().map(|src| src.name().to_string()).as_deref(),
                            &error.error().to_string(),
                            &error.debug().unwrap_or_default(),
                            from_phone,
                            session.received_video.load(Ordering::Relaxed),
                        ));
                    }
                    gst::MessageView::Eos(_) if from_phone => {
                        let message = "The phone video stream ended.".to_owned();
                        break Err(if !session.received_video.load(Ordering::Relaxed) {
                            RunError::PhoneStartup(message)
                        } else {
                            RunError::Other(message)
                        });
                    }
                    gst::MessageView::Eos(_) => break Ok(()),
                    _ => (),
                }
            }
        }
    })();
    let stopped = pipeline.set_state(gst::State::Null);
    result.and_then(|()| {
        stopped
            .map(|_| ())
            .map_err(|_| RunError::Other("Failed to stop the webcam.".into()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::thread;

    #[test]
    fn decodes_live_annex_b_from_a_socket() {
        gst::init().unwrap();
        let (stream, source) = UnixStream::pair().unwrap();
        let generator = gst::parse::launch(&format!(
            "videotestsrc is-live=true num-buffers=180 ! video/x-raw,format=I420,width=1280,height=720,framerate=30/1 \
             ! x264enc tune=zerolatency speed-preset=ultrafast ! video/x-h264,stream-format=byte-stream \
             ! fdsink sync=false fd={}",
            source.as_raw_fd()
        ))
        .unwrap();
        let (_commands, requests) = mpsc::sync_channel(4);
        let (events, state) = mpsc::sync_channel(4);
        let latest = Mutex::new(None);
        let preview_enabled = AtomicBool::new(true);
        let received_video = AtomicBool::new(false);
        let stop_requested = AtomicBool::new(false);
        generator.set_state(gst::State::Playing).unwrap();
        thread::scope(|scope| {
            let latest_slot = &latest;
            let enabled = &preview_enabled;
            let received = &received_video;
            let stop = &stop_requested;
            let running = scope.spawn(move || {
                run(Pipeline {
                    source: Source::Phone(stream.as_fd()),
                    size: [1280, 720],
                    output: None,
                    requests: &requests,
                    stop_requested: stop,
                    events: &events,
                    latest: latest_slot,
                    preview_enabled: enabled,
                    received_video: received,
                })
            });
            let ready = state.recv_timeout(Duration::from_secs(5));
            let frame_size = latest.lock().unwrap().as_ref().map(Vec::len);
            stop_requested.store(true, Ordering::Relaxed);
            let result = running.join().unwrap();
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
    fn classifies_output_and_phone_startup_bus_errors() {
        assert_eq!(
            classify_bus_error(Some("output"), "Device busy", "", true, false),
            RunError::Device("Device busy".into())
        );
        assert_eq!(
            classify_bus_error(Some("phone_decoder"), "Invalid stream", "", true, false),
            RunError::PhoneStartup("Invalid stream".into())
        );
        assert_eq!(
            classify_bus_error(Some("phone_decoder"), "Invalid stream", "", true, true),
            RunError::Other("Invalid stream".into())
        );
        assert_eq!(
            classify_bus_error(Some("videoconvert0"), "Caps error", "", true, false),
            RunError::Other("Caps error".into())
        );
    }
}
