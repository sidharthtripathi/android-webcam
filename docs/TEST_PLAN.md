# Diagnostics, benchmarks and acceptance tests

All hardware measurements are **NOT RUN** as of this handoff. Commands are templates, not proof. Confirm installed command flags with `--help` / `gst-inspect-1.0`; avoid running mutating commands until owner approves. Save environment and evidence for repeatability. Use non-sensitive test scenes, no work meetings or private content in logs. Do not upload footage by default.

## T00: read-only host inventory

```bash
cat /etc/os-release; uname -r; dpkg --print-architecture
printf 'session=%s\n' "$XDG_SESSION_TYPE"
lscpu; free -h; ls -l /dev/dri /dev/video* 2>/dev/null
lsusb -t; v4l2-ctl --list-devices
modinfo v4l2loopback; dkms status; mokutil --sb-state
pkg-config --modversion gtk4 gstreamer-1.0 gstreamer-video-1.0
scrcpy --version; adb version; ffmpeg -version; gst-launch-1.0 --version
vainfo; pactl info; pactl list short sinks; pactl list short sources
for e in v4l2src v4l2sink videocrop videoflip videoscale videoconvert videorate \
  queue tee gtk4paintablesink matroskamux h264parse opusenc pulsesrc \
  vah264enc x264enc vapostproc; do
  gst-inspect-1.0 "$e" >/dev/null 2>&1 && echo "$e OK" || echo "$e MISSING"
done
```

Interpret actual VA entrypoints, not merely `ffmpeg -hwaccels` list. `vainfo --display drm --device /dev/dri/renderD128` is an optional explicit device probe if that node exists. USB tree speed is negotiated link class, not measured throughput. Record installed versions and source paths. No root needed for normal diagnostics.

## T01: phone and capture discovery

Enable Developer Options and USB debugging manually; use data cable and accept only own workstation authorization. Select exact serial from `adb devices -l`; do not publish serial. Set `SERIAL` locally. Use verified `scrcpy` executable.

```bash
adb devices -l
adb -s "$SERIAL" shell getprop ro.product.model
adb -s "$SERIAL" shell getprop ro.product.device
adb -s "$SERIAL" shell getprop ro.soc.model
adb -s "$SERIAL" shell getprop ro.build.version.release
adb -s "$SERIAL" shell getprop ro.build.version.sdk
adb -s "$SERIAL" shell getprop ro.build.version.incremental
scrcpy --help
scrcpy --serial="$SERIAL" --list-cameras
scrcpy --serial="$SERIAL" --list-camera-sizes
scrcpy --serial="$SERIAL" --list-encoders
```

Check whether list modes need additional flags for pinned version; store logs. Optionally compare `adb -s "$SERIAL" shell pm list packages -3 | sort` before and after official session, plus inspect relevant server process/cleanup without terminating other sessions. User verifies no new phone app. No diagnostic APK. `dumpsys media.camera` and `dumpsys thermalservice` may provide additional info if permitted; redact sensitive details and treat unsupported output as unknown.

## T02: approved temporary virtual device setup

Inspect `/dev/video*`, loaded module, other applications and permissions first. Only on an unloaded module with free IDs, and after approval, candidate:

```bash
sudo modprobe v4l2loopback devices=2 video_nr=20,21 \
  card_label="MintCam Source (internal),MintCam Webcam" exclusive_caps=1,1
v4l2-ctl --list-devices
```

If already loaded, use version-supported dynamic addition only after approval or arrange safe manual setup. Do not remove existing devices or unload active module. Set `SOURCE_DEV` and `OUTPUT_DEV` from observed labels. Check actual caps with producer active (`v4l2-ctl -d "$SOURCE_DEV" --all`, `--list-formats-ext`). Check permissions and DKMS/MOK if failed.

## T03: original capture and webcam source

Select actual `CAM_ID`. Use a unique file in a private test folder. Candidate command:

```bash
scrcpy --serial="$SERIAL" --video-source=camera --camera-id="$CAM_ID" \
 --camera-size=1920x1080 --camera-fps=30 --video-codec=h264 \
 --video-bit-rate=16M --v4l2-sink="$SOURCE_DEV" --no-video-playback \
 --no-audio --record=baseline-unique.mkv
```

