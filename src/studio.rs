use crate::usb::Capture;
use crate::webcam::{self, DesktopPipeline};
use std::fs;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, mpsc, Arc, Mutex};
use std::thread;

pub use crate::webcam::{PREVIEW_HEIGHT, PREVIEW_WIDTH};

pub struct Options {
    pub project: PathBuf,
    pub camera: String,
    pub synthetic: bool,
    pub preview: bool,
}

pub enum Event {
    Ready,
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
        let desktop = DesktopPipeline {
            video: None,
            requests: &requests,
            events: &events,
            latest: &latest,
            preview_enabled: &preview_worker,
        };
        let result = if options.synthetic {
            webcam::run_desktop(desktop)
        } else {
            let result = run_usb(&options, desktop);
            if let Err(error) = &result {
                let _ = fs::write(
                    options.project.join("evidence/studio-webcam-error.txt"),
                    error,
                );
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

fn run_usb(options: &Options, desktop: DesktopPipeline<'_>) -> Result<(), String> {
    webcam::check_output()?;
    let (mut capture, listener) = Capture::start(&options.project, &options.camera)?;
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
    use std::sync::atomic::Ordering;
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
        });
        assert!(matches!(
            session.events.recv_timeout(Duration::from_secs(7)),
            Ok(Event::Ready)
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
