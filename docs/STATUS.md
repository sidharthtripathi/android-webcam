# MintCam project status

The current product is a desktop virtual webcam with live framing. This document updates the original [handoff](README.md), including its [requirements](REQUIREMENTS.md), [architecture](ARCHITECTURE.md), [phase gates](IMPLEMENTATION_PLAN.md), and [test plan](TEST_PLAN.md). The original files remain the record of the recording-studio design. The [test report](../PHASE_1_REPORT.md) retains the results from those experiments.

## Where we stand

| Area | Status | What is in the app or still needed |
|---|---|---|
| Phase 0–1, host inventory and capture baseline | Verified on the reference setup | Mint 22.3 x86-64 and Redmi rear camera. USB H.264 at 1080p30 verified. Short USB lock/unlock verified in the baseline. The short 1440p recording and failed 4000×2256 attempts are historical evidence. |
| Phase 2, webcam and framing | Verified on the reference setup | Discord and browser received the processed feed. Crop, zoom, rotation, flips, fit/fill and reset are available. The desktop exposes one named 1080p30 webcam. |
| Phase 3, recordings and phone microphone | Outside the current product scope | Earlier experiments remain documented. The webcam app has no recording or phone microphone controls. |
| Phase 4, desktop and USB | Verified on the reference setup | Preview toggle, tray background streaming and restore, USB start/stop. The updated build selects the phone sensor by facing direction. |
| Wi-Fi discovery, pairing and manual addresses | Implemented, local tests passed | Uses Android's authenticated wireless debugging, mDNS discovery and ADB's six-digit pairing. Manual entry accepts the address and port from the phone. Real wireless playback, port changes and manual fallback require host validation. |
| Phase 5, reliability and broader device support | Partly implemented | The app finds the named webcam at any video device number, requests the camera by facing direction and tries 720p if 1080p produces no video. Webcam output stays fixed at 1080p30. Full camera capability enumeration, physical fallback tests, reconnect and address changes, other phone brands, long sessions, and measured performance remain open. |
| Phase 6, release and packaging | Installer built and inspected, host tests pending | A native Mint/Ubuntu x86-64 package includes the app menu launcher, verified phone server, graphical webcam setup and a one-shot boot service. The release built, the extracted executable ran, the server digest matched, and the launcher and service definition passed validation. Clean install, administrator prompt, reboot and uninstall are still to be tested. Public release also needs a project license decision and a fresh native dependency review. |

## Current capture design

MintCam launches the verified scrcpy 5.0.1 server temporarily on the selected phone. ADB carries one H.264 feed over USB or Wi-Fi to GStreamer, which decodes and frames it. The processed frames go to the GTK preview when enabled and to one V4L2 webcam. The earlier scrcpy CLI and two-device loopback remain useful for historical diagnostics. The webcam app uses the version-pinned elementary stream approved for the single-camera build.

Wi-Fi discovers Android's separate pairing and connection advertisements through ADB mDNS, with optional Avahi discovery where available. After the user pairs and selects the phone, the webcam uses the same capture pipeline as USB. Android chooses the ports and the user can enter either endpoint directly from the appropriate settings screen. MintCam leaves the shared ADB server running and removes only its own capture tunnel. Capture starts on user request. [ADB wireless architecture](https://android.googlesource.com/platform/packages/modules/adb/+/refs/heads/main/docs/dev/adb_wifi.md)

## Wi-Fi acceptance

- On the same LAN, unplug USB and verify discovery, first-time pairing, and a live Discord or browser feed. Change framing while the reader remains connected.
- Stop and restart using the existing pairing. Toggle Wireless debugging off and on and check discovery of the new connection port.
- Exercise both manual address fields on a LAN with blocked mDNS. Pairing and streaming should each use the address shown on its own Android settings screen.
- Drop and restore Wi-Fi during capture. Verify the webcam and capture resources close cleanly and the app can start a new session on request.
