# Research synthesis and architecture rationale

Date: 2026-12-07. Based on deep research report and primary source references in SOURCES.md. This handoff reconstructs the research's files; hardware results are not available. Upstream versions must be reverified at implementation time.

## Options

| Option | Reuse | Quality | Risk | Decision |
|---|---|---|---|---|
| Native Android UVC | High | device-dependent | unsupported on target | Excluded |
| Official scrcpy alone | Highest | original encoded mux, no desktop transforms | limited UX and recording lifecycle | Phase 1 baseline |
| scrcpy + OBS | High | powerful processing/recording, original separately via scrcpy | two GUIs and overhead | Reference/fallback, not dependency |
| scrcpy CLI + Rust/GStreamer/GTK | High | preserves source, flexible live transforms | intermediate raw copies, audio clocks, session-scoped original | Selected v1 |
| Official server + Rust receiver | Moderate | encoded branch, better control and potential efficiency | private protocol and maintenance | Future gated |
| Installed Camera2 app | Lower | potential control, not guaranteed OEM quality | violates explicit constraint | Excluded |
| Hobby wrappers | Variable | unverified | provenance and maintenance | Excluded as foundation |

Official scrcpy supports direct camera on Android 12+, selectable cameras/modes, codec and bitrate, mic forwarding, V4L2 output and packet recording (S1–S8). Its temporary server is not an installed app; it runs on phone during session, so 'no app installed' does not mean zero phone-side code. Camera mode and physical display power are separate capabilities. HyperOS screen-off is unknown; test it. Official client handles original packet mux with device timestamps; v1 must use it. Independent recording start/stop is not assumed from CLI. Authenticated wireless ADB pairing is supported Android 11+ (S9); no automatic insecure legacy TCP setup.

## Quality fundamentals

Phone stock camera may use proprietary ISP tuning, noise reduction, HDR, lens fusion, stabilization and sensor modes inaccessible through generic Camera2. scrcpy accesses device HAL and MediaCodec; high bitrate alone cannot restore detail not captured. Camera advertised modes may fail in practice. Compare matched reference scenes, not file bitrate alone. Source recording means encoded scrcpy stream, not RAW/OEM. Desktop crop uses source pixels and is non-destructive for original; 3840×2160 2× linear crop retains 1920×1080 pixels (25% of area), not necessarily equivalent image quality. Sensor zoom may alter original and is device-dependent.

Uncompressed 8-bit 4:2:0 1080p30 ≈746.5 Mbps, 4K30 ≈2.986 Gbps (before overhead), while USB2 link is nominal 480 Mbps. Phone encoded stream at tested 16–60 Mbps is much more practical; actual throughput and thermal behavior matter. Wi-Fi at same encoding settings should not intrinsically change optical quality; unstable transport affects continuity, delays or selected mode. Conferencing apps may compress/downscale irrespective of source. Use original mux for archival, process only preview, webcam and processed recording.

## Why the stack

GStreamer official Rust bindings and official elements supply media processing, muxing, encoding and pipelines (S10–S15). GTK Rust bindings and upstream preview sink avoid custom video GUI (S16–S17); verify available ABI and plugin. v4l2loopback provides standard Linux video devices (S18); PipeWire Pulse compatibility provides isolated routing (S19–S22). Intel VA driver is optional based on hardware (S23). Rust safety helps orchestrating concurrent state, but cannot guarantee native library safety or functional correctness. Avoid rewriting native components. Distro system libraries preferred to arbitrary bundled binaries. OBS/Snapshot are established reference code, not automatic license-compatible dependencies.

## Known unknowns and decision gates

Exact phone model, firmware build, camera modes/IDs/encoder profiles, stock quality gap, screen-off, audio backend routing, USB link and Wi-Fi performance, Intel GPU enablement, installed native plugin availability and thermal behavior remain untested. Baseline architecture deliberately tolerates extra decoded-frame copies to maximize reuse. Direct receiver only after measured benefit or user-required missing feature, separate decision. Proposed latency/CPU targets are not benchmark results. See TEST_PLAN.md and FUTURE_WORK.md.
