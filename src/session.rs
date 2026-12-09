use crate::adb::wifi;
use crate::capture::{CameraFacing, Capture};
use crate::media::framing::Update;
use crate::media::{self, Device, Pipeline, RunError, Source};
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
    pub device_failed: Arc<AtomicBool>,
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
    let device_failed = Arc::new(AtomicBool::new(false));
    let failed_device = Arc::clone(&device_failed);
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
            media::run(desktop).map_err(RunError::into_message)
        } else {
            let result = run_camera(&options, desktop, &failed_device);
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
        device_failed,
        stop_requested,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum AttemptError {
    Retryable(String),
    Fatal(String),
}

impl AttemptError {
    fn into_message(self) -> String {
        match self {
            Self::Retryable(message) | Self::Fatal(message) => message,
        }
    }
}

fn run_with_fallback<F>(
    stop_requested: &AtomicBool,
    on_retry: impl FnOnce(),
    mut attempt: F,
) -> Result<(), String>
where
    F: FnMut([i32; 2]) -> Result<(), AttemptError>,
{
    let first_error = match attempt([1920, 1080]) {
        Ok(()) => return Ok(()),
        Err(AttemptError::Fatal(error)) => return Err(error),
        Err(AttemptError::Retryable(error)) => error,
    };
    if stop_requested.load(Ordering::Relaxed) {
        return Ok(());
    }
    on_retry();
    attempt([1280, 720]).map_err(|error| {
        format!(
            "1080p startup failed: {first_error}\n720p startup failed: {}",
            error.into_message()
        )
    })
}

fn run_camera(
    options: &Options,
    desktop: Pipeline<'_>,
    device_failed: &AtomicBool,
) -> Result<(), String> {
    let output = Device::find().map_err(|error| {
        device_failed.store(true, Ordering::Relaxed);
        error
    })?;
    run_with_fallback(
        desktop.stop_requested,
        || {
            let _ = desktop.events.try_send(Event::Status(
                "The phone did not start at 1080p. Trying 720p…".into(),
            ));
        },
        |size| {
            let attempt = Pipeline {
                size,
                output: Some(output),
                ..desktop
            };
            let (capture, listener) = Capture::start(options.camera, size, options.wifi.as_ref())
                .map_err(AttemptError::Fatal)?;
            run_capture(capture, listener, attempt, device_failed)
        },
    )
}

fn run_capture(
    mut capture: Capture,
    listener: std::net::TcpListener,
    desktop: Pipeline<'_>,
    device_failed: &AtomicBool,
) -> Result<(), AttemptError> {
    let (retryable, message) = match capture.accept(&listener, desktop.stop_requested) {
        Ok(Some(stream)) => {
            drop(listener);
            match media::run(Pipeline {
                source: Source::Phone(stream.as_fd()),
                ..desktop
            }) {
                Ok(()) => return capture.finish(Ok(())).map_err(AttemptError::Fatal),
                Err(RunError::PhoneStartup(error)) => (true, error),
                Err(RunError::Device(error)) => {
                    device_failed.store(true, Ordering::Relaxed);
                    (false, error)
                }
                Err(RunError::Other(error)) => (false, error),
            }
        }
        Ok(None) => return capture.finish(Ok(())).map_err(AttemptError::Fatal),
        Err(error) => (true, error),
    };
    let error = capture.finish(Err(message)).unwrap_err();
    if retryable && !desktop.received_video.load(Ordering::Relaxed) {
        Err(AttemptError::Retryable(error))
    } else {
        Err(AttemptError::Fatal(error))
    }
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

    #[test]
    fn fatal_startup_error_skips_720p_fallback() {
        let stop = AtomicBool::new(false);
        let mut sizes = Vec::new();
        let mut notified = false;
        let result = run_with_fallback(
            &stop,
            || notified = true,
            |size| {
                sizes.push(size);
                Err(AttemptError::Fatal("missing gstreamer element".into()))
            },
        );
        assert_eq!(sizes, vec![[1920, 1080]]);
        assert!(!notified);
        assert_eq!(result, Err("missing gstreamer element".into()));
    }

    #[test]
    fn phone_startup_error_retries_at_720p() {
        let stop = AtomicBool::new(false);
        let mut sizes = Vec::new();
        let mut notified = false;
        let result = run_with_fallback(
            &stop,
            || notified = true,
            |size| {
                sizes.push(size);
                if size == [1920, 1080] {
                    Err(AttemptError::Retryable("1080p rejected".into()))
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(sizes, vec![[1920, 1080], [1280, 720]]);
        assert!(notified);
        assert_eq!(result, Ok(()));
    }
}
