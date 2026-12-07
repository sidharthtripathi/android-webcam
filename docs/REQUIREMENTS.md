# Requirements

## Scope and priorities

P0: quality and integrity of original stream, stable virtual camera, no Android install, free local operation. P1: low latency, reliable microphone and processed recording, interactive framing, USB/Wi-Fi. P2: polished GUI, packaging, performance optimization. All priorities are subject to hardware gates, not excuses to fake success.

Target Linux Mint 22.3 Cinnamon, x86_64, Intel i5-14400, 16 GB RAM; integrated graphics availability unknown. Redmi HyperOS 3 Android 15; exact model, camera modes and USB link unknown. No native Android UVC webcam support. Do not generalize to other devices yet.

| ID | Requirement | Acceptance / caveat |
|---|---|---|
| R01 | Direct phone camera, not screen | Explicit scrcpy camera source; no Android app installed or root; verified package list unchanged in controlled test |
| R02 | USB and authenticated Wi-Fi | Explicit serial selection; Android 15 pairing; no automatic port 5555 enabling |
| R03 | Highest sustainable source mode | Enumerate camera IDs/sizes/encoders and verify real captures; expose tested resolutions, FPS, codec, bitrate; 4K/60 optional if proven |
| R04 | Virtual webcam | Stable named output; 1080p30 SDR default if supported, 720p30 fallback; Chrome/Meet tested; no watermark |
| R05 | Free-form crop and zoom | Drag rectangle with handles, lock/unlock ratio, pan, continuous digital zoom, reset, fit/fill; no payment or arbitrary artificial zoom restriction; warn on upscaling |
| R06 | Rotation and flipping | 0/90/180/270 plus H/V flip; independent preview mirror; arbitrary angle future unless easy and verified |
| R07 | Live controls | No device reopen/restart for desktop framing, fixed output width/height/format/FPS, no stretching by default |
| R08 | Original recording | scrcpy muxes phone-encoded packets to file; no desktop reencode or desktop crop; audio optional, explicit consent; session-scoped in v1 |
| R09 | Processed recording | Start/stop independently of webcam, use actual framed output or clearly labeled separate recording profile; audio optional; original and processed simultaneously when tested |
| R10 | Phone microphone | Explicit mic selection; dedicated virtual mic; verify input isolation, silence on mute, no speaker feedback or global default changes |
| R11 | Screen off | Test physical lock/display off and reconnect on HyperOS; expose status and honest fallback if unsupported; never claim success from screen-mirroring flag alone |
| R12 | Reliability | Bounded reconnect with visible status, no silent recording restart, close files and preserve recoverable partials, no lingering capture on disconnect |
| R13 | Privacy | Local-only, explicit start/stop, visible mic/camera/recording indicators, minimal redacted logs, no capture at startup |
| R14 | Native GUI | Device and camera picker, source/output settings, dual preview or toggle, drag crop, audio meter, recording status, diagnostics, profile persistence and actionable errors |
| R15 | Distribution | Native .deb for baseline Mint, system dependencies, normal unprivileged runtime, explicit one-time privileged setup, documented uninstall |

## UX contract

Main window: connection selector and state; source resolution/FPS/codec/bitrate and camera ID; source view with crop handles and processed view; webcam profile; fit/fill toggle; independent preview mirror; rotation and flips; zoom/pan; reset framing; mic meter/mute; original record option before session start and independent processed Record/Stop; elapsed time and disk space; error banner; settings. Device-side settings that require restart are explicitly marked. Do not fake seamless lens or camera mode switching. Original recording enabled before start, with user-selected path. If requested during live session show restart confirmation or defer to next session. Never silently archive a whole meeting to implement this feature. If independent original recording is a must-have, escalate future backend gate.

Default initial profile is rear main camera (verify ID), H.264, 1080p30, 16 Mbps test starting point, SDR, no original recording, mic off, USB, 1080p30 processed output (720p fallback). Quality profile may be 4K30 H.264/HEVC 40–60 Mbps after benchmark. Bitrate settings are requests, not guarantees. No forced HDR/beauty/sharpening. User-selected output shape preserves aspect unless explicit stretch mode is later approved.

## Proposed performance gates (not measured)

See TEST_PLAN.md: 60-minute session; under 0.1% unexplained dropped frames at 1080p30; USB local median <=120 ms and p95 <=180 ms; crop response within two output frames after debounce; A/V drift <=50 ms over 30 min; application group average CPU <=20% of total logical CPU capacity at 1080p30 webcam-only; no growing queue or RSS trend after warmup. Record actual values and revise goals transparently if device cannot meet them. Measure conferencing independently; meeting service controls its own compression.

## Non-goals

Installed Android app, OEM camera reverse engineering, broad Android support, cross-platform desktop, web streaming, remote Internet exposure, AI enhancement, virtual backgrounds, custom codec/kernel driver, custom ADB protocol, mandatory OBS, mandatory private scrcpy protocol. Future work does not override these constraints.
