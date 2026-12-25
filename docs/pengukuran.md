# Hasil pengukuran

Diukur pada 24 Desember 2026 di MacBook Pro M3 Pro dengan RAM 18 GB, layar 120 Hz dan macOS 26.6. Program lain di laptop itu tetap berjalan. Dongle dan pemancarnya simulasi. Dekoder, jalur gambar dan aplikasinya yang sebenarnya. Hasil dengan dongle fisik, termasuk gambar langsung dari udara, ada di [bagiannya sendiri](#dongle-fisik).

Setiap sumber mengirim gambar bergerak dengan nomor sumber dan nomor bidangnya sendiri. Nomor 179.666 gambar terbaca di semua uji layar di halaman ini. Tidak satu pun tampil di slot pilot lain dan tidak ada yang mundur.

## Empat sumber selama 10 menit

| Sumber | Beban USB | Diterima | Ditampilkan | Dilewati | Sampel hilang | Siap digambar (ms) | Tampil di layar (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1. Analog NTSC | 160 MB/s | 59,9/s | 59,9/s | 49 dari 35.964 | 0 % | 1,4 / 5,2 / 6,5 | 11,3 / 15,8 / 19,4 |
| 2. Analog PAL | 160 MB/s | 50,0/s | 49,9/s | 37 dari 30.000 | 0 % | 1,6 / 5,2 / 6,9 | 11,5 / 16,2 / 19,4 |
| 3. HDZero 720p60 | 320 MB/s | 60,0/s | 59,9/s | 52 dari 35.998 | 0 % | 2,7 / 6,2 / 7,4 | 14,2 / 17,3 / 19,1 |
| 4. Analog NTSC | 160 MB/s | 59,9/s | 59,9/s | 52 dari 35.963 | 0 % | 1,5 / 5,1 / 6,2 | 11,0 / 15,5 / 19,1 |

Dua kolom terakhir adalah p50 / p95 / p99.

- Aplikasi memakai 20 % satu inti CPU, 126 MB RAM di awal dan 87 MB di akhir, GPU 67 %.
- RAM setiap menit: 126, 128, 128, 126, 125, 95, 87, 87, 87 MB.
- Layar tersendat lebih dari 100 ms sebanyak 2 kali, paling lama 115 ms. Semuanya terjadi setelah aplikasi selesai menggambar, saat menunggu macOS.

**Siap digambar** dihitung sejak baris terakhir gambar tiba lewat USB sampai aplikasi selesai menggambarnya. **Tampil di layar** dihitung sampai penyusun layar macOS menampilkannya. Kamera, pemancar, udara dan panel layar tidak termasuk. Jadi ini bukan latensi kamera ke layar.

## Satu dan sembilan sumber

| Sumber | Beban USB | Diterima | Ditampilkan | Dilewati | Sampel hilang | Siap digambar (ms) | Tampil di layar (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1. Analog NTSC | 160 MB/s | 59,9/s | 58,0/s | 35 dari 1.079 | 0 % | 1,0 / 1,4 / 1,6 | 10,3 / 14,4 / 27,3 |

Aplikasi memakai 6 % satu inti CPU, 90 MB RAM di awal dan 90 MB di akhir, GPU 60 %.

| Sumber | Beban USB | Diterima | Ditampilkan | Dilewati | Sampel hilang | Siap digambar (ms) | Tampil di layar (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1. Analog NTSC | 160 MB/s | 59,9/s | 59,4/s | 10 dari 1.079 | 0 % | 3,7 / 11,1 / 14,7 | 23,0 / 33,7 / 42,5 |
| 2. Analog PAL | 160 MB/s | 50,0/s | 49,8/s | 4 dari 900 | 0 % | 4,5 / 12,4 / 17,1 | 21,8 / 36,1 / 45,5 |
| 3. HDZero 720p60 | 320 MB/s | 60,0/s | 59,4/s | 11 dari 1.080 | 0 % | 8,4 / 13,5 / 16,8 | 23,9 / 32,9 / 40,6 |
| 4. Analog NTSC | 160 MB/s | 59,9/s | 59,4/s | 9 dari 1.079 | 0 % | 3,8 / 11,1 / 14,5 | 20,9 / 32,9 / 41,7 |
| 5. HDZero 540p90 | 320 MB/s | 90,0/s | 85,8/s | 75 dari 1.620 | 0 % | 5,0 / 11,6 / 13,1 | 19,5 / 28,4 / 36,3 |
| 6. Analog PAL | 160 MB/s | 50,0/s | 49,7/s | 6 dari 900 | 0 % | 4,5 / 12,5 / 16,5 | 20,6 / 33,1 / 41,7 |
| 7. Analog NTSC | 160 MB/s | 59,9/s | 59,5/s | 8 dari 1.079 | 0 % | 3,9 / 11,2 / 14,7 | 20,4 / 32,3 / 41,3 |
| 8. HDZero 1080p30 | 320 MB/s | 30,0/s | 29,9/s | 2 dari 540 | 0 % | 9,9 / 17,2 / 20,7 | 24,6 / 42,8 / 45,2 |
| 9. Analog NTSC | 162 MB/s | 59,9/s | 59,3/s | 11 dari 1.079 | 0 % | 4,5 / 11,2 / 14,9 | 19,4 / 32,2 / 41,8 |

Aplikasi memakai 48 % satu inti CPU, 204 MB RAM di awal dan 205 MB di akhir, GPU 64 %. Laptop yang sama juga harus membuat sembilan sinyal radio maya. Bersama dekodernya itu memakan 5,7 inti CPU.

## Saat ada gangguan

Empat sumber selama 50 detik dengan empat gangguan bergantian. Pilot yang sedang tidak diganggu menampilkan 6.076 dari 6.096 gambar (99,7 %) dan kehilangan 0 potongan sampel.

| Yang terjadi | Yang terlihat di slot itu |
|---|---|
| Pemancar pilot 2 mati 7 detik | **Gambar lama**, lalu **Sinyal hilang** pada detik berikutnya. Gambar kembali pada detik pemancarnya hidup lagi |
| Dongle pilot 3 dicabut, lalu dicolok ke port lain | **USB lepas**. Gambar pilot 3 kembali di slot yang sama pada detik dongle itu dicolok |
| Data dari dongle pilot 4 macet 7 detik | **Gambar lama**, lalu **Sinyal hilang**. Gambar kembali pada detik datanya mengalir lagi |
| Dongle pilot 2 hanya sanggup mengirim setengah laju | 25 gambar per detik, tanpa antrean yang menumpuk |

Umur gambar saat tampil di layar tetap 17 sampai 18 ms pada p95.

## Ubah ukuran dan layar penuh

Empat sumber terus berjalan selagi tampilannya diganti berurutan, di layar Retina. Setiap keadaan diukur 4 detik. Angkanya untuk pilot 1 / 2 / 3 / 4.

| Keadaan | Diterima per detik | Ditampilkan per detik | Dilewati |
|---|---:|---:|---:|
| Jendela 1440 × 900 | 60 / 50 / 60 / 60 | 60 / 50 / 60 / 60 | 0 |
| Diperkecil ke 900 × 600 | 60 / 50 / 60 / 60 | 60 / 50 / 60 / 60 | 0 |
| Diperbesar lagi | 60 / 50 / 60 / 60 | 60 / 50 / 60 / 60 | 0 |
| Layar penuh | 60 / 50 / 60 / 60 | 60 / 50 / 60 / 60 | 0 |
| Layar penuh, hanya pilot 3 | 60 / 50 / 60 / 60 | – / – / 60 / – | 0 |
| Kembali ke jendela dan kisi | 60 / 50 / 60 / 60 | 60 / 50 / 60 / 60 | 0 |

Keempat proses penerima tetap proses yang sama dari awal sampai akhir, jadi tidak ada dongle yang dibuka ulang. Pilot yang sedang tidak tampil tetap diterima. Tiap keadaan bisa diulang sendiri dengan `--ukuran` dan `--tekan` di [bench/uji_layar.py](../bench/uji_layar.py).

## Prioritas penerima

macOS memberi prioritas biasa kepada proses tanpa jendela, juga bila proses itu meminta kelas yang lebih tinggi. Karena itu dua utas pembaca USB sekarang memakai kelas waktu nyata, dan dekodernya didahulukan dari program biasa. Dongle, laptop dan lamanya sama, bergantian.

| | Sebelum | Sekarang |
|---|---:|---:|
| Dongle fisik pada laju HDZero, 32 × 10 detik: sampel hilang | 1,5 % | 0,004 % |
| Aliran dongle fisik itu mulai ulang | 20 kali | tidak pernah |
| Empat sumber simulasi, 6 × 8 detik: gambar paling lama tertahan di dekoder | 43 ms | 10 ms |

Kehilangannya hanya muncul saat *load average* laptop 6 atau lebih. Enam percobaan di bawah angka itu bersih pada kedua versi.

## Menunggu pergantian layar atau tidak

Kebanyakan aplikasi menunggu pergantian layar sebelum menggambar. Di macOS setiap jendela tetap melewati penyusun layar, jadi menunggu dulu hanya menambah penundaan. Rata-rata empat sumber, masing-masing dua kali 18 detik, bergantian:

| Cara | Siap digambar p50 / p95 | Tampil di layar p50 / p95 | CPU aplikasi | GPU |
|---|---:|---:|---:|---:|
| Menunggu pergantian layar (`--vsync`) | 3,8 / 11,3 ms | 18,2 / 26,7 ms | 19 % | 67 % |
| Langsung digambar | 1,7 / 5,4 ms | 11,4 / 15,3 ms | 20 % | 66 % |

Karena itu di macOS aplikasi langsung menggambar begitu gambar baru datang, paling sering setiap 4 ms. `--vsync` mengembalikan cara yang biasa.

## Dekoder analog

Sinyal yang sama didekode tiga cara di Mac mini M2 Pro, 100 bidang setiap baris. Angka mutunya adalah selisih terhadap gambar kamera yang sebenarnya dalam skala 0 sampai 255. Semakin kecil semakin baik.

| Sinyal | Dekoder | CPU per bidang | Teks OSD | Garis halus | Gerakan | Warna | Kedip |
|---|---|---:|---:|---:|---:|---:|---:|
| NTSC bersih | Aplikasi ini | 2,6 ms | 16,5 | 8,0 | 4,2 | 16,5 | 3,4 |
| NTSC bersih | Kepyur, baris digandakan | 2,6 ms | 58,2 | 70,1 | 13,8 | 16,2 | 21,9 |
| NTSC bersih | PlayRX | 11,1 ms | 16,3 | 14,1 | 24,3 | 17,4 | 1,5 |
| NTSC lemah | Aplikasi ini | 3,1 ms | 21,5 | 15,9 | 10,7 | 19,1 | 12,0 |
| NTSC lemah | Kepyur, baris digandakan | 3,1 ms | 59,6 | 71,3 | 17,6 | 21,1 | 29,9 |
| NTSC lemah | PlayRX | 11,2 ms | 31,5 | 44,6 | 25,3 | 31,2 | 16,9 |
| PAL bersih | Aplikasi ini | 3,2 ms | 9,0 | 6,4 | 4,1 | 4,1 | 1,7 |
| PAL bersih | Kepyur, baris digandakan | 3,2 ms | 8,5 | 70,0 | 1,3 | 4,1 | 11,7 |
| PAL bersih | PlayRX | 11,0 ms | 16,6 | 13,6 | 24,4 | 4,7 | 0,6 |
| PAL lemah | Aplikasi ini | 3,3 ms | 20,5 | 18,1 | 11,8 | 18,4 | 14,2 |
| PAL lemah | Kepyur, baris digandakan | 3,2 ms | 18,1 | 71,2 | 12,1 | 20,2 | 22,6 |
| PAL lemah | PlayRX | 11,0 ms | 25,4 | 39,4 | 28,9 | 26,3 | 12,2 |

- Dibanding menggandakan baris, penyatuan bidang di GPU memperbaiki garis halus dan kedip tanpa menambah beban CPU. Yang sedikit lebih buruk: gerakan pada PAL bersih dan teks pada PAL.
- Kedip di PlayRX lebih kecil, kecuali pada NTSC lemah. Di kolom lainnya aplikasi ini sama atau lebih baik, dengan CPU kurang dari sepertiganya.
- Menaikkan laju sampel analog dari 20 ke 40 MS/s tidak memperbaiki gambar, jadi beban USB-nya tidak digandakan.

Tabel lengkapnya ada di [bench/mutu.csv](../bench/mutu.csv).

## Sinyal lemah

| Pelemahan | SNR | Baris dengan sinkron sendiri | Gambar yang nomornya terbaca |
|---:|---:|---:|---:|
| 30 dB | 22 sampai 24 dB | 97 % | NTSC 100 %, PAL 100 % |
| 36 dB | 16 sampai 18 dB | 87 % | NTSC 100 %, PAL 100 % |
| 38 dB | 14 sampai 16 dB | 57 % | NTSC 100 %, PAL 100 % |
| 40 dB | 13 sampai 14 dB | 19 % | NTSC 100 %, PAL 100 % |
| 42 dB | 10 sampai 12 dB | 6 % | NTSC 79 %, PAL 94 % |
| 44 dB | 9 sampai 10 dB | 2 % | NTSC 53 %, PAL 77 % |
| 46 dB | 7 sampai 9 dB | 2 % | NTSC 28 %, PAL 37 % |
| 48 dB | 6 sampai 7 dB | 2 % | NTSC 12 %, PAL 15 % |

Sesudah peredupan mendadak 40 dB atau lebih, gambarnya kadang menetap sekitar 4 mikrodetik (8 % lebar layar) terlalu ke kiri, dengan bagian hitam di tepi kanan. Isinya tetap terbaca oleh mata. Di komputer yang sibuk ini terjadi 3 dari 40 kali pada NTSC 42 dB, di komputer yang lengang 0 dari 120 kali. Dengan CPU yang sengaja dibatasi terjadi 2 dari 120 kali, dan sekali gambarnya belum lurus 1,5 detik setelah sinyalnya kuat lagi. Batas ini sudah ada di versi sebelumnya dan belum diperbaiki.

Gambar tetap ditampilkan sampai sinyalnya tidak bisa dikenali lagi. Begitu pemancarnya mati, gambarnya berhenti paling lama 0,04 detik kemudian, juga bila kanal itu langsung diisi sinyal digital lain.

## HDZero dari dekat

Pemancar di ruangan yang sama jauh lebih kuat daripada pemancar di lintasan. Pada penguatan 0 dB, yang dulu paling rendah, sampelnya terpotong dan gambarnya rusak. Sekarang penguatannya bisa turun sampai −28,7 dB. Tabel ini dari pemancar simulasi 540p60 di L4.

| Lebih kuat dari pemancar biasa | Penguatan yang dipilih | SNR | Yang terlihat |
|---:|---:|---:|---|
| 0 dB | 12 dB | 38 dB | Gambar bersih |
| 20 dB | 0 dB | 45 dB | Gambar bersih |
| 38 dB | −19 dB | 45 dB | Gambar bersih |
| 50 dB | −29 dB | 46 dB | Gambar bersih |
| 60 dB | −29 dB | 19 dB | Gambar rusak, slotnya menampilkan **Terlalu dekat** |

Di semua baris gambar pertamanya datang 0,2 detik setelah pindah kanal. Pindai HDZero memeriksa penguatan dengan cara yang sama, jadi pemancar yang dekat dan yang jauh sama-sama ditemukan. Ke-20 kanal selesai dalam sekitar 3 detik dengan lima pemancar menyala.

Pemancar yang sangat dekat juga terdengar samar di kanal lain, bergeser beberapa MHz. Pindai dulu menunggu gambar dari salinan itu sampai 2,5 detik per kanal. Sekarang kanal yang tidak mengunci dalam 0,3 detik dilewati. Dengan salinan di 17 kanal, pindainya turun dari 25 menjadi 7 detik. Pemancar lemah yang ditemukan tetap sama di setiap tingkat yang dicoba, dari pelemahan 36 sampai 44 dB.

### Kotak yang salah di dekat pusat dongle

Dongle hanya bisa ditala pada kelipatan 5 MHz, dan chipnya punya penyaring yang membuang tegangan DC tepat di pusat itu. Di kanal lain, misalnya L4, penyaring itu jatuh di atas pembawa data, dan beberapa kotak 8 × 8 di setiap gambar salah walau sinyalnya kuat. Di rekaman pemancar yang sesungguhnya semua titik yang salah berada paling jauh 10 pembawa dari pusat dongle.

- **Pita sempit** (540p60, lebar 15 MHz) sekarang ditala 8 atau 9 MHz di samping kanalnya, jadi pusat dongle jatuh di luar sinyal. Pemancar lain di kanal sebelah tetap aman: sinyal yang berjarak 25 MHz atau lebih dari pusat diredam sekitar 48 dB, diukur di dongle fisik.
- **Pita lebar** (720p60, 540p90 dan 1080p30, lebar 23 MHz) tidak muat di samping pusat. Penyaringnya dibalik di sampelnya. Bebannya sekitar 1,7 % satu inti CPU per sumber HDZero, belum termasuk di tabel beban di atas.

| Kotak yang salah, L4 | Tanpa perbaikan | Penyaring dibalik | Ditala di samping |
|---|---:|---:|---:|
| Simulasi, sudut penyaring 14, 28 dan 42 kHz | 0,45 sampai 0,98 % | 0,02 sampai 0,08 % | 0 % |
| Rekaman whoop 540p60, empat penguatan dari −16 sampai −29 dB | – | 0,04 sampai 0,18 % | – |

### Selisih kristal

Kristal pemancar dan dongle tidak pernah persis sama. Pasangan yang diukur berselisih 13 ppm. Dekodernya dulu berhenti di sekitar 16 ppm untuk pita sempit, dan di luar itu tidak ada gambar sama sekali walau sinyalnya kuat. Sekarang batasnya sekitar 32 ppm. Rekaman whoop yang digeser 100 dan 150 kHz lagi dulu tidak menghasilkan satu gambar pun, sekarang semua 24 gambarnya terbaca dengan SNR yang sama.

## Uji otomatis

- 25 uji penerima: NTSC, PAL, HDZero 720p60, 540p90, 540p60 dan 1080p30, pindah kanal, pemancar yang berganti mode, tiga jenis pemindaian, pemancar yang sangat dekat dan salinan samarnya, penyaring DC, sinyal hilang dan lemah, USB macet, cabut, dan pindah ke USB 3.
- 32 uji aplikasi: pemetaan dongle, dua slot yang memperebutkan satu dongle, port yang ditukar, dongle dengan MAC kembar, perubahan yang gagal, pemindaian yang dibatalkan, dongle yang dipinjam lalu dikembalikan, dan pemulihan profil.

Semuanya lulus di Mac mini M2 Pro, penerima dan aplikasi dijalankan bersamaan. Sebelumnya lima putaran berturut-turut: uji aplikasi selalu lulus, uji penerima gagal sekali, di sinyal lemah 42 dB. Uji itu sekarang memakai 38 dB, dan batas di 42 dB dicatat di atas. Penerimanya juga dibangun di Linux (Ubuntu 24.04, Ryzen 5 7600X), dan ke-25 ujinya lulus di sana. Uji HDZero dijalankan satu per satu di Linux, karena tiga sekaligus terlalu berat untuk komputer itu.

## Dongle fisik

Diuji dengan satu TP-Link Archer T3U Plus di USB 3.

### Gambar langsung dari udara

Analog: satu whoop dengan kamera NTSC dan OSD Betaflight di R1, seruangan dengan dongle.

| Yang diperiksa | Hasil |
|---|---|
| Gambar pertama setelah kanalnya dibuka | 0,17 detik |
| Diterima dan ditampilkan aplikasi selama terkunci | 59 sampai 60 gambar per detik |
| Sampel hilang selama 20 detik | 0 dari 48.765 potongan |
| Siap digambar sejak baris terakhir tiba lewat USB, p50 / p95 / p99 | 0,9 / 1,2 / 2,2 ms |
| Beban dekoder | Sekitar 11 % satu inti CPU |
| Pemancar dimatikan, lalu dinyalakan lagi 15 detik kemudian | **Sinyal hilang**, lalu gambarnya kembali sendiri |
| Kanal dipindai dari aplikasi, sinyal 49 sampai 60 dB | R1 ditemukan di tiga dari tiga putaran, tanpa kanal palsu |
| Pilot itu setelah pindai selesai | Kembali ke R1, 1.199 gambar dalam 20 detik, 0 sampel hilang |

Teks OSD tajam dan garis tegak tetap lurus. Bintik halus di gambarnya berasal dari kamera: di dalam ikon OSD simpangannya 4 dari 255, di bagian kamera 23 sampai 26.

HDZero: satu whoop 540p60 pita sempit di L4, seruangan dengan dongle.

Pagi hari dongle masih ditala tepat di kanal. Dari hasil itu dibuat tala di samping kanal dan pindai yang lebih singkat. Keduanya diuji sore harinya dengan whoop yang sama.

| Yang diperiksa | Pagi, tala di kanal | Sore, tala di samping kanal |
|---|---|---|
| Gambar dan OSD | Dikenali dan terbaca, dengan beberapa kotak kecil yang salah | Bersih menurut operator |
| Diterima dan ditampilkan aplikasi selama 6 detik | 60 gambar per detik, 4 dari 361 dilewati | 60 gambar per detik, 3 dari 361 dilewati |
| Sampel hilang dan sambungan ulang | 0 | 0 |
| Penguatan yang dipilih, SNR | −19 dB, 28 sampai 30 dB | −27 dB, 29 sampai 32 dB |
| Siap digambar sejak baris terakhir tiba lewat USB, p50 / p95 / p99 | 2,0 / 2,2 / 2,8 ms | 2,1 / 2,8 / 3,3 ms |
| Rekaman pada penguatan 0 dB, batas lama | SNR 13 dB, gambarnya tidak bisa dikenali | Tidak diulang |
| Rekaman pada penguatan −29 sampai −16 dB: SNR | 29 sampai 31 dB | 30 dB pada −29 dB, 31 dB pada −21 dB, 25 dB pada −16 dB (8 % sampel terpotong) |
| Rekaman yang sama: kotak yang salah, dari 6.030 | 2 sampai 10 per gambar | 1 sampai 3 per gambar |
| Rekaman pada penguatan −9 dB | Tidak diukur | 40 % sampel terpotong, SNR 16 dB, 14 % kotak salah |
| Pindai HDZero selagi pemancar itu menyala | Lambat: 4 detik baru lima dari 20 kanal | 4 detik 13 dari 20 kanal, L4 ditemukan. 5 detik 18 kanal |
| Pilot itu setelah pindai selesai | Tidak diukur | Kembali ke L4, SNR 30 dB |

Kotak yang salah hanya dihitung di bagian gambar yang diam. Sinyal sore hari sekitar 5 dB lebih kuat daripada pagi, jadi selisih kedua kolom tidak seluruhnya berasal dari cara menala. Rekaman pembanding dengan tala lama di sore hari kehilangan 150 potongan sampel, jadi tidak dipakai.

### Tanpa pemancar

| Yang diperiksa | Hasil |
|---|---|
| Analog 20 MS/s selama 25 detik | 160 MB/s, 0 dari 60.987 potongan sampel hilang |
| HDZero 40 MS/s selama 25 detik | 320 MB/s, 0 dari 121.810 potongan sampel hilang |
| Dikenali dan dipasang ke slot di aplikasi | Berhasil |
| Pilot dijeda untuk memindai, lalu dikembalikan | Kembali ke kanal semula |
| Beban dekoder analog | Sekitar 13 % satu inti CPU |
| Sepuluh kanal kosong, sebagian ramai oleh Wi-Fi | Tidak ada kunci atau gambar palsu |
| Pindai HDZero di 20 kanal kosong, tiga kali | 2,4 sampai 2,6 detik, tidak ada kanal palsu, 0 sampel hilang |
| Pusat dongle dipindah ke samping kanal dan kembali, sembilan kali di tiga kanal | Jeda 85 sampai 115 ms, 0 sampel hilang |

Dua sifat dongle ini diukur dari Wi-Fi yang ada di sekitarnya dan dari derau penerimanya sendiri. Yang disimpan hanya kuat sinyal dan spektrum rata-ratanya.

- **Penguatan di bawah 0 dB**, diukur di 5765 MHz: −3,6, −5,6, −7,4, −9,3, −16,1, −18,9, −20,8, −22,7, −24,8, −26,8 dan −28,7 dB. Menurut tabel di chipnya, di kanal 5 GHz yang lebih rendah nilainya 3 sampai 7 dB lebih tinggi. Itu tidak mengganggu, karena setelah setiap perubahan tingkat sinyalnya diukur lagi.
- **Sudut penyaring DC** berubah menurut penguatan. Di 13 penguatan dari −20,8 sampai 36,1 dB nilainya 12 sampai 43 kHz, berkelompok di sekitar 14, 29 dan 42 kHz. Untuk pita lebar penerima memakai 28 kHz di semua penguatan. Di rekaman whoop nilai terbaiknya 26 sampai 30 kHz, kecuali 41 kHz pada −24,8 dB.

## Belum diverifikasi

- Mode pita lebar HDZero (720p60, 540p90 dan 1080p30) dari udara. Yang sudah dicoba hanya 540p60.
- Empat dongle fisik sekaligus, dan beberapa dongle pada satu pengendali USB.
- Dongle fisik yang dipindahkan aplikasi ini dari USB 2 ke USB 3.
- Latensi kamera ke layar. Itu perlu alat ukur optik.
- Sobekan gambar pada layar penuh.

Cara mengulang pengukuran dengan simulasi ada di [bench/README.md](../bench/README.md).
