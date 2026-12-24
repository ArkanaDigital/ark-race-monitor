<div align="center">
<img src="docs/gambar/ikon.webp" alt="" width="120">

# Ark Race Monitor

**Video semua pilot di satu layar**

Monitor lomba FPV native untuk Mac Apple Silicon. Empat atau sembilan gambar langsung,<br>analog dan HDZero berdampingan, satu dongle USB murah untuk setiap pilot.

[Coba demo](#coba-tanpa-perangkat) · [Pakai untuk lomba](#pakai-untuk-lomba) · [Hasil ukur](#hasil-ukur) · [Cara kerjanya](#cara-kerjanya) · [English](README.md)

*Powered by Arkana & Throttle Warriors*

</div>

![Empat pilot di kisi 2 × 2](docs/gambar/empat.webp)

## Yang bisa dilakukan

- **Empat atau sembilan pilot sekaligus.** NTSC, PAL dan HDZero boleh dicampur di kisi 2 × 2 atau 3 × 3. Klik gambar atau tekan nomornya untuk menampilkan satu pilot sepenuh layar.
- **Tampilan bersih untuk penonton.** Tekan `A`, dan yang tersisa hanya gambar, nama dan nomor pilot.
- **Jeda dibuat serendah mungkin.** Gambar terbaru selalu didahulukan dan tidak ada antrean yang menumpuk. Kedua bidang video disatukan di GPU tanpa menunggu bidang berikutnya. Lihat [hasil ukurnya](#hasil-ukur).
- **Kanal dicarikan.** Pindai Raceband, band 5,8 GHz lain atau Low Band untuk analog, dan ke-20 kanal HDZero untuk gambar digital yang benar-benar terbaca. Pemindaian memakai dongle cadangan, atau bertanya dulu sebelum menjeda pilot.
- **Pilot tidak tertukar.** Dongle dikenali dari alamatnya, bukan urutan colok. Kalau ragu, aplikasi bertanya dan tidak menebak.
- **Gangguan berhenti di satu slot.** Setiap dongle punya proses penerima sendiri. Cabut satu, gambar pilot lain tetap jalan.
- **Status yang bisa dipercaya.** Mencari, terkunci, gambar lama, sinyal hilang dan USB lepas dibedakan jelas. Slot langsung tidak pernah diisi gambar demo, dan angka yang belum diukur ditulis sebagai tanda pisah.
- **Bahasa Inggris dan Indonesia**, bisa diganti saat aplikasi berjalan.

| | |
|---|---|
| ![Sembilan pilot](docs/gambar/sembilan.webp) Sembilan pilot di kisi 3 × 3 | ![Satu pilot sepenuh layar](docs/gambar/penuh.webp) Satu pilot sepenuh layar |
| ![Sumber video](docs/gambar/sumber.webp) Bagi dongle dan cari kanal | ![Panel performa](docs/gambar/performa.webp) Lihat ke mana setiap milidetik pergi |

Gambar lomba di atas adalah gambar demo bawaan. Gambar lainnya berasal dari pemancar simulasi.

## Coba tanpa perangkat

Perlu [Rust](https://rustup.rs) 1.95 atau lebih baru.

```bash
git clone https://github.com/ArkanaDigital/ark-race-monitor.git
cd ark-race-monitor
cargo run --release -- --demo
```

## Pakai untuk lomba

**Yang diperlukan:** Mac Apple Silicon dengan macOS 13.3 atau lebih baru, dan satu TP-Link Archer T3U Plus (`2357:0138`) untuk setiap pilot. Tidak perlu driver.

Bangun aplikasinya sekali. Langkah ini juga mengunduh dan membangun kode penerima sumber terbuka pada versi yang dikunci. Perlu Xcode Command Line Tools dan CMake (`brew install cmake`).

```bash
./bangun.sh
```

```bash
open "dist/Ark Race Monitor.app"
```

Lalu colok dongle, tekan `S` untuk **Sumber video**, dan isi nama pilot, jenis video, kanal serta dongle setiap slot.

Yang lewat kabel USB adalah sampel radio mentah dan Mac yang mendekodenya. Karena itu bagi dongle ke beberapa port USB Mac:

| Sumber | Beban USB | Per pengendali 5 Gbps |
|---|---:|---:|
| Analog | 160 MB/s | 2 dongle |
| HDZero | 320 MB/s | 1 dongle |

Aplikasi menampilkan beban setiap pengendali dan memberi warna kuning kalau terlalu penuh. Selengkapnya di [panduan sambungan](docs/sambungan.md).

| Tombol | Aksi |
|---|---|
| `1` sampai `9` | Tampilkan satu pilot sepenuh layar |
| `Esc` | Kembali ke kisi |
| `F` | Layar penuh |
| `S` | Sumber video |
| `A` | Tampilan penonton |
| `P` | Performa |

## Hasil ukur

<!-- hasil-uji -->
Empat pemancar simulasi melalui dekoder yang asli selama sepuluh menit, di MacBook Pro M3 Pro bersama program lain yang tetap berjalan:

| | NTSC / PAL / HDZero 720p60 / NTSC |
|---|---|
| Gambar diterima per detik | 59,9 / 50,0 / 60,0 / 59,9 |
| Gambar ditampilkan per detik | 59,9 / 49,9 / 59,9 / 59,9 |
| Dilewati karena ada yang lebih baru | 0,14 % dari 137.925 |
| Sejak akhir gambar tiba lewat USB sampai ditampilkan macOS | median 11–14 ms, p95 15–17 ms |
| Aplikasi | 20 % satu inti CPU, RAM 126 MB di awal dan 87 MB di akhir |

Kamera, sambungan radio dan panel layar tidak termasuk, jadi ini bukan latensi kamera ke layar.

**Langsung dari udara, dengan satu dongle fisik:** whoop analog di R1 pada 59 sampai 60 gambar per detik dan whoop HDZero di L4 pada 60, keduanya tanpa sampel hilang dan dengan OSD yang terbaca. **Belum diverifikasi:** empat dongle fisik sekaligus, mode HDZero pita lebar (720p60, 540p90, 1080p30) dari udara, dan perbaikan HDZero terakhir, yang dibuat dari rekaman whoop itu, pada sinyal langsung. Semua angka, caranya, dan daftar yang masih terbuka ada di [docs/pengukuran.md](docs/pengukuran.md).
<!-- /hasil-uji -->

## Cara kerjanya

```mermaid
flowchart LR
  A[Dongle USB] -->|sampel mentah| B[ark-rx<br>satu proses per dongle]
  B -->|gambar jadi| C[(memori bersama<br>yang terbaru menang)]
  C --> D[Ark Race Monitor<br>Rust dan egui]
  D -->|satukan bidang di GPU| E[Layar]
```

Aplikasinya ditulis dengan Rust dan egui, tanpa WebView dan tanpa server lokal. Penerimaan dan dekode dikerjakan [`ark-rx`](receiver/README.md), program C++ kecil yang memakai [Kepyur](https://github.com/gilankpam/kepyur) untuk analog dan [fpvDROID](https://github.com/Auburn/fpvDROID) untuk HDZero. Program ini hanya menerima.

`receiver/keluaran/ark-rx-sim` adalah program yang sama dengan dongle dan pemancar simulasi, tetapi dekodernya asli. Dengan itu seluruh jalur bisa diuji di Mac mana pun. Setelah `./bangun.sh`, jalankan:

```bash
python3 bench/uji_layar.py --sumber 4 --detik 60
```

## Ikut mengembangkan

Jalankan ini sebelum mengirim perubahan. Uji dari ujung ke ujung memakai simulator, jadi bangun dulu sekali dengan `receiver/bangun.sh`.

```bash
cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && ARK_RX_SIM=receiver/keluaran/ark-rx-sim cargo test --locked
```

```bash
python3 receiver/tests/uji_sim.py receiver/keluaran/ark-rx-sim
```

## Lisensi dan terima kasih

- Aplikasinya [MIT](LICENSE). Penerima di `receiver/` adalah program terpisah dengan lisensi [GPL-2.0](receiver/LICENSE), sama seperti proyek yang dipakainya. Daftar lengkapnya ada di [receiver/README.md](receiver/README.md#asal-kode-dan-lisensi).
- Terima kasih kepada pembuat Kepyur, fpvDROID, wifi-sdr, devourer dan PlayRX. Karya terbuka mereka yang memungkinkan proyek ini.
- Tampilannya mengacu pada [SolidCraft](https://github.com/tangency-labs/solidcraft). Hurufnya [IBM Plex](https://github.com/IBM/plex).

Tampilkan hanya pilot yang sudah setuju. Proyek ini tidak berafiliasi dengan TP-Link, Realtek, HDZero maupun proyek di atas.
