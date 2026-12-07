# Primary upstream references

Research references collected 2026-12-07. Links to moving branches are for discovery; Codex must pin exact tested releases/commits and record license/checksum in dependency lock. Do not use this list as proof of hardware compatibility.

- S1 [scrcpy official repository and releases](https://github.com/Genymobile/scrcpy/releases) — approved executable source; research identified v5.0.1 candidate; reverify.
- S2 [Camera capture](https://github.com/Genymobile/scrcpy/blob/master/doc/camera.md) — modes, camera selection, zoom.
- S3 [Video options](https://github.com/Genymobile/scrcpy/blob/master/doc/video.md) — codecs, resolution, bitrate, transforms.
- S4 [V4L2 output](https://github.com/Genymobile/scrcpy/blob/master/doc/v4l2.md) — virtual camera and playback flags.
- S5 [Recording](https://github.com/Genymobile/scrcpy/blob/master/doc/recording.md) — encoded stream recording.
- S6 [Audio](https://github.com/Genymobile/scrcpy/blob/master/doc/audio.md) — microphone and codec options.
- S7 [Developer architecture](https://github.com/Genymobile/scrcpy/blob/master/doc/develop.md), [server lifecycle client code](https://github.com/Genymobile/scrcpy/blob/master/app/src/server.c), [cleanup implementation](https://github.com/Genymobile/scrcpy/blob/master/server/src/main/java/com/genymobile/scrcpy/CleanUp.java) — temporary server, packet protocol and muxer.
- S8 [Device options](https://github.com/Genymobile/scrcpy/blob/master/doc/device.md), [connection](https://github.com/Genymobile/scrcpy/blob/master/doc/connection.md), [Linux install](https://github.com/Genymobile/scrcpy/blob/master/doc/linux.md), [signature verification](https://github.com/Genymobile/scrcpy/blob/master/doc/verify-release.md), [license](https://github.com/Genymobile/scrcpy/blob/master/LICENSE).
- S9 [Android ADB](https://developer.android.com/tools/adb), [platform-tools](https://developer.android.com/tools/releases/platform-tools) — authorization and wireless pairing.
- S10 [GStreamer project](https://gstreamer.freedesktop.org/), [Rust bindings](https://gitlab.freedesktop.org/gstreamer/gstreamer-rs), [official Rust plugins](https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs).
- S11 [Element catalog](https://gstreamer.freedesktop.org/documentation/plugins_doc.html), [videocrop](https://gstreamer.freedesktop.org/documentation/videocrop/videocrop.html) — reuse and chroma crop caveat.
- S12 [tee](https://gstreamer.freedesktop.org/documentation/coreelements/tee.html), [queue](https://gstreamer.freedesktop.org/documentation/coreelements/queue.html) — independent branch buffering.
- S13 [splitmuxsink](https://gstreamer.freedesktop.org/documentation/multifile/splitmuxsink.html) — recording segmentation.
- S14 [VA plugin](https://gstreamer.freedesktop.org/documentation/va/index.html), [V4L2 sink](https://gstreamer.freedesktop.org/documentation/video4linux2/v4l2sink.html).
- S15 [GStreamer licensing](https://gstreamer.freedesktop.org/documentation/plugin-development/appendix/licensing-advisory.html).
- S16 [GTK4 Rust bindings](https://github.com/gtk-rs/gtk4-rs).
- S17 [GTK4 paintable sink](https://gstreamer.freedesktop.org/documentation/gtk4/index.html) — check native/plugin versions and optional DMA-BUF.
- S18 [v4l2loopback upstream](https://github.com/v4l2loopback/v4l2loopback) — module options, exclusive caps, DKMS/Secure Boot considerations.
- S19 [PipeWire Pulse protocol](https://docs.pipewire.org/page_module_protocol_pulse.html).
- S20 [PipeWire null sink](https://pipewire.pages.freedesktop.org/pipewire/page_pulse_module_null_sink.html).
- S21 [PipeWire virtual source](https://docs.pipewire.org/page_pulse_module_virtual_source.html).
- S22 [PipeWire loopback](https://pipewire.pages.freedesktop.org/pipewire/page_module_loopback.html).
- S23 [Intel media-driver](https://github.com/intel/media-driver), [libva](https://github.com/intel/libva).
- S24 [Ubuntu Noble packages](https://packages.ubuntu.com/noble/), [Noble scrcpy](https://packages.ubuntu.com/noble/scrcpy) — distro version checks.
- S25 [Android CameraCharacteristics](https://developer.android.com/reference/android/hardware/camera2/CameraCharacteristics), [MediaCodec capabilities](https://developer.android.com/reference/android/media/MediaCodecInfo.CodecCapabilities) — future camera investigation, not an APK requirement.
- S26 [OBS Studio](https://github.com/obsproject/obs-studio), [GNOME Snapshot](https://gitlab.gnome.org/GNOME/snapshot) — mature reference implementations.
- S27 [FFmpeg documentation](https://ffmpeg.org/documentation.html) — inspection and stream copy.

For every new dependency or change, record exact consulted source, release date/tag, tested version, license, reproducible command and actual test result. Research references are not substitutes for tests.
