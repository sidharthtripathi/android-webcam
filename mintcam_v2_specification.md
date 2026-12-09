# MintCam v2 Product Specification

## 1. Overview & Goal
MintCam turns an Android phone (Android 12+) into a local virtual webcam without requiring any companion Android app, cloud account, or terminal commands.

The v2 release focuses on a **zero-terminal, consumer-friendly Linux `.deb` experience** (Ubuntu, Linux Mint, Debian) built on a cross-platform architecture ready for Windows in v2.1.

### Core Principles
- **No companion Android app:** Continues using ADB + pinned `scrcpy-server` (video-only, no audio/remote control in v2.0).
- **Zero-terminal UX:** Every setup, pairing, and virtual-webcam repair flow happens inside the GUI (using `pkexec` only when kernel loopback setup/repair is needed).
- **Single active camera, saved multi-phone roster:** Users can save multiple USB and Wi-Fi phones and switch between them, with one phone streaming to `MintCam Webcam` at a time.
- **100% local:** Zero cloud relays, accounts, telemetry, or recurring API costs.

---

## 2. Target Platform & Requirements
- **v2.0 Target OS:** Debian-based Linux (`amd64` `.deb` for Ubuntu, Linux Mint, Debian).
- **v2.1 Planned OS:** Windows 10/11 (`.msi` / `.exe`), reusing the Tauri UI and Rust core.
- **Phone Requirements:** Android 12 or newer (upstream `scrcpy` camera capture requirement).
  - **USB:** Data-capable USB cable + USB Debugging enabled.
  - **Wi-Fi:** Same local network + Wireless Debugging enabled.

---

## 3. User Flows

### 3.1 First-Run & Empty State
1. User launches MintCam.
2. If the `MintCam Webcam` V4L2 loopback device is missing or unusable, a non-blocking banner offers a one-click **"Set Up Virtual Webcam"** button (runs privileged repair helper via `pkexec`).
3. Main screen displays a clear primary CTA: **"Add Phone"**.

### 3.2 Guided "Add Phone" Wizard
Clicking **Add Phone** opens a step-by-step modal with two paths: **USB** or **Wi-Fi**.

#### Path A: Add via USB
1. **Instructions:** Short visual steps to enable *Developer Options* → *USB Debugging* and plug in the cable.
2. **Check Connection CTA:** User clicks **"Check Connection"**.
3. **Explicit State Feedback:** MintCam probes ADB and displays one of four actionable states:
   - *Not Detected:* Prompt to check cable (data vs. charge-only) and USB Debugging toggle.
   - *Authorization Pending (`unauthorized`):* Prompt to unlock the phone, check "Always allow from this computer", and tap **Allow** on the Android popup. Auto-polls until authorized.
   - *Offline:* Prompt to unplug/replug or toggle USB Debugging.
   - *Ready:* Displays detected device model, lets the user assign a friendly name (e.g., "Pixel 8 Desk"), and saves it to the roster.

#### Path B: Add via Wi-Fi
1. **Instructions:** Short steps to enable *Wireless Debugging* on Android (with a tip to enable *"Always allow on this network"* and add the Quick Settings tile for one-tap daily use).
2. **Primary Pairing — QR Code (Zero Typing):**
   - MintCam generates an AOSP-format QR code (`WIFI:T:ADB;S:<service>;P:<pass>;;`) and listens on mDNS for `_adb-tls-pairing._tcp`.
   - User taps **"Pair device with QR code"** on Android and scans the screen.
3. **Fallback Pairing — 6-Digit Code:**
   - If mDNS is blocked or the user prefers manual entry, they can switch to **"Pair with 6-digit code"** and enter the pairing `IP:port` and 6-digit code shown on Android.
4. **Connect & Save:**
   - Once paired, MintCam discovers the active `_adb-tls-connect._tcp` endpoint (or accepts manual `IP:port`), verifies connection, and saves the phone's identity, friendly name, and last known IP.

### 3.3 Plug-and-Play Reconnect (Saved Roster)
- **USB:** Plugging in a saved phone matches its stable ADB serial and marks it **Ready** immediately.
- **Wi-Fi (3-Tier Resolution):**
  1. **Auto-discover (mDNS):** Watches `_adb-tls-connect._tcp` to resolve the phone's randomized port automatically.
  2. **Targeted Fallback (IP Autofill):** If mDNS is unavailable on the LAN, MintCam autofills the phone's last saved IP and asks only for the current 5-digit port shown on Android's Wireless Debugging screen.
  3. **Manual Override:** User can enter any `IP:port` directly; manually connected phones remain visible and selectable in the roster even if mDNS misses their advertisement.

### 3.4 Active Camera Controls & Framing
When a saved phone is selected and started:
- **Camera Facing:** Switch between Rear and Front camera.
- **Live Preview:** 640×360 preview inside the app window.
  - **Preview Toggle (On/Off):** Turning preview off stops preview frame encoding/rendering to save CPU/GPU while keeping the `MintCam Webcam` virtual output live.
- **Framing Controls (persisted per saved phone):**
  - **Interactive Crop:** Drag-to-crop overlay directly on the preview + Reset Crop.
  - **Digital Zoom:** Smooth slider (1.0× to max supported zoom).
  - **Rotate:** 0°, 90°, 180°, 270°.
  - **Flip:** Horizontal and Vertical toggles.
  - **Aspect Mode:** Fit vs. Fill.
- **System Tray:** Optional minimize-to-tray when a StatusNotifier watcher is present; pauses preview rendering while hidden.

---

## 4. Reliability & Audit Defect Fixes (Mandatory for v2.0)
The following defects from `AUDIT.md` must be resolved in v2.0:
1. **Accurate 720p Fallback:** Only fall back from 1080p to 720p when the phone camera/capture startup fails to deliver frames. Do *not* trigger 720p fallback or blame the phone when a GStreamer plugin is missing or the V4L2 output device fails.
2. **Wi-Fi Picker Persistence:** Retain authorized manually connected numeric `IP:port` devices in the UI even when ADB/Avahi mDNS does not report a matching advertisement.
3. **Truthful Framing Feedback:** Never report "Crop applied" if a framing update was dropped. Framing updates must use a latest-value coalescing channel or acknowledged command response.
4. **Real Webcam Health Check:** Determine repair-button visibility by verifying the V4L2 loopback node can actually be opened and configured for output—not just by checking a sysfs label match.
5. **Packaging & Licensing:**
   - Include `x264enc` (`gstreamer1.0-plugins-ugly`) in dev/test dependency documentation and CI/build checks.
   - Add a tracked `LICENSE` file for MintCam and a proper Debian `copyright` file alongside the upstream `scrcpy` license.

---

## 5. Non-Goals for v2.0
- Companion Android app.
- Simultaneous multi-camera streaming (multiple virtual webcams at once).
- Phone microphone / audio routing.
- Advanced hardware camera controls (lens selection, manual exposure, torch).
- Windows virtual camera driver (deferred to v2.1; backend traits will be designed for it now).