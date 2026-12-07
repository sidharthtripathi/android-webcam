# Implementation plan and gates

Only phases 0 and 1 are initially authorized. Stop at gate 1 and give the owner the real report; progress after approval. Each phase produces running code or test scripts, evidence, and a scoped commit. Keep existing user code intact.

| Phase | Deliverables | Exit gate |
|---|---|---|
| 0: inventory | Minimal Rust CLI `mintcam diag`, machine-readable JSON and redacted human report; scripts for optional interactive probes; dependency lock draft | Exact model/build, tools, device permissions, camera advertised modes, native libs and hardware status identified or marked blocked |
| 1: official baseline | Verified scrcpy; raw loopback POC; original recording with/without mic; USB/Wi-Fi, screen-off tests; compare stock camera; baseline report | At least stable 1080p30 or documented best viable mode, playable original, baseline latency and CPU, no APK, actual limitations; owner approves architecture |
| 2: media pipeline | Synthetic then real `v4l2src` -> transform -> output loopback; distinct devices, stable caps, CLI controls | Browser can select output; arbitrary framing and fixed caps tested; no output restart from transform |
| 3: audio & recordings | Per-process virtual mic, mute semantics, processed start/stop while webcam continues, original session option, recovery tests | Real mic isolation, A/V sync, both recordings validated; disk errors do not silently corrupt data |
| 4: Rust GTK GUI | Device discovery, profile chooser, source/processed preview, crop drag and handles, mic/record controls, status, persistence | Full workflow without terminal after one-time setup; keyboard accessible controls and accurate warnings |
| 5: hardening & optimization | Long tests, performance profile, reconnect and clean shutdown, CPU/VA-API comparison, diagnostics export | TEST_PLAN mandatory cases pass or deviations explicitly accepted; no fabricated results |
| 6: package | Native .deb, licenses, setup and uninstall, user guide | Fresh install and uninstall verified on Mint target; signed/pinned artifacts and reproducible build |

## Phase 0 tasks

- Inspect repository, git status, installed versions, `/dev/video*`, `/dev/dri`, `pactl`, kernel, DKMS and GStreamer. No mutations by default. Detect missing tools with useful messages.
- `adb devices -l` and explicit selected serial. Handle zero/multiple/unauthorized/offline devices; user must approve phone prompt. Never run commands on ambiguous device. Read only model/build and permitted camera enumeration; no phone package install.
- Probe scrcpy --help and release integrity, collect camera IDs, sizes, encoders. Mark advertised capabilities; cannot infer active hardware from enumeration. Record actual commands, output/error and exit status; redact serial/IP in shared report. Save raw logs locally if user approves.
- Start pure Rust tests for argument construction, timeout, state transitions, capability status, crop geometry. Build only needed CLI; no premature multi-crate architecture.

## Phase 1 tasks

Use TEST_PLAN.md exact command templates after verifying local prerequisites. Establish stock-camera reference clips (user action), scrcpy original 1080p, high resolution candidate, H.264/HEVC bitrate sweeps, mic and V4L2 simultaneous, USB vs authenticated Wi-Fi. Use named dedicated devices only after approval. Compare original files using ffprobe and controlled visual scenes. Record frame drops, quality, temperatures and A/V sync, CPU and latency where actually measurable. Evaluate screen locked vs display off independently. Produce `PHASE_1_REPORT.md` with:

```
Environment/version/digest:
Test ID | command/config | actual outcome | evidence path | PASS/FAIL/BLOCKED/NOT RUN
Best verified source profile:
Known quality gap to stock camera:
Screen-off and audio behavior:
Resource measurements and limitations:
Decision: retain CLI / investigate alternative with justification
Remaining blockers and proposed next work:
```

Do not start phase 2 without owner review. If 4K not exposed, continue only with accepted best source. If stock scrcpy cannot capture with screen off, report; do not disable security or install phone app. If mic routing fails, identify cause and test upstream alternatives, not random scripts. If original recording independent start/stop is required immediately, stock CLI may not suffice; consult FUTURE_WORK.md before coding.

## Engineering details for later phases

- Phase 2: test synthetic colored/asymmetric pattern; assert crop and orientation pixels with offline samples; test a range of live changes, caps events and browser behavior. Integrate real source only after stable synthetic pipeline. Keep source resolution independent from output. Implement fixed-caps and fit/fill rules.
- Phase 3: isolate recording branch lifecycle; use EOS per branch, timeout, unique output names and recovery. Test record toggling and disk-space failure without affecting meeting output. Validate source timestamp drift, monitor mute and original audio caveat. Build no bespoke encoder.
- Phase 4: GTK state machine, non-blocking operations, user-visible source/output/mic/record states. Save profiles locally, no automatic capture on launch. Show crop pixel size and warning when upscaling. No fake live metrics.
- Phase 5: benchmark official scrcpy-only and scrcpy+OBS as references if available; compare same input mode/output caps. Optimize only measured bottlenecks. GPU acceleration may increase copies in this design; benchmark before enabling. Test source format and color metadata, 60-minute use, wireless loss, lock/unlock, camera privacy controls and graceful stop.
- Phase 6: README user guide with debugging authorization, wireless pairing and revocation, setup, dependencies, data path, limitations and uninstall. Report known issues honestly. Package only licensed and verified artifacts.
