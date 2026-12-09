# MintCam v2 Architecture

## 1. High-Level Stack
MintCam v2 replaces the GTK4 frontend with **Tauri v2** while preserving and refactoring the existing Rust ADB, `scrcpy`, and media core.

| Layer | Technology | Rationale |
| --- | --- | --- |
| **Desktop Shell & IPC** | **Tauri v2** (Rust) | Lightweight native shell, built-in `.deb` and `.msi` bundling, native tray plugin, zero Electron bloat. |
| **Frontend UI** | **React + TypeScript + Tailwind CSS + `shadcn/ui`** | Fast iteration on consumer onboarding wizards, accessible dialogs/controls, calm utility aesthetic. |
| **ADB & Device Control** | **Rust** (`src/adb`, `src/capture.rs`) | Reuses proven USB/Wi-Fi ADB orchestration and pinned `scrcpy-server` 5.0.1 push + reverse tunnel. |
| **mDNS Discovery** | **Rust** (`mdns-sd` + ADB mDNS) | Pure-Rust mDNS listener for `_adb-tls-pairing._tcp` and `_adb-tls-connect._tcp` without hard Avahi dependency. |
| **Media Pipeline** | **GStreamer** (via `gstreamer-rs`) | Decodes H.264, applies crop/zoom/rotate/flip/scale, outputs 1920×1080 YUY2 @ 30fps to virtual cam and optional 640×360 MJPEG to preview. |
| **Virtual Webcam Sink** | **Trait-abstracted** (`V4l2Sink` on Linux) | Keeps Linux `v4l2loopback` isolated behind a `VirtualCameraSink` trait so Windows DirectShow/MF plugs in cleanly in v2.1. |

---

## 2. Repository Layout

```text
mintcam/
├── src-tauri/                  # Rust backend & Tauri v2 host
│   ├── src/
│   │   ├── main.rs             # Linux NVIDIA/WebKitGTK guard + Tauri bootstrap
│   │   ├── commands.rs         # Tauri IPC commands (devices, wizard, session, framing)
│   │   ├── events.rs           # Backend -> Frontend event payloads
│   │   ├── store.rs            # Persistent JSON config (saved devices + per-phone framing)
│   │   ├── adb/
│   │   │   ├── mod.rs          # ADB process wrapper, USB enumeration, auth state probing
│   │   │   ├── wifi.rs         # QR pairing payload, 6-digit pair, mDNS + manual IP merge
│   │   │   └── mdns.rs         # Pure-Rust mDNS watcher for pairing & connect services
│   │   ├── capture.rs          # Pinned scrcpy-server verification, push, reverse tunnel
│   │   ├── session.rs          # Single-active-camera state machine & strict 720p fallback
│   │   └── media/
│   │       ├── mod.rs          # GStreamer pipeline + coalesced framing updates
│   │       ├── preview.rs      # Localhost MJPEG HTTP server (on-demand preview)
│   │       ├── sink.rs         # VirtualCameraSink trait (cross-platform boundary)
│   │       └── v4l2.rs         # Linux v4l2loopback sink + real open/stream health probe
│   ├── Cargo.toml
│   └── tauri.conf.json
├── src/                        # React + TypeScript + shadcn/ui frontend
│   ├── App.tsx                 # Main layout: sidebar roster + active preview/controls
│   ├── components/
│   │   ├── ui/                 # shadcn/ui primitives
│   │   ├── DeviceRoster.tsx    # Saved phones list, status badges, active switcher
│   │   ├── AddDeviceWizard.tsx # Guided USB & Wi-Fi (QR / 6-digit / manual) modal
│   │   ├── PreviewCanvas.tsx   # <img> MJPEG preview + interactive drag-to-crop overlay
│   │   ├── FramingControls.tsx # Zoom, rotate, flip, fit/fill, camera facing, preview toggle
│   │   └── WebcamHealthBanner.tsx # One-click pkexec repair trigger
│   └── lib/tauri.ts            # Typed wrappers for Tauri invoke() and listen()
├── packaging/                  # Debian control, copyright, systemd oneshot, polkit policy
├── scripts/                    # setup-scrcpy, setup-webcam, build-deb
├── LICENSE                     # MintCam license
├── SPEC.md
└── ARCHITECTURE.md
```

---

## 3. Key Architectural Designs

