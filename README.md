# lightsmart

A cross-platform (Windows / macOS / Linux) **desktop app and command-line tool**
that reimplement the **LightsSmart** Android app, for Bluetooth LED controllers
built on the EasyLighting / **ELK-BLEDOM** protocol (`service fff0`,
write `fff3`, notify `fff4`).

It was written by reverse-engineering `LightsSmart_2.0.1_APKPure.apk`
(`com.chenyuzhaoming.zhinengguangkong`, source namespace `com.szelk.ledlamppro`)
and every packet was verified against a real controller
(`DGYH96K0R44R24V104`, GAP name `ELK-BLEDOM`).

Everything the app can do over the direct-connect (E1) protocol is available:
power, brightness, RGB, warm/cool white, the 38 built-in effects with speed,
microphone/music rhythm modes, custom DIY scenes, timers, built-in scenes,
device info and a raw escape hatch — in a GUI, as one-shot CLI commands, in an
interactive shell, or as a microphone-reactive desktop light show.

The repository builds two programs:

* **`lightsmart-gui`** — the desktop app (egui/eframe, one window, no runtime deps).
* **`lightsmart`** — the scriptable CLI with the same protocol underneath.

![The LightSmart desktop app connected to an ELK-BLEDOM controller](docs/gui.png)

---

## Install

### Pre-built binaries

Grab an archive from the releases page of this repository — CI builds
`windows-x86_64`, `macos-x86_64`, `macos-aarch64`, `linux-x86_64` and
`linux-aarch64` on every tag. Each archive contains both `lightsmart` and
`lightsmart-gui` (built with the `audio` feature).

### From source

```bash
cargo install --path .
# or, with microphone-reactive mode
cargo install --path . --features audio
```

Linux build dependencies:

```bash
sudo apt-get install -y libdbus-1-dev pkg-config
# only for --features audio:
sudo apt-get install -y libasound2-dev
```

## Quick start

```bash
# 1. start the desktop app
lightsmart-gui

# 2. or drive it from a shell
lightsmart scan                       # find the controller
lightsmart --address BE:96:D4:00:06:89 on
lightsmart --address BE:96:D4:00:06:89 color '#ff8800'
lightsmart --address BE:96:D4:00:06:89 brightness 200

# 3. play with the built-in effects
lightsmart modes                      # list all 38 effects
lightsmart mode seven-color-gradient
lightsmart speed 90

# 4. interactive shell (keeps one BLE connection open)
lightsmart --address BE:96:D4:00:06:89 interactive
```

If exactly one controller is in range you can leave `--address` out; the tool
picks it automatically. You can also select by advertised name
(`--name ELK-BLEDOM`) or by the index printed by `scan` (`--index 0`).

### Desktop app

Run `lightsmart-gui`. The window is split into:

* **Device** – scan, pick a controller, connect/disconnect, read GAP name and
  model, power on/off, brightness, colour picker, warm/cool white, single
  channel.
* **Effects** – speed, all 38 built-in effects with labels, the 34 presets, and a
  **Custom strobes** bank (police, ambulance, fire, beacons) streamed from the
  desktop at up to 30 fps.
* **Microphone & music** – sensitivity, the four rhythm styles (phone-playback
  or microphone variant), a beat-driven *party* mode, and — when built with
  `--features audio` — a **PC microphone** panel that turns loudness into
  colour in real time.
* **Timer** – read a slot, pick hour/minute and weekdays, program it.
* **Maintenance** – read info, sync the clock, register the app type, and send
  raw hex frames.
* **Log** – every packet sent is shown with its hex bytes.

The UI runs the BLE stack on a worker thread, so scanning and streaming never
block the window. Nothing is sent until you hit a button, and the app never
writes to the controller before you connect.

### Handy flags

| Flag | Meaning |
| --- | --- |
| `--dry-run` | print the packets instead of sending them (works everywhere, no Bluetooth needed) |
| `--verbose` | dump every packet sent/received |
| `--pace <ms>` | delay between writes (default 120 ms) |
| `--scan-seconds <n>` | how long to scan before connecting (default 3) |

```bash
$ lightsmart --dry-run color blue
7E 07 05 03 00 00 FF 10 EF
```

## Commands

| Command | Description |
| --- | --- |
| `scan` | list nearby BLE devices with RSSI and controller detection |
| `info` | read the GAP name and model string |
| `on` / `off` / `toggle` | power |
| `brightness <0-255>` | global brightness |
| `color <#RRGGBB\|name>` | static RGB colour |
| `cct <warm> <cold>` | warm/cool white mix, each `0-255` |
| `mono <0-255>` | single-colour channel level |
| `mode <name\|num>` | built-in effect (see `modes`) |
| `speed <0-255>` | effect speed |
| `scene <name\|num>` | built-in scene (see `scenes`) |
| `mic <name\|num>` | microphone rhythm style |
| `mic-sens <0-255>` | microphone sensitivity |
| `music <name\|num>` | music-playback rhythm style |
| `drums <value> [index]` | beat/drum frame for the phone-music mode |
| `diy [--light N] [--speed N] [--effect N] [--save] <colors...>` | custom DIY scene (≤16 colours) |
| `timer get <slot>` | read timer slot `0`/`1` |
| `timer set <slot> HH:MM on\|off [--days mon,tue]` | program a timer |
| `timer list` | print both slots |
| `timer multi` | dump the multi-timer table |
| `sync-time` | push the computer time to the controller |
| `party [--bpm N] [--seconds N]` | beat-driven colour show (no microphone needed) |
| `custom list` | list the built-in police/ambulance/fire strobes |
| `custom <name\|sequence> [--seconds N] [--speed X] [--fps N]` | stream a custom effect |
| `raw <hex>` | send an arbitrary packet |
| `interactive` | REPL that reuses one connection |

