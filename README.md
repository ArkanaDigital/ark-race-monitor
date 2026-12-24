<div align="center">
<img src="docs/gambar/ikon.webp" alt="" width="120">

# Ark Race Monitor

**Every pilot's video on one screen**

A native race monitor for FPV events on Apple Silicon Macs. Four or nine live feeds,<br>analog and HDZero side by side, one inexpensive USB dongle per pilot.

[Try the demo](#try-it-without-hardware) · [Go live](#go-live) · [Measured](#measured) · [How it works](#how-it-works) · [Bahasa Indonesia](README.id.md)

*Powered by Arkana & Throttle Warriors*

</div>

![Four pilots in the 2 × 2 grid](docs/gambar/empat.webp)

## What it does

- **Four or nine pilots at once.** Mix NTSC, PAL and HDZero freely in a 2 × 2 or 3 × 3 grid. Click a picture or press its number to see that pilot full size.
- **A clean view for the audience.** Press `A` and everything but the pictures, names and numbers disappears.
- **Low delay by design.** The newest picture always wins and nothing queues up. Fields are joined on the GPU without waiting for the next one. See [the numbers](#measured).
- **It finds the channels.** Scan Raceband, the other 5.8 GHz bands or Low Band for analog, and all 20 HDZero channels for real digital pictures. Scans use a spare dongle, or ask before pausing a pilot.
- **Pilots stay in their own slot.** Dongles are recognised by their address, not by the order they were plugged in. When in doubt, the app asks instead of guessing.
- **Trouble stays in one slot.** Every dongle has its own receiver process. Unplug one and the others keep running.
- **Status you can trust.** Searching, locked, old picture, signal lost and unplugged all look different. A live slot never shows demo footage, and a value nobody measured is a dash.
- **English and Indonesian**, switchable while it runs.

| | |
|---|---|
| ![Nine pilots](docs/gambar/sembilan.webp) Nine pilots in the 3 × 3 grid | ![One pilot full size](docs/gambar/penuh.webp) One pilot, full size |
| ![Video sources](docs/gambar/sumber.webp) Assign dongles and scan for channels | ![Performance panel](docs/gambar/performa.webp) See where every millisecond goes |

The race pictures are built-in demo images. The other pictures come from simulated transmitters.

## Try it without hardware

You need [Rust](https://rustup.rs) 1.95 or newer.

```bash
git clone https://github.com/ArkanaDigital/ark-race-monitor.git
cd ark-race-monitor
cargo run --release -- --demo
```

## Go live

**You need** an Apple Silicon Mac with macOS 13.3 or newer, and one TP-Link Archer T3U Plus (USB ID `2357:0138`) per pilot. No driver is needed.

Build the app once. This also downloads and builds the open source receiver code at pinned versions, and needs the Xcode Command Line Tools and CMake (`brew install cmake`).

```bash
./bangun.sh
```

```bash
open "dist/Ark Race Monitor.app"
```

Then plug in the dongles, press `S` for **Video sources**, and give each slot a pilot name, a video type, a channel and a dongle.

Raw radio samples cross the USB cable and the Mac does the decoding, so spread the dongles over the Mac's USB ports:

| Source | USB load | Per 5 Gbps controller |
|---|---:|---:|
| Analog | 160 MB/s | 2 dongles |
| HDZero | 320 MB/s | 1 dongle |

The app shows the load on every controller and turns amber when one is too busy. More in the [connection guide](docs/sambungan.md) (Indonesian).

| Key | Action |
|---|---|
| `1` to `9` | Show one pilot full size |
| `Esc` | Back to the grid |
| `F` | Full screen |
| `S` | Video sources |
| `A` | Audience view |
| `P` | Performance |

## Measured

<!-- hasil-uji -->
Four simulated transmitters through the real decoders for ten minutes, on a MacBook Pro M3 Pro with other programs running:

| | NTSC / PAL / HDZero 720p60 / NTSC |
|---|---|
| Pictures received per second | 59.9 / 50.0 / 60.0 / 59.9 |
| Pictures shown per second | 59.9 / 49.9 / 59.9 / 59.9 |
| Skipped for a newer one | 0.14 % of 137,925 |
| From the end of the picture arriving over USB until macOS shows it | 11–14 ms median, 15–17 ms p95 |
| App | 20 % of one CPU core, 126 MB of memory at the start, 87 MB at the end |

The camera, the radio link and the display panel are not part of that time, so this is not a glass-to-glass figure.

**Live from the air, with one physical dongle:** an analog whoop on R1 at 59 to 60 pictures per second and an HDZero whoop on L4 at 60, both with no samples lost and a readable OSD. **Not verified yet:** four physical dongles at once, the wide HDZero modes (720p60, 540p90, 1080p30) from the air, and the latest HDZero fixes, made from recordings of that whoop, on a live signal. Every number, the method and the full list of open points are in [docs/pengukuran.md](docs/pengukuran.md) (Indonesian).
<!-- /hasil-uji -->

## How it works

```mermaid
flowchart LR
  A[USB dongle] -->|raw samples| B[ark-rx<br>one process per dongle]
  B -->|decoded picture| C[(shared memory<br>newest wins)]
  C --> D[Ark Race Monitor<br>Rust and egui]
  D -->|join fields on the GPU| E[Screen]
```

The app is written in Rust with egui. There is no web view and no local server. Receiving and decoding happen in [`ark-rx`](receiver/README.md), a small C++ program built on [Kepyur](https://github.com/gilankpam/kepyur) for analog and [fpvDROID](https://github.com/Auburn/fpvDROID) for HDZero. It only receives.

`receiver/keluaran/ark-rx-sim` is the same program with simulated dongles and transmitters but the real decoders. It makes the whole path testable on any Mac. After `./bangun.sh`, run:

```bash
python3 bench/uji_layar.py --sumber 4 --detik 60
```

## Contributing

Run these before sending a change. The end-to-end tests use the simulator, so build it once with `receiver/bangun.sh`.

```bash
cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && ARK_RX_SIM=receiver/keluaran/ark-rx-sim cargo test --locked
```

```bash
python3 receiver/tests/uji_sim.py receiver/keluaran/ark-rx-sim
```

Code comments and the deeper documents are in Indonesian. Issues and pull requests are welcome in either language.

## Licence and credits

- The app is [MIT](LICENSE). The receiver in `receiver/` is a separate program under [GPL-2.0](receiver/LICENSE), like the projects it builds on. The full list is in [receiver/README.md](receiver/README.md#asal-kode-dan-lisensi).
- Thanks to the people behind Kepyur, fpvDROID, wifi-sdr, devourer and PlayRX, whose open work makes this possible.
- The interface takes its cues from [SolidCraft](https://github.com/tangency-labs/solidcraft). Text is set in [IBM Plex](https://github.com/IBM/plex).

Please show only pilots who agreed to be on screen. This project is not affiliated with TP-Link, Realtek, HDZero or the projects above.