### 3.1 Linux WebKitGTK / NVIDIA Startup Guard
In `src-tauri/src/main.rs`, before initializing Tauri/WebKitGTK on Linux, MintCam checks if an NVIDIA GPU/driver is present (e.g., `/proc/driver/nvidia/version` or `/sys/module/nvidia`) and `WEBKIT_DISABLE_DMABUF_RENDERER` is unset. If detected, it sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` in-process to prevent blank windows or resize crashes on Wayland/X11.

### 3.2 Device Discovery, Pairing & Persistence (`store.rs` + `adb/wifi.rs`)
- **Saved Device Schema** (stored in `$XDG_CONFIG_HOME/mintcam/devices.json`):
  - `id`: Stable UUID.
  - `name`: User-editable label.
  - `transport`: `usb` | `wifi`.
  - `usb_serial`: Optional stable ADB serial.
  - `wifi_mdns_id`: Optional ADB TLS device GUID from `_adb-tls-connect._tcp`.
  - `last_ip`: Optional last known IPv4 address (used for targeted fallback autofill).
  - `facing`: `rear` | `front`.
  - `framing`: `{ crop: [x, y, w, h], zoom, rotation, flip_h, flip_v, fit_mode }`.
- **Wi-Fi Picker Fix:** The live device list is a **union** of:
  1. Saved devices matched against live ADB serials and mDNS advertisements.
  2. Any currently authorized ADB `IP:port` transport—even if no mDNS record exists.
- **QR Code Pairing:**
  - Frontend requests `start_wifi_qr_pairing()` → Rust generates random `service_name` and `password`, starts an mDNS browser on `_adb-tls-pairing._tcp`, and returns `WIFI:T:ADB;S:<name>;P:<pass>;;` to render as an SVG QR code.
  - When Android scans the QR code and advertises `<service_name>`, Rust automatically runs `adb pair <ip>:<port> <password>`, emits `pairing_succeeded`, and transitions to watching `_adb-tls-connect._tcp` to connect and save the device.

### 3.3 Session State Machine & Strict 720p Fallback (`session.rs`)
To fix the audit's fallback defect, startup errors are explicitly typed:
- `SessionError::OutputDeviceUnavailable` (missing/unwritable V4L2 device) → **No fallback.** Surface webcam repair banner immediately.
- `SessionError::PipelineElementMissing` (missing GStreamer plugin) → **No fallback.** Surface diagnostic message.
- `SessionError::CaptureStartupFailed` (scrcpy server exited or timed out before first decoded frame at 1080p) → **Retry once at 720p (8 Mbps)** and notify UI accurately.

### 3.4 Media Pipeline, Framing & On-Demand Preview (`media/`)
```text
Android (scrcpy H.264) ──▶ ADB reverse tunnel (127.0.0.1)
  └──▶ h264parse ──▶ avdec_h264 (or HW decoder) ──▶ videoconvert/scale/crop/flip
        ├──▶ [Webcam Branch] 1920x1080 YUY2 @ 30fps ──▶ VirtualCameraSink (v4l2sink / v4l2-ctl bridge)
        └──▶ [Preview Branch, valve-gated] 640x360 ──▶ jpegenc ──▶ Localhost MJPEG HTTP Stream
```

- **Coalesced Framing Updates (Audit Fix):** Framing changes are stored in an `Arc<Mutex<FramingState>>` + `Notify` / latest-value watch channel rather than a lossy bounded command queue. The pipeline applies the latest framing state synchronously on the next buffer/probe and returns `Ok(FramingState)` to the frontend only after validation and commit.
- **Zero-Overhead Preview Toggle:** The preview branch sits behind a GStreamer `valve` element (or dynamic pad probe). When the user toggles **Preview Off** or minimizes MintCam to the system tray, `valve.drop = true` stops JPEG encoding and HTTP streaming immediately while the webcam branch stays uninterrupted.
- **Localhost MJPEG Server:** Binds to `127.0.0.1:0` with a per-session random bearer token in the URL query (`/preview?token=...`) so other local processes cannot read the camera feed.

### 3.5 Virtual Webcam Health Probe & Repair (`media/v4l2.rs`)
- **Health Check (Audit Fix):** Instead of only matching the `MintCam Webcam` label in `/sys/class/video4linux`, `probe_virtual_camera()` opens the resolved `/dev/videoN` node with `O_RDWR`, queries `VIDIOC_QUERYCAP` for `V4L2_CAP_VIDEO_OUTPUT`, and verifies read/write permissions.
- **Repair Flow:** If the probe fails, the UI displays the repair banner. Clicking **Repair** invokes the existing `scripts/setup-webcam` helper via `pkexec`, re-probes the device, and updates the banner automatically.

### 3.6 Cross-Platform Boundary for v2.1 (Windows)
All OS-specific webcam logic is confined to `src-tauri/src/media/sink.rs`:
```rust
pub trait VirtualCameraSink: Send {
    fn probe() -> Result<SinkStatus, SinkError>;
    fn start(&mut self, width: u32, height: u32, fps: u32) -> Result<(), SinkError>;
    fn push_frame(&mut self, yuy2_data: &[u8]) -> Result<(), SinkError>;
    fn stop(&mut self);
}
```
Linux implements `V4l2Sink` in v2.0. Windows v2.1 will implement `DirectShowSink` (or `MediaFoundationSink`) and bundle `adb.exe` + `scrcpy-server` without modifying the Tauri UI, device roster, or ADB/Wi-Fi state machines.