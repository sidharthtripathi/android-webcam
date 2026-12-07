# Approved dependencies and setup

## Policy

The application is glue around trusted upstream components. Do not copy code from unknown wrappers. Record exact source URL, release/tag/commit, checksums, license, package origin, tested native ABI, Rust MSRV and purpose in `DEPENDENCY_LOCK.md`. Verify each selected version at implementation time. Use Cargo.lock and `--locked`; use official registry releases rather than moving Git branches. Pin Rust toolchain after compatible crate selection. Review Rust and native advisories, transitive dependencies and redistribution separately. No automatic upgrades during a session.

| Component | Upstream / provenance | Use | License notes (verify exact shipped artifacts) |
|---|---|---|---|
| scrcpy | [Genymobile](https://github.com/Genymobile/scrcpy) | Complete camera, transport, recorder, decoder CLI | Apache-2.0 project; bundled libraries separate |
| ADB | [Android SDK Platform Tools](https://developer.android.com/tools/releases/platform-tools) | Device discovery and authenticated transport | AOSP source generally Apache-2.0; binary distribution terms verify |
| GStreamer | [Official project](https://gstreamer.freedesktop.org/) | Video/audio pipelines, mux, encoders | Core LGPL-2.1+; individual plugins/codecs verify |
| gstreamer-rs | [Official bindings](https://gitlab.freedesktop.org/gstreamer/gstreamer-rs) | Safe Rust orchestration | MIT/Apache-2.0 |
| gtk4-rs | [gtk-rs](https://github.com/gtk-rs/gtk4-rs) | Native GUI and GLib | MIT bindings; GTK LGPL, verify |
| gtk4paintablesink | [gst-plugins-rs](https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs) | Upstream GTK preview | Verify pinned plugin license |
| v4l2loopback | [Upstream](https://github.com/v4l2loopback/v4l2loopback) | Distro DKMS virtual devices | GPL kernel module; use distro package |
| PipeWire / Pulse compatibility | [Upstream](https://pipewire.org/) | Audio routing | MIT project; verify modules |
| libva / Intel media-driver | [Intel](https://github.com/intel/media-driver) | Optional VA postproc/encoding | Verify driver variant and license |
| FFmpeg/ffprobe | [FFmpeg](https://ffmpeg.org/) | External diagnostics/optional stream-copy export | Build dependent LGPL/GPL; do not bundle blindly |
| OBS Studio | [OBS Project](https://github.com/obsproject/obs-studio) | Benchmark and UX reference only | GPL; no copied source without approval/license review |
| GNOME Snapshot | [GNOME](https://gitlab.gnome.org/GNOME/snapshot) | GTK/GStreamer reference only | Review license before reuse |

Prefer std for subprocesses, channels and files; optional serde/serde_json for configuration and structured output, documented dependency approval. Do not add async runtime unless justified. No arbitrary Rust scrcpy protocol crates, Android APK, custom ADB stack, codec or kernel code. Reuse existing official examples from `gstreamer-rs/examples`, upstream plugin docs and gtk-rs examples; note licenses if adapting code. Research identified scrcpy v5.0.1 as candidate on 2026-12-07; recheck official release/tag and signed checksums (do not trust this document as a signature). The Noble distro scrcpy package may be too old for camera capture; do not install it blindly. Prefer official verified x86_64 release in user-local directory or existing verified compatible executable. Pin matching server and client. Check version and --help on installed binary, not master documentation alone.

## Mint setup (user approval required for package install)

Inspect `apt-cache policy` first. Use system GTK/GStreamer (Noble base expected GTK 4.14 / GStreamer 1.24, actual versions win). Select binding features no higher than installed ABI. Do not replace system libraries or mix distribution releases. Candidate dependencies:

```bash
apt-cache policy adb v4l2loopback-dkms v4l2loopback-utils libgtk-4-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev gstreamer1.0-gtk4
# After explicit approval:
sudo apt update
sudo apt install adb usbutils v4l-utils v4l2loopback-dkms v4l2loopback-utils \
  build-essential pkg-config libgtk-4-dev libgstreamer1.0-dev \
  libgstreamer-plugins-base1.0-dev gstreamer1.0-tools \
  gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
  gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav \
  gstreamer1.0-gl ffmpeg vainfo pulseaudio-utils
```

Install kernel headers matching running kernel and Intel media driver only if diagnostics require and user approves. `gstreamer1.0-gtk4` may not exist on Noble: check `gst-inspect-1.0 gtk4paintablesink`; build compatible upstream plugin in isolated user-local directory or use fallback in ARCHITECTURE.md. Do not silently fetch newer distro packages. Verify `pkg-config --modversion gtk4 gstreamer-1.0 gstreamer-video-1.0`. Check `gst-inspect-1.0` for each chosen element/property. For DKMS inspect `dkms status`, `modinfo v4l2loopback`, `mokutil --sb-state`; if blocked follow distro MOK enrollment, never turn off security.

For scrcpy, official [release verification guide](https://github.com/Genymobile/scrcpy/blob/master/doc/verify-release.md) and [Linux installation](https://github.com/Genymobile/scrcpy/blob/master/doc/linux.md) are authoritative. Verify signing key fingerprint independently from upstream; verify signed checksum manifest and local archive hash before extracting/running. Record exact version and absolute executable path. Check ADB binary used by scrcpy is compatible with pairing and authorized phone. Never replace ADB server globally or kill other sessions.

## GStreamer inventory

Required `v4l2src`, `v4l2sink`, `queue`, `tee`, `videocrop`, `videoflip`, `videoscale`, `videoconvert`, `videorate`, `capsfilter`, `videotestsrc`, `fakesink`; GUI `gtk4paintablesink` optional fallback; audio `pulsesrc`, `audioconvert`, `audioresample`, `volume`, `level`; recording `matroskamux`, `h264parse`, `opusenc`, `splitmuxsink` if appropriate, `vah264enc` or `x264enc` tested. Optional `vapostproc`, `gltransformation`, `glshader`, `vah264dec`, `vah265dec` for future packet path. Inspect actual negotiated formats and pad templates. Do not assume that availability means working hardware.

## Packaging

Use native deb packaging and distro dependencies, no bundled kernel module or system libraries unless separately justified. Runtime normal user. Provide explicit setup/removal instructions for virtual devices and owned audio resources. Reproducible release build, package contents check, license notices and source obligations, dependency manifest/SBOM if available. Test install/uninstall on baseline Mint or clean equivalent, including user settings preservation. No install-time phone access. No network access required during normal USB capture.
