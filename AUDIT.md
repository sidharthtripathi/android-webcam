# MintCam codebase audit

Reviewed MintCam 0.1.1 at commit `7387ce7` on 2026-12-08. MintCam is a local Linux desktop app that turns an Android phone camera into a V4L2 webcam. I found no required paid API, account, subscription, or hosted infrastructure. The source review found defects in startup fallback, Wi-Fi discovery, and crop feedback. The Rust build and hardware paths remain unverified on this host.

## What it does

- **Desktop and CLI.** Running `mintcam` or `mintcam gui` opens GTK. The window offers front/rear camera selection, preview, crop, digital zoom, rotation, flip, and fit/fill. It supports hiding to the tray when a compatible StatusNotifier watcher is available. `mintcam devices` prints ADB device states. `mintcam gui --synthetic` feeds a test pattern into a preview with a dummy output, so it does not create a usable virtual webcam. [CLI](src/main.rs#L10) · [GTK window](src/desktop/mod.rs#L41) · [Synthetic session](src/session.rs#L48)
- **Phone connection.** USB uses the single eligible ADB USB transport. Wi-Fi uses Android Wireless debugging with six-digit pairing, ADB mDNS discovery, optional Avahi discovery, and manual numeric IP:port entry. MintCam verifies the pinned scrcpy 5.0.1 server, temporarily pushes it to the phone, and receives raw H.264 through an ADB reverse tunnel into a loopback listener. The camera feature requires Android 12 or later. The app disables scrcpy audio and remote control. [USB selection](src/adb/mod.rs#L7) · [Wi-Fi](src/adb/wifi.rs#L105) · [Capture](src/capture.rs#L34) · [Upstream camera requirements](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/camera.md)
- **Video output.** GStreamer decodes and frames the stream. The virtual camera delivers 1920×1080 YUY2 at 30 fps, including when MintCam falls back to a 1280×720 phone stream. The 640×360 preview reads from the processed output. The webcam sink uses either GStreamer directly or a `v4l2-ctl` bridge, depending on the loopback's reported buffer count. [Session](src/session.rs#L92) · [Pipeline](src/media/mod.rs#L94) · [V4L2 sink](src/media/v4l2.rs#L42)
- **Installation and state.** Scripts build an amd64 Debian package. A systemd oneshot and a privileged repair helper prepare the labeled `MintCam Webcam` loopback device. The app saves camera facing under the user's config directory and writes the last failed camera session under the user's cache directory. ADB manages pairing state. [Package build](scripts/build-deb) · [Package dependencies](packaging/control) · [Loopback setup](scripts/setup-webcam) · [Preferences](src/desktop/preferences.rs) · [Error log](src/session.rs#L70)

## What's broken

These findings follow from the source. Their user-visible effects still need confirmation on a working installation.

| Finding | Impact and evidence |
| --- | --- |
| 720p fallback is skipped for some startup failures and retried for unrelated ones | The initial `Capture::start(...)?` exits immediately if capture setup fails. Later, any failure before the worker observes a decoded frame can trigger a 720p retry, including a missing GStreamer element or an output-device failure. The UI attributes the retry to the phone's 1080p startup even in those cases. [Startup and fallback](src/session.rs#L92) |
| A manually connected phone can disappear from the Wi-Fi picker | ADB enumeration accepts authorized numeric IP:port serials. The discovery summary only retains those entries when a matching mDNS advertisement is present. If ADB and Avahi discovery are unavailable or miss that advertisement, the picker drops the connected phone and the user has to enter its address again. [ADB enumeration](src/adb/mod.rs#L47) · [Discovery summary](src/adb/wifi.rs#L132) |
| Crop can report success after dropping the update | Framing uses a bounded queue. When enqueueing fails, the controller reports that the camera is busy, but the crop handler immediately replaces that message with “Crop applied” and exits selection mode. [Crop handler](src/desktop/crop.rs#L82) · [Command queue](src/desktop/mod.rs#L437) |
| Webcam repair can be hidden for a broken device | The repair button uses a lookup that checks sysfs for a unique label. A correctly labeled node can still be unavailable to the user or fail to stream. The lookup can succeed in that state, so the UI hides repair even after a failed session. [Repair visibility](src/desktop/mod.rs#L381) · [Device lookup](src/media/v4l2.rs#L16) |

Two additional compatibility gaps affect verification and distribution. The socket decode test generates its input with `x264enc`, which is absent from the MintCam package's dependency list. It was present on this host, but a build/test environment provisioned from that list alone can miss it. The repo also has no tracked MintCam license or Debian copyright file. The packaging script installs the upstream scrcpy license only, so MintCam's own redistribution terms are unspecified in this checkout. [Socket test](src/media/mod.rs#L243) · [Package dependencies](packaging/control) · [Staged license](scripts/build-deb#L28)

## What costs money

| Item | Cost |
| --- | --- |
| MintCam runtime and services | The checked-in app requires no paid service. Capture and processing run on the phone and Linux host. The repo contains no billing, cloud deployment, hosted relay, or telemetry integration. |
| Software downloads and builds | The build fetches Rust crates, build dependencies and a public, open-source scrcpy release. The setup script fetches the release and verification material over HTTPS. Downloads can consume metered data, and a maintainer would incur any CI runner, artifact hosting, or support costs they separately choose to take on. [Setup script](scripts/setup-scrcpy) · [Upstream scrcpy project](https://github.com/Genymobile/scrcpy) |
| Hardware and power | A compatible phone and Linux computer are required. USB needs a data-capable cable. Wi-Fi needs a reachable network. Sustained capture and decoding use phone battery and host electricity. |
| Wi-Fi and host workload | The encoder targets 16 Mbps at 1080p or 8 Mbps at 720p, equivalent to roughly 7.2 or 3.6 GB per hour at those rates before overhead. This traffic goes between the phone and host, ordinarily over the LAN. The uncompressed 1080p30 YUY2 webcam feed is about 124 MB/s internally. These are calculations from the settings and format. [Encoder settings](src/capture.rs#L78) · [Output format](src/media/mod.rs#L15) |

## Verification

| Check | Result |
| --- | --- |
| `cargo build --locked` and `cargo test --locked` | Both stopped at command lookup because `cargo` is absent. `pkg-config` also could not find GTK 4 or GStreamer development metadata. Rust compilation and all 14 checked-in tests remain unverified. |
| `./scripts/build-deb` | Exited at the server checksum check. The expected local scrcpy server file was absent. No package was produced. |
| Shell syntax | `bash -n` passed on the four scripts and `sh -n` passed on the three Debian maintainer scripts. |
| GStreamer | `gst-inspect-1.0` found `h264parse`, `avdec_h264`, `x264enc`, `videotestsrc`, and `v4l2sink`. A standalone `gst-launch-1.0` test-pattern pipeline with the app's output and preview formats exited successfully using a dummy output. This exercised GStreamer independently of the Rust app. |
| End-to-end | USB capture, Wi-Fi pairing and streaming, GTK/tray behavior, package installation, and webcam consumption by another app were unverified. The host lacked a loaded V4L2 loopback and a visible video device. |
