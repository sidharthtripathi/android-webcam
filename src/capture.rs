use crate::adb::{self, wifi, ADB};
use crate::process;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const VERSION: &str = "5.0.1";
const SERVER_DIGEST: &str = "764eb6f79811d5211fe9df341120882ba9994c7a61b897d7bf3fb662e53bc536";

#[derive(Clone, Copy)]
pub enum CameraFacing {
    Rear,
    Front,
}

pub struct Capture {
    serial: String,
    remote: String,
    reverse: String,
    published: bool,
    child: Option<Child>,
    log: Vec<JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
}

impl Capture {
    pub fn start(
        camera: CameraFacing,
        size: [i32; 2],
        wifi: Option<&wifi::Target>,
    ) -> Result<(Self, TcpListener), String> {
        let camera = match camera {
            CameraFacing::Rear => "back",
            CameraFacing::Front => "front",
        };
        let server = server_path();
        let server = server.to_str().ok_or("Invalid scrcpy server path.")?;
        verify_server(server)?;
        let serial = if let Some(target) = wifi {
            wifi::connect(target)?
        } else {
            adb(
                &["-d", "get-serialno"],
                "Connect and authorize one USB phone",
            )?
            .trim()
            .to_owned()
        };
        let serial = serial.as_str();
        adb::selected(serial)?;

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|error| format!("Cannot bind MintCam's local video socket: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let mut random = [0; 4];
        File::open("/dev/urandom")
            .and_then(|mut device| device.read_exact(&mut random))
            .map_err(|error| format!("Cannot generate a scrcpy session ID: {error}"))?;
        let id = format!("{:08x}", u32::from_be_bytes(random) & 0x7fff_ffff);
        let mut capture = Self {
            serial: serial.into(),
            remote: format!("/data/local/tmp/mintcam-{id}.jar"),
            reverse: format!("localabstract:scrcpy_{id}"),
            published: false,
            child: None,
            log: Vec::new(),
            error: Arc::default(),
        };
        let [width, height] = size;
        let bitrate = if width >= 1920 { "16000000" } else { "8000000" };
        adb(
            &[
                "-s",
                serial,
                "reverse",
                "--no-rebind",
                &capture.reverse,
                &format!("tcp:{port}"),
            ],
            "Cannot create the phone video tunnel",
        )?;
        capture.published = true;
        adb(
            &["-s", serial, "push", server, &capture.remote],
            "Cannot send the server to the phone",
        )?;
        // ADB shell combines its arguments on Android. Every remote argument below
        // is fixed, generated as hex, or validated as one of the two camera IDs.
        let mut child = Command::new(ADB)
            .args([
                "-s",
                serial,
                "shell",
                "-T",
                "-n",
                &format!("CLASSPATH={}", capture.remote),
                "app_process",
                "/",
                "com.genymobile.scrcpy.Server",
                VERSION,
                &format!("scid={id}"),
                "log_level=info",
                "video_source=camera",
                &format!("camera_facing={camera}"),
                &format!("camera_size={width}x{height}"),
                "camera_fps=30",
                &format!("video_bit_rate={bitrate}"),
                "video_codec=h264",
                "audio=false",
                "control=false",
                "raw_stream=true",
                "cleanup=true",
                "power_on=false",
                "downsize_on_error=false",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Cannot start phone capture: {error}"))?;
        if let Some(stream) = child.stdout.take() {
            capture.drain(stream);
        }
        if let Some(stream) = child.stderr.take() {
            capture.drain(stream);
        }
        capture.child = Some(child);
        Ok((capture, listener))
    }

    pub fn accept(
        &mut self,
        listener: &TcpListener,
        stop_requested: &AtomicBool,
    ) -> Result<Option<TcpStream>, String> {
        let deadline = Instant::now() + Duration::from_secs(9);
        let child = self.child.as_mut().expect("running capture");
        loop {
            if stop_requested.load(Ordering::Relaxed) {
                return Ok(None);
            }
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                return Err(format!("Phone capture stopped during startup ({status})."));
            }
            match listener.accept() {
                Ok((stream, _)) => return Ok(Some(stream)),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
                Err(error) => return Err(format!("Cannot receive the phone stream: {error}")),
            }
            if Instant::now() >= deadline {
                return Err("The phone did not connect to MintCam's video socket.".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn finish(mut self, result: Result<(), String>) -> Result<(), String> {
        self.stop();
        result.map_err(
            |summary| match self.error.lock().expect("capture error").take() {
                Some(detail) => format!("{summary}\n{detail}"),
                None => summary,
            },
        )
    }

    fn drain(&mut self, input: impl Read + Send + 'static) {
        let error = Arc::clone(&self.error);
        let serial = self.serial.clone();
        self.log.push(thread::spawn(move || {
            for line in BufReader::new(input).lines().map_while(Result::ok) {
                if ["[server] ERROR:", "ERROR:", "adb:", "Exception"]
                    .iter()
                    .any(|prefix| line.starts_with(prefix))
                {
                    let line = line
                        .replace(&serial, "<redacted>")
                        .chars()
                        .take(300)
                        .collect();
                    error.lock().expect("capture error").get_or_insert(line);
                }
            }
        }));
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let deadline = Instant::now() + Duration::from_secs(2);
            while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(40));
            }
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        for handle in self.log.drain(..) {
            let _ = handle.join();
        }
        if self.published {
            self.published = false;
            let _ = adb(
                &["-s", &self.serial, "reverse", "--remove", &self.reverse],
                "Could not remove MintCam's tunnel",
            );
            let _ = adb(
                &["-s", &self.serial, "shell", "rm", "-f", &self.remote],
                "Could not remove MintCam's temporary phone server",
            );
        }
    }
}

fn server_path() -> PathBuf {
    if let Some(directory) = std::env::var_os("MINTCAM_SERVER_DIR") {
        return PathBuf::from(directory).join("scrcpy-server");
    }
    PathBuf::from("/usr/share/mintcam/scrcpy-server")
}

fn verify_server(path: &str) -> Result<(), String> {
    let verified = process::run("/usr/bin/sha256sum", &["--", path], 5).is_ok_and(|reply| {
        reply.code == 0 && reply.stdout.split_whitespace().next() == Some(SERVER_DIGEST)
    });
    if verified {
        Ok(())
    } else {
        Err("The verified scrcpy server is missing. Install MintCam or run scripts/setup-scrcpy from the source checkout.".into())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}

fn adb(args: &[&str], context: &str) -> Result<String, String> {
    let output = process::run(ADB, args, 5).map_err(|error| format!("{context}: {error}"))?;
    if output.code == 0 && !output.truncated {
        Ok(output.stdout)
    } else {
        Err(format!("{context} (ADB exit {}).", output.code))
    }
}
