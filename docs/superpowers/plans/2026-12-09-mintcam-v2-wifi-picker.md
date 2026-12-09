# MintCam v2 Wi-Fi Picker Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Keep an authorized, manually connected phone selectable when the network suppresses or misses its mDNS advertisement.

**Architecture:** Fix the discovery merge in the existing Rust backend so the GTK picker can exercise the behavior immediately. Carry the tested merge into the Tauri backend when its device roster is wired up.

**Tech Stack:** Rust, Android Debug Bridge (ADB), GTK4 in the existing app, Tauri v2 and React in the migration.

**Spec:** [Product specification](../../../mintcam_v2_specification.md) §§3.3 and 4.2, [architecture](../../../mintcam_v2_architecture.md) §3.2, and [codebase audit](../../../AUDIT.md) under “What's broken”.

## Global Constraints

- v2.0 targets Debian-based Linux and an `amd64` `.deb`. The phone requires Android 12 or newer.
- Capture is local and video-only, using pinned `scrcpy-server` 5.0.1. One phone streams to `MintCam Webcam` at a time.
- The app supports manual `IP:port` entry, with current ADB authorization verified before a selected connection is used.
- The first task uses the existing Rust 1.75.0 baseline and adds no runtime dependency.

## Review Focus

- Empty discovery with an authorized IPv4 endpoint yields a selectable connected phone with the original ADB serial and its endpoint. The new `keeps_authorized_manual_transports_without_mdns` test pins this.
- An authorized bracketed IPv6 endpoint remains selectable and uses the default phone label if ADB provides no model. The same test includes that case.
- A pairing-only advertisement for a connected phone remains a pairing candidate and leaves the active connection port selectable. `pairing_advertisement_keeps_manual_connection_separate` exercises the two ports together.
- A phone advertised and authorized under both its service name and address appears once. The existing `resolves_avahi_and_combines_duplicate_authorized_transports` test pins this.
- An authorized service-name transport can outlive its advertisement. `keeps_authorized_service_name_without_mdns` requires it to stay selectable with an unknown endpoint.

---

### Task 1: Preserve manual Wi-Fi connections in discovery

**Files:** Modify and test `src/adb/wifi.rs`. Read `src/adb/mod.rs` for ADB enumeration and `src/desktop/wifi.rs` for the live picker consumer.

**Interfaces:** Keep `fn summarize(services: &[Service], connected: Vec<(String, Option<String>)>) -> Discovery` and `pub fn discover() -> Discovery`. Each connected picker item carries `Target::Connected(String)` and an optional `SocketAddr` for the observed endpoint. `discover()` obtains the authorized inputs from `adb::authorized_network_devices()`.

- [ ] **Establish the verification baseline.** In a local build environment with Cargo, GTK4 development metadata, GStreamer 1.24 development metadata, and `x264enc` from `gstreamer1.0-plugins-ugly`, run `cargo test --locked`. The current shell has no Cargo and `pkg-config` finds neither development library. Use an isolated build environment or an approved host setup and record any baseline failures.
- [ ] **Add regression tests to `src/adb/wifi.rs`.** Removing the branch that emits unmatched numeric transports should make the first two tests fail. The service-name test characterizes existing behavior that the fix must preserve.

```rust
#[test]
fn keeps_authorized_manual_transports_without_mdns() {
    let view = summarize(&[], vec![
        ("192.168.1.20:37123".into(), Some("Pixel 8".into())),
        ("[fd00::22]:39123".into(), None),
    ]);
    assert_eq!(view.phones.len(), 2);
    assert_eq!(view.phones[0].target, Target::Connected("192.168.1.20:37123".into()));
    assert_eq!(view.phones[0].address, Some("192.168.1.20:37123".parse().unwrap()));
    assert!(view.phones[0].label.contains("Pixel 8"));
    assert_eq!(view.phones[1].target, Target::Connected("[fd00::22]:39123".into()));
    assert_eq!(view.phones[1].address, Some("[fd00::22]:39123".parse().unwrap()));
    assert!(view.phones[1].label.contains("Android phone"));
}

#[test]
fn pairing_advertisement_keeps_manual_connection_separate() {
    let services = adb_services("phone _adb-tls-pairing._tcp 192.168.1.20:38124")
        .collect::<Vec<_>>();
    let view = summarize(&services, vec![("192.168.1.20:37123".into(), None)]);
    assert_eq!(view.pairing, vec!["192.168.1.20:38124".parse().unwrap()]);
    assert_eq!(view.phones.len(), 1);
    assert_eq!(view.phones[0].target, Target::Connected("192.168.1.20:37123".into()));
}

#[test]
fn keeps_authorized_service_name_without_mdns() {
    let serial = "phone._adb-tls-connect._tcp";
    let view = summarize(&[], vec![(serial.into(), Some("Pixel 8".into()))]);
    assert_eq!(view.phones.len(), 1);
    assert_eq!(view.phones[0].target, Target::Connected(serial.into()));
    assert_eq!(view.phones[0].address, None);
}
```

