# Phase 0 and 1 dependency inventory

These versions describe the build workspace and selected upstream release. See the phase report for test and hardware status.

| Component | Selected or observed package | Purpose and license |
|---|---|---|
| Rust, Cargo, rustfmt, Clippy | Rust/Cargo 1.75.0. Noble packages `1.75.0+dfsg0ubuntu1-0ubuntu7.4`. rustfmt 1.7.0-stable and Clippy 0.1.75. | Build and lint. Rust project MIT or Apache-2.0. Minimum and pinned Rust 1.75.0. |
| Phase 1 Cargo dependencies | None during Phase 1. The Phase 2 bindings are listed below. | Standard library for CLI, process I/O and reporting. |
| GNU coreutils | Noble `9.4-3ubuntu6.2` | GPL-3.0-or-later. GNU `timeout` provides bounded subprocess lifetime and graceful interrupt. `mktemp` and `sha256sum` cover private output allocation and checksum validation. |
| ADB | Noble `1:34.0.4-1build3`. ADB 1.0.41, platform-tools 34.0.4-debian at `/usr/bin/adb`. | AOSP Apache-2.0. Use the local distro binary for transport and explicit enumeration. |
| scrcpy | Genymobile v5.0.1 tag, short commit `a60891a`. `scrcpy-linux-x86_64-v5.0.1.tar.gz`. | Apache-2.0 project. Provides direct camera, packet mux and V4L2. The host verified the signed archive. Client reports SDL 3.4.18, libavcodec 63.1.102, libavformat 63.1.102, libavutil 61.1.102, libavdevice 63.1.102 and libusb 1.0.30. The bundled ADB is present; MintCam selects the distro ADB. Review exact library build terms before redistribution. |
| v4l2loopback | `linux-modules-6.8.0-117-generic` contains `v4l2loopback.ko.zst` for the running kernel. | GPL per local `modinfo`. Dedicated virtual video devices. Module load and runtime behavior pending. |
| GStreamer | Noble tools and core `1.24.2-1ubuntu0.1`, base `1.24.2-1ubuntu0.4`, good `1.24.2-1ubuntu1.3`, bad `1.24.2-1ubuntu4`, ugly and libav `1.24.1-1build1`. | LGPL-family project with individual codec and linked library terms. Uses locally installed elements for synthetic H.264 MKV, with no native ABI linkage from MintCam. |
| GTK4 and PipeWire | GTK runtime `4.14.5+ds-0ubuntu0.10`. PipeWire `1.0.5-1ubuntu3.2`, Pulse CLI `1:16.1+dfsg1-2ubuntu10.1`. | GTK LGPL-2.1-or-later. PipeWire MIT and PulseAudio library LGPL-family. Inventoried for later work. |
| FFmpeg and V4L2 tools | FFmpeg absent in the workspace, with Noble candidate `7:6.1.1-3ubuntu5`. V4L2 tools installed from Noble package `1.26.1-4build3`. | File inspection/decode and V4L2 capabilities. FFmpeg license depends on build. FFmpeg package version and terms pending installation. |

Use `dpkg-query -W` for exact installed package revisions and `/usr/share/doc/<package>/copyright` for distro license notices. Verify the package candidate and resolved origin with `apt-cache policy` on the test host.

- Checksum pin for scrcpy Linux x86_64 is `9f969d30cc574816077edecda65719c1c70b0aee1df1ba5fa00779ac07b8fd6e`. The setup script also verifies the signed manifest and checks the full primary fingerprint `456958E85A185DD5C2D1E4E80C822B298461FA03`. The public pin was cross-checked against the maintainer's published key and the repository's verification guide. The owner ran the verification in the Mint terminal and reported a good signature and matching archive digest. The extracted client SHA-256 is `21d7e9b10bf9eae86b4d3070a5beff13eaaba33e4e6d1e25575ca3e2473228b7` and the extracted server SHA-256 is `764eb6f79811d5211fe9df341120882ba9994c7a61b897d7bf3fb662e53bc536`. [Official release](https://github.com/Genymobile/scrcpy/releases/tag/v5.0.1) · [Official digest](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/linux.md) · [Verification guide](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/verify-release.md) · [Maintainer key](https://blog.rom1v.com/about/#gpg-key) · [scrcpy license](https://github.com/Genymobile/scrcpy/blob/v5.0.1/LICENSE)
- Native advisory review found the installed GStreamer Good package behind the Noble fix `1.24.2-1ubuntu1.10`. A later Bad Plugins advisory also lists a fix above the installed revision via Ubuntu Pro. The synthetic smoke test operates on its own locally generated stream. Review installed package advisories again before packaging and before testing downloaded or otherwise untrusted media. [Good plugins notice](https://ubuntu.com/security/notices/USN-9313-1) · [Bad plugins notice](https://ubuntu.com/security/notices/USN-9094-1)

## Phase 2 Rust controller

The official GStreamer Rust bindings `gstreamer = 0.22.8` supply the typed element, pad, and bus APIs needed to update framing at frame boundaries. The project is maintained in the GStreamer upstream repository and the crate is dual-licensed MIT or Apache-2.0. The matching `v1_24` feature targets the host's GStreamer 1.24.2. The Mint package `libgstreamer1.0-dev` is at `1.24.2-1ubuntu0.2`. The owner verified that the bindings initialize against that installed ABI. The workspace lockfile retains the dependency versions that passed against Rust 1.75. [Pinned release](https://docs.rs/crate/gstreamer/0.22.8) · [Upstream project](https://gitlab.freedesktop.org/gstreamer/gstreamer-rs)

## Phase 4 native window

The optional `studio` feature uses the official Gtk-rs `gtk4` crate at 0.8.2 with the `v4_10` feature. Gtk-rs GTK4 bindings are MIT-licensed. The Mint host initialized GTK 4.14.5 and GStreamer 1.24.2 together. The workspace uses the system GStreamer appsink for a 640×360 RGBA preview and keeps one pending frame for GTK. This preview copy is separate from the raw webcam and original recording paths. [Gtk-rs release](https://docs.rs/crate/gtk4/0.8.2)

## Wireless discovery

- Mint's distro ADB 34.0.4 (`1:34.0.4-1build3` on the reference host) exposes `adb pair`, `adb connect`, and `adb mdns services`. The app supplies the pairing code through stdin. No new Rust dependency or bundled ADB binary. [ADB command reference](https://android.googlesource.com/platform/packages/modules/adb/+/refs/heads/main/docs/user/adb.1.md)
- The optional fallback uses the distro's `avahi-browse` utility when present. The reference inventory has `avahi-utils` 0.8-13ubuntu6.2, with the distro's LGPL-2.0-or-later license notice. It resolves the two Android wireless debugging service types. No Avahi binary is bundled. Parser fixtures cover ADB and Avahi discovery responses. [Avahi upstream](https://github.com/avahi/avahi)
