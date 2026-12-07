use crate::capture::Capture;
use crate::webcam::{self, DesktopPipeline};
use std::fs;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::thread;

pub use crate::webcam::{PREVIEW_HEIGHT, PREVIEW_WIDTH};

pub struct Options {
    pub project: PathBuf,
    pub camera: String,
    pub synthetic: bool,
    pub preview: bool,
    pub wifi: Option<crate::wifi::Target>,
}

pub enum Event {
    Ready([i32; 2]),
    Status(String),
    Ended(Result<(), String>),
}

pub struct Session {
    pub commands: mpsc::SyncSender<String>,
    pub events: mpsc::Receiver<Event>,
    pub frame: Arc<Mutex<Option<Vec<u8>>>>,
    pub preview: Arc<AtomicBool>,
}

pub fn start(options: Options) -> Session {
    let (commands, requests) = mpsc::sync_channel(12);
    let (events, messages) = mpsc::sync_channel(32);
    let frame = Arc::new(Mutex::new(None));
    let latest = Arc::clone(&frame);
    let preview = Arc::new(AtomicBool::new(options.preview));
    let preview_worker = Arc::clone(&preview);
    thread::spawn(move || {
        let received_video = AtomicBool::new(false);
        let desktop = DesktopPipeline {
            video: None,
            size: [640, 360],
            output: None,
            requests: &requests,
            events: &events,
            latest: &latest,
            preview_enabled: &preview_worker,
            received_video: &received_video,
        };
        let result = if options.synthetic {
            webcam::run_desktop(desktop)
        } else {
            let result = run_camera(&options, desktop);
            if let Err(error) = &result {
                let evidence = options.project.join("evidence");
                let directory = if evidence.is_dir() {
                    evidence
                } else {
                    gtk4::glib::user_cache_dir().join("mintcam")
                };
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
    }
}

fn run_camera(options: &Options, desktop: DesktopPipeline<'_>) -> Result<(), String> {
    let output = webcam::desktop_output()?;
    let first = DesktopPipeline {
        size: [1920, 1080],
        output: Some(output),
        ..desktop
    };
    let (capture, listener) = Capture::start(
        &options.project,
        &options.camera,
        first.size,
        options.wifi.as_ref(),
    )?;
    let first_error = match run_capture(capture, listener, first) {
        Ok(()) => return Ok(()),
        Err(error) if desktop.received_video.load(Ordering::Relaxed) => return Err(error),
        Err(error) => error,
    };
    match desktop.requests.try_recv() {
        Ok(command) if command == "quit" => return Ok(()),
        Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
        _ => (),
    }
    let _ = desktop.events.try_send(Event::Status(
        "The phone did not start at 1080p. Trying 720p…".into(),
    ));
    let fallback = DesktopPipeline {
        size: [1280, 720],
        ..first
    };
    let result = Capture::start(
        &options.project,
        &options.camera,
        fallback.size,
        options.wifi.as_ref(),
    )
    .and_then(|(capture, listener)| run_capture(capture, listener, fallback));
    result.map_err(|error| {
        format!("1080p startup failed: {first_error}\n720p startup failed: {error}")
    })
}

fn run_capture(
    mut capture: Capture,
    listener: std::net::TcpListener,
    desktop: DesktopPipeline<'_>,
) -> Result<(), String> {
    let result = match capture.accept(&listener, desktop.requests) {
        Ok(Some(stream)) => {
            drop(listener);
            webcam::run_desktop(DesktopPipeline {
                video: Some(stream.as_fd()),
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
            project: PathBuf::new(),
            camera: String::new(),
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
        session.commands.send("quit".into()).unwrap();
        assert!(matches!(
            session.events.recv_timeout(Duration::from_secs(7)),
            Ok(Event::Ended(Ok(())))
        ));
    }
}
