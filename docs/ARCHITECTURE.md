# Architecture — v1 conservative capture pipeline

## ADR-001: reuse official executable

Use the verified official scrcpy client/server as a subprocess. It handles Android Camera2/MediaCodec, ADB, packet timing, decoding and original recording. The desktop uses a dedicated V4L2 source handoff, accepting extra raw-frame copies for lower maintenance. Do not re-decode raw source in GStreamer or claim VA-API decoding is active in this architecture. Scrcpy controls its own decoder; hardware decode optimization belongs to a future direct-packet receiver unless upstream provides a verified supported option. Rust controls GStreamer and GTK. OBS and GNOME Snapshot are references/benchmarks, not runtime dependencies.

```
Redmi camera → scrcpy temporary server → USB or authenticated Wi-Fi ADB
  → official scrcpy client ┬→ encoded packets → original MKV (optional at launch)
                           ├→ decoded frames → MintCam Source V4L2
                           │   → GStreamer crop/flip/scale/format/fps → tee
                           │      ├→ MintCam Webcam V4L2 → browser
                           │      ├→ GTK processed preview (mirror only here)
                           │      └→ processed encoder/muxer → recording
                           └→ decoded mic audio → dedicated PipeWire null sink
                                  ├→ virtual source → meeting
                                  └→ GStreamer processed recording audio
```

A source preview branch before transforms is optional, bounded and disabled when not visible. No original recording passes through GStreamer. Camera-side zoom, capture orientation or crop affect original if used; desktop framing does not. Original refers to encoded source, not RAW/OEM. The phone server is temporarily pushed under `/data/local/tmp` and launched as shell via `app_process`; leave official cleanup enabled, no APK installation. Abnormal disconnect may require inspection; never delete a server belonging to another session. No permanent service or root.

## Session model and module boundaries

Start with `src/{main,diag,device,capture,media,transform,audio,recording,settings,ui}.rs` as needed. Separate pure transform model and process orchestration from native media. Add crates only when justified. State machine `Idle -> Discovering -> Connecting -> Running -> Stopping -> Idle`, with `Recovering` and `Failed` transitions. Recording is a separate state machine (`Off/Starting/Recording/Finalizing/Failed`) for each output, original tied to capture session. Keep child handles and owned resource IDs. One controller serializes commands/events, GTK main thread gets small state snapshots; bus watches communicate GStreamer ERROR/EOS/STATE_CHANGED; no raw frame transfer through GUI event channels.

Data contracts (Rust structs/enums, names illustrative): `Device{serial, transport, model, auth_state}`, `Capabilities{camera_modes, encoders, verified_profiles, mic, screen_off, versions}`, `CaptureConfig{serial,camera_id,width,height,fps,codec,bitrate,mic,original_path}`, `OutputConfig{width,height,fps,pixel_format,aspect_policy}`, `Transform{rect_normalized,rotation,flip_x,flip_y,preview_mirror}`, `SessionStatus{state,actual_caps,frame_age,recording,errors}`, `RecorderConfig{path,profile,audio}`. Each capability has status Unknown/Advertised/Verified/Failed plus evidence. Use explicit paths and typed arguments. Never parse a shell command supplied by user. Log command sans secrets.

## Virtual devices

Use two distinct v4l2loopback devices, e.g. `/dev/video20` source and `/dev/video21` output ONLY if free. Identify via driver/card label, verify no collision or other producer; resolve actual paths at runtime. The source may be visible to browsers; clearly label it `MintCam Source (internal)`; output `MintCam Webcam`. `exclusive_caps=1` can help Chromium, but behavior depends on loaded module and active producer. Check caps while producer running. Source and output must not alias. Never unload a module used by OBS or other apps. Use distro DKMS, signed module/MOK workflow if necessary; never disable Secure Boot. If loaded module lacks needed devices, use `v4l2loopback-ctl add` only if installed version supports correct options, otherwise user-approved setup at a safe time. No privileged GUI runtime.

## Capture command (candidate, validate pinned --help)

```bash
scrcpy --serial="$SERIAL" --video-source=camera --camera-id="$CAM_ID" \
  --camera-size=1920x1080 --camera-fps=30 --video-codec=h264 \
  --video-bit-rate=16M --v4l2-sink="$SOURCE_DEV" \
  --no-video-playback --no-audio
```

Add `--record=/absolute/path/unique.mkv` only when original recording is explicitly enabled. For phone mic replace `--no-audio` with `--audio-source=mic`, optionally tested `--audio-codec=opus`; keep audio playback enabled for routing. Do NOT use `--no-playback` for a mic-routing session. Verify option spelling and behavior against exact release; stop on unsupported settings. Record logs and actual caps; no silent resolution downgrade (offer tested fallback). Start media reader after scrcpy produces valid frames; monitor first frame timeout and frame age; use graceful shutdown (test SIGINT/normal close), reap child and finalize muxer; SIGKILL last resort. Source reconnect can restart capture, but new original segment requires explicit configured consent and unique name. Never overwrite files.

## GStreamer baseline

Prove with `gst-launch-1.0` then construct typed elements with gstreamer-rs. Candidate 1080p pipeline after source producer starts (check actual caps, elements, formats):