Stop gracefully (test Ctrl+C or upstream-supported shutdown); inspect output:

```bash
ffprobe -v error -show_format -show_streams -of json baseline-unique.mkv
ffmpeg -v error -i baseline-unique.mkv -map 0:v:0 -f null -
```

Repeat with mic source replacing `--no-audio` (see T06). Validate actual resolution, FPS, codec/profile, frame count, duration, bitrate, audio tracks, decode errors and source orientation. Scrcpy recording is packet muxing per upstream architecture; don't infer bit-exact capture just from ffprobe. If using remux export, compare decoded frame hashes before/after stream copy using same decoder/format. No silent fallback; log requested vs negotiated mode. Record a real clip, not synthetic data, to claim device success.

## T04: quality ladder and stock reference

Mount phone, clean lens, use same rear main lens, same framing/distance, lighting and resolution/FPS as closely as possible. Capture stock camera and scrcpy sequentially (not assumed concurrent) with daylight/fine printed text, indoor face/skin texture, low light, high-contrast scene and controlled moving subject. Record stock HDR/stabilization and exposure settings; use SDR comparable modes first. Repeat 3 times, alternate order and monitor heat. Review crops at native resolution, edge detail, noise, color, motion blur, compression artifacts, highlights, focus/exposure hunting. Record measured file bitrate and subjective blinded pair preference where feasible. PSNR/SSIM/VMAF are useful only for aligned identical source vs transformed/transcoded versions, not unaligned separate stock-camera takes. No invented score or OEM parity claim.

| Candidate | Resolution/FPS | Codec/bitrate request | Transport |
|---|---|---|---|
| A | 1080p30 | H.264 8/16/24 Mbps | USB |
| B | 1080p30 | HEVC 12/20 Mbps | USB |
| C | 4K30 if exposed | H.264 32/48/60 Mbps | USB |
| D | 4K30 if exposed | HEVC 24/40/60 Mbps | USB |
| E | 1080p60 or 4K60 if exposed | appropriate tested bitrate | USB |
| F | winner of A-D | same requested settings | authenticated Wi-Fi |

These are starting test values, not device guarantees. Skip unsupported modes with reason. Test short clips first, then run 30-60 min winners; watch thermal status/battery, dropped frames and bitrate. Use no phone-side crop for original quality comparison. Highest useful sustained quality wins, not highest nominal number. 60 Mbps ≈27 GB/hour excluding audio/overhead; 16 Mbps ≈7.2 GB/hour. Check free storage.

## T05: wireless and screen-off

Manually enable Android Wireless debugging on trusted local network. On verified compatible ADB, `adb pair IP:PAIR_PORT` (enter code interactively, never log it); `adb connect IP:CONNECT_PORT` if not auto-discovered. Pairing and connection ports may differ. `adb devices -l`, select wireless serial explicitly. No legacy port 5555 or public exposure. Compare same capture settings USB vs Wi-Fi, note reconnect and frame integrity; disable wireless debugging/revoke pairing when desired. Do not auto-change device settings.

Test display on, manually locked screen, timeout/sleep, and documented scrcpy display-off option only if supported in camera mode by pinned release. Verify moving test target and audio for each, not just an open process. Test 5 min then 30 min; record actual screen state, privacy indicator, FPS/temperature, recovery on unlock. If unsupported, label device limitation and offer screen-on alternative; do not bypass policy. Screen off does not mean camera off.

## T06: audio route

After approval and checking no name collision, create temporary owned null sink:

```bash
MID=$(pactl load-module module-null-sink sink_name=mintcam_phone \
 sink_properties=device.description=MintCam_Phone_Audio)
pactl list short sinks; pactl list short sources
```

