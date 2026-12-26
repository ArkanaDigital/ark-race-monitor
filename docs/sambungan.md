# Menyambungkan penerima

Satu dongle menerima satu kanal, jadi empat pilot membutuhkan empat dongle. Tambahkan satu lagi bila ingin memindai kanal tanpa menjeda pilot mana pun.

## Yang disiapkan

- Mac Apple Silicon dengan macOS 13.3 atau lebih baru.
- TP-Link Archer T3U Plus (`2357:0138`), satu untuk setiap sumber. Tidak perlu driver. Aplikasi membuka dongle lewat libusb, jadi dongle itu tidak bisa sekaligus dipakai untuk Wi-Fi.
- Hub USB 3 dengan adaptor daya sendiri. Satu port laptop belum tentu kuat memberi daya untuk beberapa dongle.

## Membagi beban USB

Dongle mengirim sampel mentah dan Mac yang mendekodenya, jadi laju USB-nya besar dan tetap.

| Sumber | Laju per dongle | Muat di satu jalur 5 Gbps |
|---|---:|---:|
| Analog NTSC atau PAL | 160 MB/s | 2 |
| HDZero | 320 MB/s | 1 |

Jalur 5 Gbps membawa paling banyak 500 MB/s, dan 400 MB/s adalah batas yang wajar dalam praktik. Yang membatasi adalah **pengendali USB**, bukan jumlah lubang di hub. Hub 7 port tetap satu jalur ke Mac.

Pada MacBook Pro M3 Pro yang dipakai untuk menguji, ketiga port USB-C masing-masing punya pengendali sendiri. Empat sumber analog bisa dibagi 2 + 1 + 1. Kartu jaringan atau SSD di hub yang sama ikut memakai jalur itu.

Halaman **Sumber video** (tombol S) menampilkan beban setiap pengendali. Batangnya menjadi kuning di atas 400 MB/s. Kalau itu terjadi, pindahkan satu dongle ke port Mac yang lain.

Pembagian ini dihitung dari laju yang terukur pada satu dongle. Dua dongle atau lebih pada satu pengendali belum diuji dengan perangkat fisik.

## Menghubungkan pilot

1. Colok semua dongle, lalu buka **Sumber video**. Dongle muncul beberapa saat kemudian beserta port dan kecepatannya. T3U Plus selalu mulai sebagai USB 2, lalu aplikasi memindahkannya ke USB 3.
2. Pilih slot, isi nama pilot, lalu pilih jenis video, kanal dan dongle.
3. Tekan **Terapkan**. Perubahan yang gagal dibatalkan sendiri dan slot lain tidak terganggu.

Aplikasi mengingat dongle dari alamat MAC-nya, bukan dari urutan colok. Dongle yang dipindah ke port lain tetap menjadi milik pilot yang sama. Kalau aplikasi tidak yakin dongle mana yang dimaksud, slot itu menampilkan **Pilih ulang dongle** dan menunggu keputusan operator. Gambar pilot tidak pernah ditebak.

## Mencari kanal

**Pindai** memakai dongle yang sedang bebas. Kalau semuanya terpakai, pilih pilot yang boleh dijeda. Setelah selesai atau dibatalkan, dongle itu kembali ke kanal semula.

- **Analog** memindai Raceband dan band 5,8 GHz lain. **Low Band** dipindai terpisah. Hasilnya diurutkan dari sinkronisasi video yang paling stabil.
- **HDZero** memeriksa ke-20 kanalnya, yaitu R1 sampai R8, L1 sampai L8, E1, F1, F2 dan F4. Yang dilaporkan hanya kanal yang benar-benar menghasilkan gambar digital.

Dongle hanya bisa ditala di kelipatan 5 MHz. Untuk kanal HDZero di antaranya, misalnya R1 dan L4, selisihnya digeser secara digital. Mode 540p60 pita sempit ditala 8 atau 9 MHz di samping kanalnya, karena tepat di pusat dongle selalu ada sedikit data yang rusak.

## Kalau gambar tidak muncul

