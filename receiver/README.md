# ark-rx, penerima untuk satu dongle

`ark-rx` membuka satu TP-Link Archer T3U Plus (`2357:0138`, chip RTL8812BU), mendekode video analog atau HDZero, lalu menaruh gambarnya di memori bersama untuk Ark Race Monitor. Aplikasi menjalankan satu proses per sumber. Kalau satu dongle bermasalah, yang berhenti hanya proses itu.

`ark-rx-sim` adalah program yang sama dengan dongle dan pemancar maya. Dekodernya tetap yang asli, jadi seluruh jalur bisa diuji tanpa perangkat dan tanpa memancar.

Program ini hanya menerima. Kode pemancar dan perekam di proyek asalnya tidak ikut dibangun.

## Membangun

```bash
receiver/bangun.sh
```

Skrip ini mengambil sumber terbuka pada revisi yang dikunci, menerapkan patch dari `patches/`, lalu menaruh hasilnya di `receiver/keluaran/`. Pengambilan pertama perlu jaringan. Kebutuhannya git, CMake 3.22 dan kompiler C++20. Di macOS libusb ikut dibangun dan ditautkan statis, jadi hasilnya tidak memerlukan Homebrew.

Uji penerima dengan sinyal simulasi:

```bash
python3 receiver/tests/uji_sim.py receiver/keluaran/ark-rx-sim
```

## Cara bicara dengan aplikasi

| Jalur | Isi |
|---|---|
| Memori bersama | Cincin gambar RGBX. Yang lama ditimpa, jadi antreannya tidak pernah bertambah panjang |
| stdin | `analog MHZ NOMOR`, `hdzero MHZ NOMOR`, `pindai analog\|rendah\|hdzero NOMOR`, `diam NOMOR` |
| stdout | `f NOMOR` untuk setiap gambar baru, tahap pembukaan, dan status JSON lima kali sedetik |
| Kode keluar | 3 dongle tidak ada, 4 dipakai program lain, 5 tidak ada izin, 6 dicabut, 7 kegagalan lain, 8 hanya berjalan di USB 2 |

`ark-rx pantau` mencetak daftar dongle setiap kali berubah tanpa membuka satu pun. Dongle dipilih dengan bus dan jalur portnya, tidak pernah dengan "yang mana saja".

## Yang diubah dari proyek asalnya

