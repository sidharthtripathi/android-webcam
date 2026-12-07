# AGENTS.md — instructions for Codex

## Mission and hard constraints

Deliver a high-quality phone camera capture and recording application, not just a working webcam. Minimize new code by using established upstream software and official bindings. Target only the setup in README.md. No Android APK installation (including diagnostic APKs), root, ROM modification, permanent phone service, hidden security bypass, cloud, watermark, ads or subscription. Official scrcpy's temporary ADB server is permitted. USB baseline and authenticated Android wireless debugging are supported. Rust desktop code; no C++ application code required.

- Reuse before building. Prefer supported upstream CLI/API, then official library bindings, then minimal owned glue. A new dependency requires a written rationale, license, maintenance evidence, version and test. Do not depend on arbitrary webcam wrappers or unofficial scrcpy clients.
- Keep the original encoded recording unmodified by desktop framing. Never call it RAW or stock-camera-equivalent without evidence. No unnecessary transcoding, RGB copies, unbounded queues, or screen mirroring as a camera substitute.
- Never promise unsupported camera modes. Distinguish advertised, tested, failed and not tested. Inspect actual device/software and preserve evidence. No invented latency, image quality or tests.
- No automatic `sudo`, module removal, system-wide audio changes, security disablement, arbitrary download execution or `adb kill-server`. Show exact commands and ask before privileged/system changes. Do not touch unrelated devices or ADB sessions. Never silently connect or capture; user explicitly starts session, mic and recording.
- Prefer safe Rust; no `unsafe` in first-party code unless documented, reviewed and necessary. Do not hide compiler errors with broad lint suppression, excessive cloning or global locks. Native FFI behind upstream bindings is acceptable.
- Use `std::process::Command` argument arrays, not interpolated shell strings. Bound child stdout/stderr, drain both, implement timeouts and cleanup. Store no pairing codes or private identifiers in logs. No telemetry.
- Start with one crate or small workspace; do not create empty layers just to satisfy a diagram. Keep GTK main-thread-only; media control serialized; worker operations never block UI. Separate hardware-dependent tests from synthetic CI.
- Pin stable Rust toolchain, Cargo.lock, crate versions, external executable version and verified digest after actual discovery. Do not force latest GTK/GStreamer onto Mint. Use distro security updates; revalidate upgrades. Review licenses of all bundled components and plugins.

## Workflow

Read all specs, inspect existing files and Git status, keep user changes intact. Implement phases in order. Phase 0/1 is authorized first; later hardware gates require evidence and user approval. Update a status table with PASS/FAIL/BLOCKED/NOT RUN. Resolve contradictions in favor of no phone app, quality preservation, safety and measured evidence; document decisions in `docs/decisions/`. Do not move deferred work into v1 without approval. If CLI architecture cannot satisfy a requirement, report the actual tradeoff and ask before adopting a private protocol.

## Verification

At each applicable phase run `cargo fmt --all -- --check`, `cargo check --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, release build, and `cargo audit` if installed/approved. Test with synthetic sources and real target separately. Add regression tests for each bug. Capture commands and exit statuses, not just a statement that testing passed. Document skipped checks and why. Review native dependency licenses and advisories separately from Cargo audit.

## First deliverable

Create `mintcam diag` (or a minimal diagnostic script plus Rust CLI), reproducible baseline commands/scripts, `docs/decisions/0001-capture-backend.md`, and `PHASE_1_REPORT.md` containing environment, exact versions, capture modes, real tests and next recommendation. Use TEST_PLAN.md. Do not build polished GUI or packet receiver yet. If physical device inaccessible, write diagnostics and synthetic tests; report missing evidence and instructions for the owner.
