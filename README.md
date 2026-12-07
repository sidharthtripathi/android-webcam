# MintCam

Use the Redmi's rear or front camera as **MintCam Webcam** on Linux Mint. The desktop app provides live crop, digital zoom, rotation, horizontal and vertical flip, fit, and fill.

## Use the webcam

1. Connect the phone with a USB data cable and authorize USB debugging.
2. From the project directory, run `./scripts/mintcam-studio`.
3. Click **Start USB**, then select **MintCam Webcam** in the camera settings of the app you want to use.
4. Adjust the image in MintCam. Click **Stop** when you are finished.

Turn off **Show preview** to pause the preview while the webcam keeps streaming. Turn it back on to select a crop. Use **Hide to tray** or close the window to keep streaming in the background when a tray is available. Click the tray camera icon to reopen the window. **Quit** stops the webcam and exits.

To crop, click **Select crop** and drag a rectangle over the preview. **Fit** preserves the entire crop and adds borders as needed. **Fill** trims the image to fill the webcam frame. **Reset** restores the full image. The webcam outputs 1920×1080 YUY2 at 30 fps.

MintCam remembers your selected phone camera. Framing starts from the default position each session.

The desktop app receives H.264 over USB and publishes one Linux camera device. If Discord or your browser still lists **MintCam Source (internal)**, remove the old two-device setup using the migration below.

## Build and first-time setup

Tested with Linux Mint 22.3 x86_64, GTK 4.14.5, GStreamer 1.24.2, and Rust 1.75. The build uses the distro GTK4 and GStreamer development headers. The host also needs ADB, V4L2 tools, the matching kernel loopback module, and GStreamer’s `h264parse` and `avdec_h264` elements.

    cargo build --locked --features studio
    ./scripts/setup-scrcpy

For a fresh loopback setup, check `v4l2-ctl --list-devices` and confirm that video number 21 is free and the module is unloaded. Run the following from the Mint desktop terminal.

    sudo modprobe v4l2loopback devices=1 video_nr=21 \
      card_label="MintCam Webcam" exclusive_caps=1 max_buffers=4

To migrate the previous MintCam two-device setup, quit MintCam and close any camera previews. If the loopback module is serving only the old MintCam devices, run `sudo modprobe -r v4l2loopback` and then run the single-device command above. Reopen Discord or the browser if it still has the old device list.

To check the window with a generated image, run `./scripts/mintcam-studio --synthetic`.

The [test report](PHASE_1_REPORT.md) and [original engineering handoff](docs/README.md) retain the evidence from earlier capture and recording experiments. The original scope in the handoff predates the webcam-only desktop build.
