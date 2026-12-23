# Perbandingan awal di Linux

Pengukuran ini dibuat sebelum aplikasinya jadi. Pembangkit sinyalnya ada di repo yang belum dipublikasikan, jadi angkanya tidak bisa diulang dari luar. [`bench/mutu.sh`](../mutu.sh) menggantikannya: bisa dijalankan siapa saja di Mac, dan ikut menilai mutu gambar.

Di Linux, jalur Kepyur versi Studio menggunakan waktu CPU terendah dari tiga konfigurasi yang diuji. Pada empat proses dan derau 0,28, rata-rata waktunya 5,310 ms per field, dibanding 19,275 ms pada konfigurasi PlayRX. Selisihnya sekitar 72% dari biaya PlayRX. Median waktu yang berlalu antarkeluaran RGB masing-masing 5,809 ms dan 21,065 ms. Pengukuran ini tidak mencakup kamera, USB, pemilihan antena, antrean aplikasi, JPEG, GPU atau panel layar.

## Hasil

Satuan waktu adalah milidetik per field video analog. Data lengkap tersedia di [results.csv](results.csv). Setiap baris empat proses berisi 1.440 field terukur. Setiap baris satu proses berisi 360 field.

| Proses | Derau | Jalur | Rerata CPU | p95 CPU | p50 waktu berlalu | p95 waktu berlalu |
|---:|---:|---|---:|---:|---:|---:|
| 1 | 0,12 | Studio | 4,731 | 5,341 | 5,329 | 21,738 |
| 1 | 0,12 | PlayRX | 17,828 | 20,636 | 22,945 | 53,873 |
| 1 | 0,28 | Studio | 4,888 | 5,784 | 5,817 | 21,870 |
| 1 | 0,28 | PlayRX | 18,537 | 20,924 | 21,010 | 47,941 |
| 4 | 0,12 | Studio | 4,891 | 5,389 | 5,320 | 14,350 |
| 4 | 0,12 | PlayRX | 18,295 | 20,761 | 22,220 | 66,177 |
| 4 | 0,12 | PlayRX dengan filter dikurangi | 12,451 | 14,812 | 15,827 | 42,808 |
| 4 | 0,28 | Studio | 5,310 | 5,905 | 5,809 | 13,615 |
| 4 | 0,28 | PlayRX | 19,275 | 21,135 | 21,065 | 41,616 |
| 4 | 0,28 | PlayRX dengan filter dikurangi | 13,146 | 14,972 | 14,843 | 36,963 |

## Ruang lingkup

- Ubuntu 22.04, AMD Ryzen 5 7600X, GCC 11.4.0, C++20, `-O3 -DNDEBUG -ffast-math -pthread`. Satu proses per aliran dipasang ke CPU logis 2 hingga 5 sesuai jumlah proses. Host digunakan bersama dan sedang sibuk. Waktu berlalu mencakup dampak penjadwalan, terutama pada p95.
- [field.cpp](field.cpp) mengukur masukan CS16 yang sudah dimuat ke RAM hingga callback RGB berikutnya. Pemrosesan sinkron, satu jalur antena, tanpa jeda pemutaran. Pencocokan penanda sintetis dikeluarkan dari interval. Semua proses mendapat salinan sinyal yang sama. Ini menguji beban paralel untuk dekoder, tanpa menguji empat radio independen.
- Generator `iqgen` dari Ark TinyWhoop `20502c6` menghasilkan NTSC-FM 20 MS/s, seed 65, 200 field untuk setiap parameter derau. Dua putaran dengan urutan konfigurasi dibalik. Dari 195 keluaran per proses, 15 pertama dibuang untuk pemanasan. Total 60 proses menghasilkan 10.800 sampel terukur.
- `kp` memakai [Kepyur 16139da](https://github.com/gilankpam/kepyur/tree/16139da7e41820cfb44cda711f23e8c7dbb2c30c) seperti alat `kp_iq` Studio, keluaran 720×484. `play` memakai [Kepyur 0083f5b](https://github.com/gilankpam/kepyur/tree/0083f5b661b5db8ffc7f6a064ae57a1aca0b4186) dengan [17 patch PlayRX](https://github.com/scerstt/PlayRX/tree/c7c4f1020a2debfa18ca53963ff449ce23a9096d/patches), keluaran 720×480, comb adaptif, penghalusan baris, edge colour dan still weave. Mode dua inti, repair dan dekode asinkron dimatikan untuk uji ini. `lite` adalah variasi eksperimen dengan tiga filter terakhir dimatikan.
- `id_mismatch` menghitung penanda sintetis yang ambigu atau tidak cocok. Ada satu ketidakcocokan per pemutaran pada `play` dengan derau 0,12, berulang pada masukan yang sama. Angka ini tidak mengukur kehilangan frame USB atau kualitas visual. Ukuran gambar dan filter berbeda. Belum ada perbandingan kualitas setara, HDZero, penggunaan daya, throughput live atau latensi kamera ke layar pada Mac.

## Mengulang di host Linux

Siapkan direktori sementara kosong dengan `bench/` dari repo ini dan `studio/analog/` dari revisi Studio di atas. Diperlukan Git, g++, Rust, Cargo, Node.js, taskset, jaringan untuk dependensi dan akses CPU logis 2–5. Contoh dari direktori repo ini bila kedua checkout tersedia pada host pengujian yang sama.

```bash
set -euo pipefail
work=$(mktemp -d)
mkdir "$work/studio"
cp -R bench "$work/"
git -C ../ark-tinywhoop archive 20502c6 analog | tar -xf - -C "$work/studio"
(cd "$work" && bash bench/linux/run.sh)
```

Bandingkan `$work/results.csv` dengan arsip di sini. Simpan ringkasan seperlunya lalu bersihkan direktori sementara milik pengujian. Skrip [run.sh](run.sh) menyusun kembali langkah yang dijalankan bertahap. Perhitungan persentil ada di [summary.mjs](summary.mjs).
