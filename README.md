# Sony ActionCam → OBS via Rust

Stream your Sony action cam as a webcam source in OBS over WiFi, with minimal latency.

---

## How it works

The camera exposes a liveview MJPEG stream over its WiFi hotspot via Sony's Camera Remote API. This tool connects to that stream, parses the raw JPEG frames, and pipes them to a v4l2loopback virtual camera device. OBS sees the virtual camera as a regular webcam.

---

## Requirements

### Hardware
- Sony HDR-AS50 (the one i used)
- PC with WiFi adapter running Linux

### Software packages

Install the following:

```bash
# FFmpeg (for MJPEG decode and pixel format conversion)
sudo pacman -S ffmpeg           # Arch
sudo apt install ffmpeg         # Debian/Ubuntu

# v4l2loopback (virtual camera kernel module)
sudo pacman -S v4l2loopback-dkms    # Arch
sudo apt install v4l2loopback-dkms  # Debian/Ubuntu

# v4l2 utilities (optional, useful for debugging)
sudo pacman -S v4l-utils        # Arch
sudo apt install v4l-utils      # Debian/Ubuntu

# Rust (if not already installed)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
```

---

## Camera setup

1. Power on the camera.

2. On the camera, navigate to **Menu → Setup (toolbox icon) → Wi-Fi Settings → Wi-Fi**.

3. Enable **Wi-Fi** — this turns on the camera's hotspot.

4. Also enable **Wi-Fi Hi** — i don't know what this actually does but it seems to improve performance.

5. The camera will broadcast a hotspot named something like `DIRECT-XXXX:HDR-AS50`.

---

## Connect your PC to the camera

1. On your PC, connect to the camera's WiFi network:
   - SSID: `DIRECT-XXXX:HDR-AS50` (shown on camera screen or in network list)
   - Password: shown on the camera's screen when you enter the Wi-Fi settings menu

2. Once connected, verify connectivity:
   ```bash
   ping 192.168.122.1
   ```
   You should see replies. Note: latency of 10–30ms is normal. Spikes above ~50ms will cause brief video freezes — this is a WiFi limitation of the camera's hotspot, not a software issue. Minimize interference by keeping the camera close to your PC and away from other 2.4GHz devices.


---

## Set up the virtual camera device

Load the v4l2loopback kernel module to create a virtual camera at `/dev/video10`:

```bash
sudo modprobe v4l2loopback devices=1 video_nr=10 card_label="SonyLive" exclusive_caps=1
```

To make this persistent across reboots, create a config file:

```bash
echo "v4l2loopback" | sudo tee /etc/modules-load.d/v4l2loopback.conf
echo 'options v4l2loopback devices=1 video_nr=10 card_label="SonyLive" exclusive_caps=1' | sudo tee /etc/modprobe.d/v4l2loopback.conf
```

Verify the device exists:

```bash
v4l2-ctl --list-devices
```

You should see `SonyLive` listed at `/dev/video10`.

---

## Build and run

Clone the repo and build in release mode:

```bash
git clone https://github.com/LolekLiam/sony_liveview_rust.git
cd sony_liveview_rust
cargo build --release
```

Make sure your PC is connected to the camera's WiFi, then run:

```bash
cargo run --release
```

You should see:

```
Liveview URL: http://192.168.122.1:60152/liveviewstream?...
Probing stream...
Stream probed, switching to live mode.
```

Followed by FFmpeg output as it begins forwarding frames to `/dev/video10`.

---

## Add to OBS

1. Open OBS.

2. In the **Sources** panel, click **+** and select **Video Capture Device (V4L2)**.

3. Give it a name (e.g. `Sony AS50`) and click **OK**.

4. In the device dropdown, select **SonyLive** (or `/dev/video10`).

5. Set the following properties:
   - **Input format:** `YU12` (or leave on Auto)
   - **Resolution:** `640x360`
   - **Frame rate:** `25`

6. Click **OK**. The camera feed should appear in your scene.

> **Note:** Start `cargo run --release` *before* opening the V4L2 source in OBS, or OBS may fail to open the device.

---

## Troubleshooting

**`VIDIOC_ENUM_FMT: No such device` or device not found**
The v4l2loopback module isn't loaded. Run the `modprobe` command above.

**Black screen in OBS**
The Rust streamer isn't running. Start it with `cargo run --release` and then re-open the source in OBS.

**Lag spikes**
This is almost always WiFi interference on the camera's 2.4GHz hotspot. Check your ping to `192.168.122.1` — spikes over 50ms will show as video freezes. Move the camera closer to your PC, reduce 2.4GHz interference, or use a dedicated WiFi adapter.

**`Error opening output file /dev/video10`**
FFmpeg couldn't open the virtual camera. Make sure v4l2loopback is loaded and no other process is currently writing to `/dev/video10`.

**Camera not responding to API calls (`Connection refused`)**
Make sure you're connected to the camera's WiFi hotspot, not your regular network. Verify with `ping 192.168.122.1`.