Colour names accepted: `red`, `green`, `blue`, `white`, `warmwhite`, `cyan`,
`magenta`, `purple`, `yellow`, `orange`, `pink`, `lime`, `teal`, `off`.

Effect and scene names are matched loosely, so `seven-color-gradient`,
`SEVEN_COLOR_GRADIENT` and `138` all resolve to the same effect.

### Custom strobes (police, ambulance, fire)

These effects are generated on the computer and streamed as colour frames, so
they work on every controller regardless of which firmware effects it ships
with. Each one is time-based and loops until Ctrl+C (or `--seconds`):

```bash
lightsmart custom list                 # show the catalogue
lightsmart custom police --seconds 30  # red/blue double flash
lightsmart custom police-wigwag        # single alternating flash
lightsmart custom ambulance-eu         # blue double flash
lightsmart custom ambulance-us         # red/white alternation
lightsmart custom fire                 # red double flash + white burst
lightsmart custom strobe-white         # fast white strobe
lightsmart custom beacon-amber         # slow amber beacon
```

Tune the frame rate (`--fps 5-60`, default 30) and playback speed
(`--speed`, default `1.0`):

```bash
lightsmart custom ambulance --speed 1.5 --fps 25 --seconds 60
```

You can also write your own pattern as `COLOUR:MILLISECONDS` steps. Colours are
the same names as everywhere else (`red`, `blue`, `off`, …) or `#RRGGBB`:

```bash
# red 100 ms, dark 80 ms, blue 100 ms, dark 80 ms, repeat
lightsmart custom "red:100,off:80,blue:100,off:80" --seconds 30

# single-colour 60 ms flash every 300 ms
lightsmart custom "white:60,off:240"
```

In the GUI the same catalogue is available under **Effects → Custom strobes**,
with a speed slider and a stop button.

### Microphone-reactive mode

The microphone-reactive code lives behind the non-default `audio` feature:

```bash
cargo build --release --features audio
lightsmart --address BE:96:D4:00:06:89 audio --fps 20
```

In the GUI the same feature adds a **PC microphone** panel with a level meter
and a threshold slider; press *Start microphone* and the lamp follows the room.

Captures the default audio input, turns the level into colour/brightness and
streams it with the app's audio-tagged colour frame. This is the desktop
equivalent of the app's "music" feature (there the phone is the microphone).

### Interactive shell

```
lightsmart> on
lightsmart> b 180
lightsmart> color purple
lightsmart> mode 138
lightsmart> speed 80
lightsmart> timer set 0 22:30 off --days mon,fri
lightsmart> quit
```

## How it works

The controller speaks a compact 9-byte frame format:

```text
7E <len> <cmd> <p0> <p1> <p2> <p3> <p4> EF
```

with a variable-length variant used for timers and a second (`8E …`) framing
used for a few queries. Commands are written to `fff3` with
*write-without-response*; replies (timers, model) are read back from the same
characteristic.

The full tables — command bytes, effect values, scene values, timer layout —
are in [`docs/PROTOCOL.md`](docs/PROTOCOL.md). The packet builders live in
`src/protocol/` and are covered by unit tests that pin the exact bytes.

## Building & testing

```bash
cargo build --release                    # lightsmart + lightsmart-gui
cargo build --release --no-default-features   # CLI only (no eframe)
cargo build --release --features audio   # + microphone-reactive mode
cargo test                               # protocol unit tests
cargo clippy --all-targets -- -D warnings
```

The GUI is behind the default `gui` feature; drop it with
`--no-default-features` for a headless/CI build, then add `--features gui` back
when you want the desktop app.

## CI / releases

* `.github/workflows/build.yml` — fmt, clippy, tests and a release build on
  Windows, macOS and Linux for every push and pull request.
* `.github/workflows/release.yml` — pushing a tag such as `v0.1.0` builds
  binaries for all supported targets and attaches them to a GitHub release.

## Disclaimer

This is an independent, unofficial project. It is not affiliated with
EasyLighting, Shenzhen Szelk or the publisher of the LightsSmart app. Use it at
your own risk; only control hardware you own. "Bluetooth" is a trademark of the
Bluetooth SIG.

## License

MIT — see [LICENSE](LICENSE).
