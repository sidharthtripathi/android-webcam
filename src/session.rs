use crate::adb::wifi;
use crate::capture::{CameraFacing, Capture};
use crate::media::framing::Update;
use crate::media::{self, Device, Pipeline, Source};
use std::fs;
use std::os::fd::AsFd;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::thread;

pub use crate::media::{PREVIEW_HEIGHT, PREVIEW_WIDTH};

pub struct Options {
    pub camera: CameraFacing,
    pub synthetic: bool,
    pub preview: bool,
    pub wifi: Option<wifi::Target>,
}

pub enum Event {
    Ready([i32; 2]),
    Status(String),
    Ended(Result<(), String>),
}

pub struct Session {
    pub commands: mpsc::SyncSender<Update>,
    pub events: mpsc::Receiver<Event>,
    pub frame: Arc<Mutex<Option<Vec<u8>>>>,
    pub preview: Arc<AtomicBool>,
    stop_requested: Arc<AtomicBool>,
}

impl Session {
    pub fn stop(&self) {
        self.stop_requested.store(true, Ordering::Relaxed);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn start(options: Options) -> Session {
    let (commands, requests) = mpsc::sync_channel(12);
    let (events, messages) = mpsc::sync_channel(32);
    let frame = Arc::new(Mutex::new(None));
    let latest = Arc::clone(&frame);
    let preview = Arc::new(AtomicBool::new(options.preview));
    let preview_worker = Arc::clone(&preview);
    let stop_requested = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&stop_requested);
    thread::spawn(move || {
        let received_video = AtomicBool::new(false);
        let desktop = Pipeline {
            source: Source::Pattern,
            size: [640, 360],
            output: None,
            requests: &requests,
            stop_requested: &stop,
            events: &events,
            latest: &latest,
            preview_enabled: &preview_worker,
            received_video: &received_video,
        };
        let result = if options.synthetic {
            media::run(desktop)
        } else {
            let result = run_camera(&options, desktop);
            if let Err(error) = &result {
                let directory = gtk4::glib::user_cache_dir().join("mintcam");
                let _ = fs::create_dir_all(&directory)
                    .and_then(|()| fs::write(directory.join("studio-webcam-error.txt"), error));
            }
            result
        };
        let _ = events.send(Event::Ended(result));
    });
    Session {
        commands,
        events: messages,
        frame,
        preview,
        stop_requested,
    }
}

fn run_camera(options: &Options, desktop: Pipeline<'_>) -> Result<(), String> {
    let output = Device::find()?;
    let first = Pipeline {
        size: [1920, 1080],
        output: Some(output),
        ..desktop
    };
    let (capture, listener) = Capture::start(options.camera, first.size, options.wifi.as_ref())?;
    let first_error = match run_capture(capture, listener, first) {
        Ok(()) => return Ok(()),
        Err(error) if desktop.received_video.load(Ordering::Relaxed) => return Err(error),
        Err(error) => error,
    };
    if desktop.stop_requested.load(Ordering::Relaxed) {
        return Ok(());
    }
    let _ = desktop.events.try_send(Event::Status(
        "The phone did not start at 1080p. Trying 720p…".into(),
    ));
    let fallback = Pipeline {
        size: [1280, 720],
        ..first
    };
    let result = Capture::start(options.camera, fallback.size, options.wifi.as_ref())
        .and_then(|(capture, listener)| run_capture(capture, listener, fallback));
    result.map_err(|error| {
        format!("1080p startup failed: {first_error}\n720p startup failed: {error}")
    })
}

fn run_capture(
    mut capture: Capture,
    listener: std::net::TcpListener,
    desktop: Pipeline<'_>,
) -> Result<(), String> {
    let result = match capture.accept(&listener, desktop.stop_requested) {
        Ok(Some(stream)) => {
            drop(listener);
            media::run(Pipeline {
                source: Source::Phone(stream.as_fd()),
                ..desktop
            })
        }
        Ok(None) => Ok(()),
        Err(error) => Err(error),
    };
    capture.finish(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for_frame(session: &Session) -> Vec<u8> {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Some(frame) = session.frame.lock().unwrap().take() {
                return frame;
            }
            thread::sleep(Duration::from_millis(15));
        }
        panic!("No synthetic webcam frame arrived");
    }

    #[test]
    fn synthetic_preview_can_start_hidden_resume_and_stop() {
        let session = start(Options {
            camera: CameraFacing::Rear,
            synthetic: true,
            preview: false,
            wifi: None,
        });
        assert!(matches!(
            session.events.recv_timeout(Duration::from_secs(7)),
            Ok(Event::Ready([640, 360]))
        ));
        assert!(session.frame.lock().unwrap().is_none());

        session.preview.store(true, Ordering::Relaxed);
        let frame = wait_for_frame(&session);
        assert_eq!(frame.len(), (PREVIEW_WIDTH * PREVIEW_HEIGHT * 4) as usize);

        session.preview.store(false, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(120));
        session.frame.lock().unwrap().take();
        thread::sleep(Duration::from_millis(120));
        assert!(session.frame.lock().unwrap().is_none());

        session.preview.store(true, Ordering::Relaxed);
        wait_for_frame(&session);
        session.stop();
        assert!(matches!(
            session.events.recv_timeout(Duration::from_secs(7)),
            Ok(Event::Ended(Ok(())))
        ));
    }
}