| Yang terlihat | Artinya | Yang dilakukan |
|---|---|---|
| Mencari sinyal | Dongle jalan, tetapi belum ada video di kanal itu | Periksa pemancar dan kanalnya, atau jalankan Pindai |
| Terlalu dekat | Sinyal HDZero terlalu kuat untuk dongle walau penguatannya sudah terendah. Gambarnya rusak | Jauhkan pemancar 2 sampai 3 meter atau kecilkan dayanya |
| Gambar lama | Belum ada gambar baru selama lebih dari 0,15 detik | Tunggu. Kalau berulang, periksa beban USB |
| Sinyal hilang | Tidak ada gambar selama satu detik. Pemancar mati atau terlalu jauh | Aplikasi terus mencari sendiri |
| Dongle berjalan di USB 2 | Port atau kabelnya tidak membawa USB 3 | Pindahkan dongle ke port USB 3 |
| USB lepas | Dongle tidak terpasang | Colok lagi di port mana pun |
| Pilih ulang dongle | Dongle berubah dan identitasnya tidak pasti | Buka Sumber video dan pilih dongle untuk slot itu |
| Dongle bermasalah | Dongle tidak bisa dibuka | Baca alasannya di layar. Tutup program lain yang memakai dongle itu |

Semut di layar analog masih berarti ada sinyal yang bisa dikenali. Begitu pemancarnya mati, gambarnya berhenti saat itu juga dan slotnya menjadi **Sinyal hilang** satu detik kemudian. Aplikasi tidak pernah mengisi slot itu dengan semut dari kanal kosong atau gambar demo.

## Kalau gambar tersendat

Tekan `P` untuk membuka panel **Performa**, lalu lihat dua kolom ini.

- **Hilang** adalah jumlah potongan sampel yang terlewat karena Mac terlambat mengambil atau mendekodenya. Satu potongan lamanya 0,2 sampai 0,4 milidetik, cukup untuk merusak satu gambar. Kalau angkanya terus naik, tutup program lain yang berat atau kurangi jumlah sumber.
- **Lewat** adalah jumlah gambar yang sudah digantikan gambar lebih baru sebelum sempat ditampilkan. Sesekali itu wajar.

## Goggles N3

Goggles N3 memakai jalur Screen Cast yang sama dengan Goggles 3 lewat jaringan, tetapi bridge-nya berjalan di
goggles dan dijangkau lewat ADB forward. Pada N3 dengan TWGlass terpasang:

- **Tanpa perintah host:** nyalakan Screen Cast dari **Mods → Screen Cast** di menu TWGlass N3 (default sudah
  menyala saat boot; sakelar OFF tersimpan). Boot hook TWGlass N3 ikut menyalakan root ADB di USB. Bila N3
  belum memasang boot hook TWGlass (atau `adb devices` tidak menampilkan N3), jalankan `./tg adb --persist`
  sekali dari repo TWGlass.
- Colok N3 ke USB. `ark-goggles` mendeteksi N3 ADB, memasang `adb forward tcp:47800 tcp:47800` sendiri, lalu
  menambahkan **DJI Goggles N3** dari `127.0.0.1:47800` (antarmuka USB biasa N3 tidak ditawarkan karena N3 tidak
  punya Share Liveview). `adb` dicari di `$ADB`, `PATH`, dan lokasi SDK umum macOS/Linux.
- Di aplikasi, buka **Sumber video**, pilih sistem **Goggles**, jenis **With OSD**, lalu tekan **Sinkron goggles**.
  Karena yang ditangkap adalah layar goggles, **With OSD** ikut menampilkan DJI liveview, Analog FPV, dan HDZero.
  **Camera only** memakai jalur NV12 yang sama seperti jaringan G3 (`--scale=4`); di N3 sudah divalidasi
  dengan O4 menyala (30 fps saat belum arm, diminta sampai 60 fps). Bridge N3 otomatis menukar
  `stream_source_type` (1 untuk With OSD, 0 untuk Camera only) saat PC meminta salah satunya.

Fallback tanpa auto-forward (misalnya ADB diurus manual): `./tg screencast --n3 --serve` dari repo TWGlass
menyalakan bridge dan forward tetap; `./tg screencast --n3 --stop` menghentikannya. Forward tetap yang sama
dipakai auto-deteksi, jadi jangan jalankan keduanya bersamaan.

## Batas pemakaian

Aplikasi ini hanya menerima. Pakai untuk video lomba yang pilotnya sudah setuju ditampilkan.
