# MintCam

Use an Android phone camera as **MintCam Webcam** on Linux Mint. The desktop app provides live crop, digital zoom, rotation, horizontal and vertical flip, fit, and fill. The Redmi rear camera is the verified reference device.

## Install on Mint or Ubuntu

The local package targets Linux Mint 22 and Ubuntu 24.04 on 64-bit Intel or AMD PCs. It needs an Android 12 or newer phone. Install the `.deb` with your software installer, or run `sudo apt install ./dist/mintcam_0.1.0_amd64.deb` from the checkout. Open **MintCam** from the app menu and click **Set up webcam** once. Linux asks for administrator approval to create the virtual webcam and prepare it at future boots. Camera settings and everyday capture run without administrator access.

To build the package from source, install the developer dependencies below and run `./scripts/build-deb`. To uninstall the package, run `sudo apt remove mintcam`. This disables MintCam's boot setup.

## Use the webcam

1. Open **MintCam** from the app menu. For the source checkout, run `./scripts/mintcam-studio` from the project directory.
2. For USB, connect the phone with a data cable, approve USB debugging, and click **Start USB**. For wireless use, follow the Wi-Fi steps below.
3. Select **MintCam Webcam** in the camera settings of the app you want to use. Adjust the image in MintCam, then click **Stop** when you are finished.

### Wi-Fi

1. Put the computer and phone on the same network. On the phone, open **Developer options → Wireless debugging**, switch it on, and approve the network if Android asks.
2. In MintCam, click **Wi-Fi…**. The app looks for phones on the local network. If this is your first connection, tap **Pair device with pairing code** on the phone. Open **Pair a new phone** in MintCam, enter those six digits, and click **Pair phone**.
3. Select the phone and click **Start camera**. Android remembers the pairing. The next time, open **Wi-Fi…**, select the phone, and start.

If discovery is unavailable, enter the address and port from the phone's pairing screen in **Pair a new phone**. After pairing, use **Enter address manually** and type the address and port shown on the main **Wireless debugging** screen. Android can change the connection port, so use the values currently shown on the phone. To revoke access, forget the computer under **Paired devices** on the phone. [Android wireless debugging](https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi)

Turn off **Show preview** to pause the preview while the webcam keeps streaming. Turn it back on to select a crop. Use **Hide to tray** or close the window to keep streaming in the background when a tray is available. Click the tray camera icon to reopen the window. **Quit** stops the webcam and exits.

To crop, click **Select crop** and drag a rectangle over the preview. **Fit** preserves the entire crop and adds borders as needed. **Fill** trims the image to fill the webcam frame. **Reset** restores the full image. The webcam outputs 1920×1080 YUY2 at 30 fps.

MintCam asks Android for the selected front or rear camera. If 1080p video fails to start, it tries 720p once and scales that feed to the same webcam output. The status shows when the 720p source is in use.

MintCam remembers your selected phone camera. Framing starts from the default position each session.

The desktop app receives H.264 over USB or Wi-Fi and publishes one Linux camera device. If Discord or your browser still lists **MintCam Source (internal)**, remove the old two-device setup using the migration below.

## Build and first-time setup

Tested with Linux Mint 22.3 x86_64, GTK 4.14.5, GStreamer 1.24.2, and Rust 1.75. The build uses the distro GTK4 and GStreamer development headers. The host also needs ADB, V4L2 tools, the matching kernel loopback module, and GStreamer’s `h264parse` and `avdec_h264` elements.

    cargo build --locked --features studio
    ./scripts/setup-scrcpy

Quit MintCam and close any camera previews before setting up or replacing the old two-device configuration. From the project directory, run `sudo ./scripts/setup-webcam`. It creates one device named **MintCam Webcam**, preferring number 21 when free. It can replace a loaded configuration that contains only MintCam devices. Reopen Discord or the browser if it still has the old device list.

To check the window with a generated image, run `./scripts/mintcam-studio --synthetic`.

See [current project status](docs/STATUS.md) for verified features, outstanding tests, and release work. The [test report](PHASE_1_REPORT.md) and [original engineering handoff](docs/README.md) retain the evidence and design for the earlier capture and recording experiments.