- [ ] **Verify RED.** Run `cargo test --locked adb::wifi::tests`. The first two tests should fail on phone counts of zero. The service-name test and existing Wi-Fi tests should pass.
- [ ] **Implement the fallback in `summarize`.** For each transport left after the existing mDNS merge, parse its ADB serial as `SocketAddr`. Emit a connected `Phone` with that endpoint and keep the original serial in `Target::Connected`. Include the endpoint in the label so phones with the same model can be distinguished. Preserve the model fallback, known service-name branch, pairing list, and connected-first ordering. Keep manual-entry address validation at its existing input boundary.
- [ ] **Verify GREEN.** Run `cargo test --locked adb::wifi::tests`, `cargo test --locked`, `cargo build --locked`, and `git diff --check`. Require the focused tests, full suite, build, and diff check to pass. With hardware available, manually connect an authorized phone by address, refresh the picker without an mDNS advertisement, and start the camera from the resulting connected entry. Record if hardware verification is pending.
- [ ] **Checkpoint.** Commit only the Wi-Fi discovery fix and its regression tests in an isolated worktree.

## Subsequent feature plans

Each row is a separate tested deliverable. Write the detailed plan for each against the then-current source before starting it.

| Order | Feature and likely file boundaries | Verification before moving on |
| --- | --- | --- |
| 2 | **Capture startup fallback.** Type capture, pipeline, and sink startup errors in `src/session.rs`, `src/capture.rs`, and `src/media/`. | Capture exit or timeout before the first decoded 1080p frame retries once at 720p and 8 Mbps. Missing plugins, unavailable output, and errors after startup never trigger that retry. A successful fallback still emits 1920×1080 YUY2 at 30 fps. |
| 3 | **Virtual webcam health and repair.** Add the sink boundary and V4L2 probe in `src/media/`, then wire the existing repair UI. | A labeled node that cannot open or configure video output offers repair. Test missing and busy devices, capture-only capability, canceled elevation, and reprobe after repair. Verify the real loopback with a downstream reader. |
| 4 | **Tauri first run and USB roster.** Introduce `src-tauri/`, typed frontend calls in `src/lib/tauri.ts`, a JSON roster at `$XDG_CONFIG_HOME/mintcam/devices.json`, and the React/TypeScript/Tailwind/shadcn first-run view. | Exercise NVIDIA startup with an explicit override, empty and unhealthy first run, all four USB states including authorization polling, stable serial reconnect, rename, and persistence. Exercise invalid configuration without losing the original roster. |
| 5 | **Wi-Fi roster and reconnect.** Port the tested merge to `src-tauri/src/adb/`, add `mdns-sd` discovery, and implement the Wi-Fi wizard and roster UI. | Exercise QR pairing, expired/canceled sessions, six-digit fallback, IP autofill with a changed port, manual override, verified connection, and ambiguous same-network devices. Keep ADB as a discovery input and exercise the UI without Avahi. |
| 6 | **Single active camera.** Wire the tested capture and sink into Tauri start/stop/switch commands and camera-facing controls. | USB and Wi-Fi each start and stop cleanly. Switching phones or facing releases the prior session. Concurrent starts and failed switches never leave two active sessions or stale status. |
| 7 | **Framing, preview, and tray.** Wire acknowledged framing, per-phone persistence, and the valve-gated 640×360 MJPEG preview with authenticated localhost access. Connect the preview canvas, controls, and optional StatusNotifier tray. | Rapid updates retain the latest value and superseded or failed requests never report success. Test crop/reset, zoom, all rotations, flip and fit/fill. A missing or stale token cannot read the stream. Toggle and tray hide stop preview encoding while webcam output continues. |
| 8 | **Linux package and release.** Update `packaging/`, `scripts/`, CI, and release license files. | Check `x264enc` in dev/test setup, the pinned scrcpy artifact and upstream notice, and MintCam license and Debian copyright. Run build and install/remove smoke checks and test zero-terminal first run, repair, USB, Wi-Fi, and webcam consumption on supported Linux. Get the project's license choice and copyright attribution from its owner before adding release terms. Windows packaging and driver work belong to v2.1. |