```bash
gst-launch-1.0 -e v4l2src device="$SOURCE_DEV" ! \
  queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 leaky=downstream ! \
  videocrop name=crop ! videoflip name=orient ! videoscale add-borders=true ! \
  videoconvert ! videorate ! \
  'video/x-raw,format=YUY2,width=1920,height=1080,framerate=30/1,pixel-aspect-ratio=1/1' ! \
  v4l2sink device="$OUTPUT_DEV" sync=false
```

This is a baseline, not a verified command on the target. YUY2/I420/NV12 compatibility must be tested, not assumed. Check colorimetry/range and preserve correct metadata; default SDR, no implicit HDR-to-SDR conversion. If input FPS lower, `videorate` duplication does not create sensor detail; count duplicates separately. Set output caps before output starts; prohibit runtime changes without explicit restart. Add `tee` after fixed caps, each branch separate bounded `queue`. Preview and webcam queues may drop old raw frames under load, never block archival stream; processed recorder queue bounded but non-leaky under normal load, fail visibly if recording cannot keep up rather than silently losing frames. Do not claim fixed caps alone prevent renegotiation stalls: stress test crop updates and use block/probe or alternative compositor if needed.

Use `gtk4paintablesink` with official plugin if available or build/pin compatible upstream plugin locally after approval. Prefer no custom renderer. Fallback for preview POC: official GStreamer sink in separate window; if final integrated preview requires fallback `appsink`/Gdk texture, bound queue and account for copies. For separate H/V flip plus rotation, compose separate `videoflip` instances or use verified combined orientation mapping; a single `method` cannot express independent changes arbitrarily. Use documented enum values from gst-inspect; no numeric magic.

## Framing math

Store crop in unrotated source coordinates normalized to [0,1]; map UI pointer through letterbox offsets and inverse preview mirror. Clamp edges, minimum crop dimensions, avoid zero area. Convert to source pixel bounds and align for chroma subsampling (even x/y and dimensions for 4:2:0; verify format). Represent actual aligned crop in UI. Transform order: crop -> rotate -> output flip(s) -> fit/fill scale -> output caps; preview mirror occurs after tee only. Use 90/270 dimension swap. Fit preserves aspect via borders, fill crops centered or user-panned to target ratio; unlocked crop retains arbitrary aspect and uses fit by default. No default stretch. Crop drag coalesce at frame rate; apply all four crop margins as one serialized transaction (test for intermediate invalid states). If renegotiation fails, keep last good settings, report and choose alternative upstream compositor/GL path only after proof. Unit-test mapping on portrait/landscape, odd dimensions, mirrored previews, bounds, zoom/pan and fit/fill. Digital zoom z retains roughly W/z × H/z; 4K 2× yields 1080p pixel geometry, not guaranteed equal optical detail. Sensor zoom is separate, may change capture and require restart.

## Audio and recording

Use PipeWire Pulse compatibility first. Create named null sink and if necessary a virtual source connected to its monitor using supported `module-virtual-source`/loopback; verify actual source visible to browser. Route scrcpy process only: test per-process `PULSE_SINK` with compatible SDL backend; otherwise identify exact sink-input by PID/properties and `pactl move-sink-input`. Never change default sink/source. Track owned module IDs. Verify no mic playback on speakers, no desktop audio contamination. Keep mic muted/off by default. If mute must apply to original recording, stop/restart mic capture or warn; muting Linux route does not necessarily mute scrcpy's independently muxed original audio. Never mislabel. Test mono/stereo and sample rate; choose 48 kHz if supported. Processed audio from monitor/virtual source with `pulsesrc`, `audioconvert`, `audioresample`, `volume`, bounded queues. Measure actual A/V sync; separate device clocks and V4L2 arrival timestamps may require offset/drift correction; do not invent device PTS at this layer.

Original MKV by scrcpy on launch, no extra encoding. MP4 export via stream copy only where codec/container compatible, never overwrite original. Processed recording uses GStreamer encoder (probe `vah264enc` or supported fallback `x264enc` with tested quality preset), parser, `matroskamux` or verified `splitmuxsink`, audio encoder such as `opusenc`. Use request pads and branch lifecycle: add branch while pipeline active via controlled pad block, sync state, request keyframe if supported, release block; stop by isolated EOS to recording branch and wait for mux completion, not global EOS. Alternative maintain separate recording pipeline using tested bounded handoff if branch EOS cannot be isolated reliably. Keep `.partial` paths or temp names, rename only after finalization and ffprobe/decode check as appropriate. On disk full fail only recording branch and notify; original subprocess recording error may end session, report. For reconnect preserve finalized segments and use new filenames. No automatic consent-free recording.

## Performance and failure policy

CPU-first transforms for baseline. Try VA-API for processed encoding only when actual render device, driver and element support it; test software vs VA quality/latency. GL/DMA-BUF only if profiling warrants; raw V4L2 path implies copies. Track frame age, queue levels, source vs output FPS, drops, CPU, RSS, disk and errors. Use bounded backoff (1/2/4/8 s, max attempts configurable) while active session explicitly permits reconnect. On signal loss stop or show unmistakable slate; never show stale live video as current. Stable output during reconnect via tested fallback source is optional; if not possible report camera interruption. Cleanup in reverse ownership order; unload only own audio modules, do not globally remove kernel devices. No new permissions without approval.