Start scrcpy with mic capture and audio playback enabled, try per-process `PULSE_SINK=mintcam_phone` (verify SDL backend; do not assume). Inspect `pactl list sink-inputs`; identify exact process, if necessary `pactl move-sink-input INPUT_ID mintcam_phone`. Test source `mintcam_phone.monitor` and whether browser sees it; if not, test upstream virtual-source/loopback module for named mic using installed version supported parameters. Track module IDs. No global defaults changes. Record local audio test with `pulsesrc` or `parecord --device=mintcam_phone.monitor`; check silence when intended, mic-only test, speaker audio isolation, gain and clipping. Use claps/visible LED with audio event at start/end; measure A/V offset and drift from frames and waveform. Mute virtual route separately from original recording mic, verify both labels. After stopping session, unload only own modules `pactl unload-module "$MID"` (virtual source first if created). Preserve unrelated audio routing.

## T07: transforms, fixed output and browser

First synthetic source using `videotestsrc is-live=true`; use ARCHITECTURE.md candidate pipeline and distinct devices. Then real source. Validate asymmetric target and pixel-coordinate expected crop with unit and pipeline tests. Test unlocked arbitrary aspect, locked rectangle, pan, zoom 1–4x (and smaller crop if user wants), rotate, horizontal/vertical flip combinations, mirror-only preview, reset, fit/fill, portrait, odd boundaries, rapid drag. Output 1920x1080 30 FPS remains negotiated throughout. Measure caps change events, freezes, actual FPS, duplicate frames. Test Chrome/Meet camera selection and local recording; test Teams/Zoom if installed, otherwise NOT RUN. Do not claim network call quality equals local source. Crop should never affect original file.

## T08: recording and recovery

Start with webcam active; start/stop processed recording repeatedly, including audio and transform changes. Original session recording on/off tested at launch. Simultaneous outputs, verify playable files and original uncropped. Test independent original start/stop as known CLI limitation, not pass. Test disconnect, graceful stop, abrupt termination, disk limit in isolated temporary test directory (do not fill real disk), invalid destination, denied permissions, USB unplug/replug, Wi-Fi drop, phone camera busy. Confirm no misleading stale live image, bounded reconnect, no unexpected recording restart, no other device modified, file finalization/recovery and no leaked child process. Test app close with recording active prompts appropriately.

## T09: performance protocol

Use same verified source, output mode, cable/network, room/lighting, recording config. Compare stock scrcpy-only raw virtual camera, optional OBS transform reference, and MintCam. Warm up 5 min, run 3 short repetitions plus 60-minute stability test. Use `pidstat` or equivalent for entire process group (scrcpy + MintCam + relevant media workload); normalize CPU to total logical CPU capacity, record per-process as well. `intel_gpu_top` if available and approved, record driver/usage; `ps`/RSS at intervals. Capture queue levels and frame timestamp counters; distinguish capture drops, intentional queue drops, `videorate` duplicates and recording loss. Measure glass-to-glass by filming moving timer/LED and actual display simultaneously with independent high-speed camera; calculate median/p95 with frame-count uncertainty. If no measuring equipment, report NOT RUN or clearly label approximate software-only latency (not comparable). Record thermal/battery snapshots and ambient conditions. Compare transformed recording software/VA encoder at comparable quality, not bitrate alone. Ensure recorded duration matches elapsed time, no growing memory trend after warmup.

| Metric | Proposed gate | Actual |
|---|---|---|
| USB preview latency median/p95 | <=120/180 ms | NOT RUN |
| Unexplained drops 1080p30 | <0.1% | NOT RUN |
| Webcam CPU (total capacity) | <=20% average | NOT RUN |
| Framing response | <=2 output frames after debounce | NOT RUN |
| A/V drift | <=50 ms over 30 min | NOT RUN |
| Continuous session | 60 min, no crash | NOT RUN |
| Original desktop reencode | none | NOT RUN |
| Output caps during transforms | unchanged, no consumer reopen | NOT RUN |
| Screen-off Redmi | verify or report unsupported | NOT RUN |
| No Android install / root | required | NOT RUN |

Report failures honestly; targets can be revised only with owner approval. Store evidence with timestamp, git commit, version, test ID, configuration, expected/actual and command/exit status. Hardware unavailable is BLOCKED/NOT RUN, never PASS. Synthetic CI is not device validation.
