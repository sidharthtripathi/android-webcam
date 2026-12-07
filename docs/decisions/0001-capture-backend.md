# 0001 Use official scrcpy for the Phase 1 baseline

**Status** Adopted for implementation. Hardware acceptance and owner review pending.

Use the pinned official scrcpy client and its matching temporary server with explicit ADB device selection. Camera mode gives scrcpy the phone's encoded stream. The client muxes that stream into an original MKV when recording is requested. With an approved dedicated V4L2 loopback, it can also decode the same stream as a webcam source. [Camera mode](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/camera.md) · [Recording](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/recording.md) · [V4L2](https://github.com/Genymobile/scrcpy/blob/v5.0.1/doc/v4l2.md)

Start with a headless 20-second recording. This verifies the direct camera and phone encoder independently of kernel loopback setup. Add the loopback and microphone in separate runs before combining them. The script makes mic capture explicit and creates each recording under a unique directory.

Original recording is chosen when the capture process starts. Restarting it mid-session would interrupt the live source. Revisit that tradeoff with the owner if independent original recording becomes necessary or measurements justify a direct receiver. The separate loopback adds a decoded-frame handoff for later transforms.

Measure screen lock and display timeout manually. The pinned CLI requires device control for `--turn-screen-off`, while the baseline uses `--no-control`. The CLI's FPS counter also requires video playback. Use recorded frame timing and V4L2 observations for the headless run. [Pinned CLI validation](https://github.com/Genymobile/scrcpy/blob/v5.0.1/app/src/cli.c)

Pending evidence includes real Camera2 modes, sustained USB recording and loopback, playable original with and without audio, stock-camera comparison, Wi-Fi, audio isolation, and resource measurements. [Phase 1 report](../../PHASE_1_REPORT.md)
