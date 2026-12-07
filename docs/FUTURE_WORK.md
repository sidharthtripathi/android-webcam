# Future work — not authorized for v1

These are candidates, not promises. Preserve no installed phone app, no root, maximum trusted reuse and quality-first goal. Evaluate only after v1 benchmark and owner approval.

## F1: direct encoded packet receiver in Rust

Trigger: measured intermediate V4L2 copy/CPU/latency cost, persistent processed A/V synchronization problems, or independent original recording start/stop required. Compare official scrcpy-only baseline and current MintCam. Estimate maintenance and performance benefit. The private scrcpy protocol is version-specific, not a stable API. Pin exact official client/server source tag, archive SHA and protocol fixtures. Reuse official server unmodified initially, with official ADB executable; avoid third-party clients and custom ADB implementation. Study `doc/develop.md`, `app/src/server.c`, demuxer/recorder and server CameraCapture classes at pinned tag; verify actual filenames and license. Implement minimal isolated adapter with bounded packet lengths, exact framing, timestamp conversion, codec config, keyframe/discontinuity handling, timeouts, explicit serial, unique owned tunnels and cleanup. Test malformed/truncated streams, EOF, mismatched version, audio/video clocks, reconnect and no residual server. Do not copy GPL code without license approval. Use GStreamer `appsrc` with proper caps and timestamps, parser, tee of encoded data, original muxer and a single decoded transform branch. Record only from keyframe with codec headers; request IDR only if supported or wait boundedly. Rebase timestamps coherently for audio and video, no second encode. Implement independent original start/stop and simultaneous recording without webcam restart; explicit user consent, no continuous hidden archive. Confirm original packet integrity via fixtures and remux comparisons. Preserve V4L2 CLI backend as fallback until validated.

## F2: accelerated media path

When F1 justified, test `vah264dec`/`vah265dec` and VA postproc, GL/DMA-BUF where supported. Avoid unnecessary CPU/GPU round trips and RGB conversions. Measure copy count, latency, CPU/GPU, color correctness and encoder quality; V4L2 sink may require system-memory buffers, so end-to-end zero-copy is not a given. Prefer official GStreamer elements over a handwritten renderer. Use GPU only if measured improvement. Keep CPU fallback. Consider source preview on demand and independent higher-quality processed recording profile after baseline.

## F3: better phone camera controls without install

Explore upstream scrcpy supported camera zoom, torch, lens ID and codec options before modifying anything. If controls or quality are insufficient, evaluate upstream contributions or a narrowly scoped temporary server extension (no APK, root, persistent service or hidden permission bypass). Android camera HAL limits remain; manual AF/AE/WB/exposure/stabilization/HDR may not be exposed to shell camera client. Verify exact permissions and Camera2 features with actual phone, not advertised sensor specs. Test stock-camera comparison again. If a desired capability requires installed app, report impossible within current constraint; only revisit after explicit owner scope change. Never promise OEM parity or simultaneous OEM camera recording and streaming.

## F4: optional advanced features

Test HDR/10-bit path only if camera+encoder+decoder+metadata+preview+recording supported; provide correctly tone-mapped SDR virtual camera, not washed-out implicit conversion. Test 60 FPS, physical lens switching, continuous camera-side zoom, high-resolution recording, color controls, arbitrary rotation, hotkeys, presets, placeholder output during reconnect, additional devices and OS only after owner satisfied. No feature may introduce watermark, subscription or mandatory phone install.

## Decision record template

Problem / baseline evidence / candidate upstream / extra code and maintenance / security and licenses / experiment / acceptance threshold / outcome / owner approval / rollback. If no measurable benefit, retain simpler implementation.