- **Dongle dipilih lewat bus dan port.** Kepyur membuka dongle pertama yang ditemukan. Itu bisa menukar pilot ketika beberapa dongle identik terpasang.
- **Pemindaian dan status dibuka untuk program lain**, dan setiap gambar membawa nomor bidang serta waktu tibanya dari USB.
- **Pemancar dekat ditemukan di semua kanal.** Kepyur menilai letak sinyal dari kaki spektrumnya. Pada pemancar yang kuat kaki itu melewati tepi jendela pindai, jadi R1, R7, R8 dan seluruh band Fatshark tidak pernah masuk daftar. Di sini yang dinilai pusat sinyalnya. Kanal E8 juga ikut dipindai.
- **Pemancar yang ditemukan tetap terdaftar sampai pindainya selesai.** Di Kepyur satu putaran yang melewatkannya langsung menghapusnya dari daftar.
- **Pemancar HDZero yang dekat tetap terbaca.** Di wifi-sdr penguatan dongle berhenti di 0 dB, padahal pemancar di ruangan yang sama masih terlalu kuat di situ. Di sini penguatannya turun sampai −28,7 dB, dan sudah diatur sebelum sinyalnya dicari.
- **Penyaring DC di chip dongle tidak lagi merusak gambar HDZero.** fpvDROID membetulkannya per frekuensi pembawa, dan di kanal yang bukan kelipatan 5 MHz masih tersisa kotak yang rusak di setiap gambar. Di sini penyaringnya dibalik pada sampelnya, dan pita sempit ditala di samping kanalnya supaya tidak terkena sama sekali. Lihat [hasil pengukuran](../docs/pengukuran.md#kotak-yang-salah-di-dekat-pusat-dongle).
- **Kristal pemancar dan dongle boleh berselisih lebih jauh.** fpvDROID mencari sinyalnya sampai enam pembawa dari tempat yang seharusnya. Di pita sempit itu hanya sekitar 16 ppm. Di sini dua belas pembawa.
- **Bidang analog dikirim apa adanya.** Penyatuan kedua bidang dikerjakan GPU aplikasi. Lihat [hasil pengukuran](../docs/pengukuran.md).
- **Semut dari kanal yang sudah kosong tidak dikirim.** Kepyur menahan kunci sampai lima detik setelah sinyalnya hilang, supaya gambar cepat kembali. Bidang yang digambar selama itu ditandai dan dibuang di sini.
- **Penerima didahulukan macOS** ([priority.c](src/priority.c)). Dua utas pembaca USB memakai kelas waktu nyata seperti audio, dan dekodernya prioritas tinggi. Tanpa itu sampel HDZero kadang hilang dan gambar terlambat ketika Mac sedang sibuk.
- **HDZero memakai dekoder fpvDROID** di samping dekoder analog Kepyur, masing-masing dengan namespace sendiri.

## Asal kode dan lisensi

Kode di direktori ini berlisensi [GPL-2.0](LICENSE), mengikuti proyek yang ditautkannya. Aplikasi di luar direktori ini adalah program terpisah dengan [lisensinya sendiri](../LICENSE).

| Bagian | Revisi | Dipakai untuk | Lisensi |
|---|---|---|---|
| [Kepyur](https://github.com/gilankpam/kepyur/tree/16139da7e41820cfb44cda711f23e8c7dbb2c30c) | `16139da` | Radio, pemindaian, dekoder NTSC dan PAL | GPL-2.0 |
| [fpvDROID](https://github.com/Auburn/fpvDROID/tree/a03c0bb8685ceb8563658a37144c06b020eeb72e) | `a03c0bb` | Dekoder HDZero dan OSD-nya, pembangkit sinyal uji | GPL-2.0 |
| [wifi-sdr](https://github.com/gilankpam/wifi-sdr/tree/802ecaeab7fb49e10682771750200ab4d64227c0) | `802ecae` | Aliran sampel mentah dari dongle | GPL-2.0-only |
| [devourer](https://github.com/snokvist/devourer/tree/aa669e87aee57629516e8daf8a09a2035e2151e2) | `aa669e8` | Driver USB Realtek di ruang pengguna | GPL-2.0 |
| [libusb](https://github.com/libusb/libusb/tree/87a55632db62c9bdc58cd31d3ccfa673f1bb017f) | 1.0.30 | Akses USB | LGPL-2.1 |
| [Font OSD HDZero](https://github.com/hd-zero/hdzero-goggle) | lewat fpvDROID | Huruf OSD di gambar HDZero | MIT |
| [PlayRX](https://github.com/scerstt/PlayRX/tree/c7c4f1020a2debfa18ca53963ff449ce23a9096d) | `c7c4f10` | Bahan pelajaran dan pembanding. Pewaktuan sinyal uji analog mengikuti pembangkitnya | GPL-2.0 |

- Dua program kecil di [chip/](chip/rakit.sh) dirakit dari sumber wifi-sdr. Keduanya hanya dimuat ke RAM dongle selama menerima dan hilang saat dongle dicabut.
- Firmware RTL8812BU di dalam devourer milik Realtek. Firmware itu tidak tercakup GPL dan disertakan sebagaimana devourer menyertakannya.
- Font OSD: © 2022 The HDZero Goggle Project, teks lisensinya di [LISENSI-FONT.txt](LISENSI-FONT.txt).
- Proyek ini berdiri sendiri. Tidak ada hubungan maupun dukungan dari TP-Link, Realtek, HDZero, atau proyek di atas.
