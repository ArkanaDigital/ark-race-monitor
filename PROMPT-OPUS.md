# Ark Race Monitor · Analog dan HDZero

Lanjutkan repo lokal `ark-race-monitor` sampai menjadi monitor balap FPV yang dapat dipakai panitia di Mac Apple Silicon. Implementasikan dan uji langsung. Gunakan **Rust dengan egui melalui eframe 0.37**, seperti Whoop Race Studio. Pertahankan aplikasi desktop native, tanpa WebView atau server web untuk tampilan lokal. Komunikasi, UI dan dokumentasi dalam bahasa Indonesia.

## Mulai dari yang ada

1. Baca instruksi proyek, periksa status Git, lalu buka README, `src/main.rs`, `src/config.rs`, `src/scene.rs` dan `bench/`. Prototipe saat ini hanya untuk simulasi. Pertahankan sebagai mode demo yang bisa dipakai tanpa perangkat. Jangan pernah mengisi slot live dengan gambar demo saat sinyal hilang.
2. Pelajari `../ark-tinywhoop` pada revisi `20502c6` sebagai referensi baca saja. Telusuri `desktop/src/device.rs`, `survey.rs`, `survey_view.rs`, `monitor/src/lib.rs`, `analog/README.md` dan `tools/build-kepyur.sh`. Proyek baru harus bisa dibangun tanpa checkout privat di sebelahnya.
3. Audit [PlayRX](https://github.com/scerstt/PlayRX/tree/c7c4f1020a2debfa18ca53963ff449ce23a9096d), khususnya pengelolaan beberapa penerima, pemulihan koneksi, pemindai dan jalur HDZero. Adopsi bagian yang terbukti berguna. Catat revisi, lisensi dan atribusi dependensi. Jangan menyalin branding atau mengimpor seluruh aplikasi. Batas delapan sumber PlayRX jangan ikut terbawa.
4. Untuk analog, mulai dari Kepyur versi Studio. Uji pembanding lokal hanya mengukur pemrosesan I/Q sintetis menjadi RGB di Linux. Periksa perbedaan kualitas gerakan, teks OSD, warna dan biaya filter sebelum memilih konfigurasi. Ukur lagi di Mac. Jangan menyimpulkan latensi kamera ke layar dari waktu CPU.

## Pengalaman operator

- Saat dibuka, tampilkan **empat sumber independen sekaligus** dalam kisi 2×2. Sediakan 3×3 hingga sembilan sumber. Analog dan HDZero boleh bercampur. Klik video untuk memenuhi layar. Klik lagi atau Esc untuk kembali ke kisi dan keadaan jendela sebelumnya. Angka 1–9 memilih pilot, F mengganti layar penuh. Pergantian tampilan tidak boleh membuka ulang penerima atau menghentikan sumber lain.
- Pertahankan gaya gelap Studio, celah tipis, nama dan nomor pilot terbaca dari jauh, penanda warna konsisten, rasio 4:3 atau 16:9 benar, OSD tidak terpotong. Sediakan tampilan bersih untuk penonton. Bedakan kosong, mencari, terkunci, sinyal hilang, gambar kedaluwarsa dan USB lepas. Tampilkan tanda pisah untuk angka yang belum diukur.
- Halaman **Sumber video** berisi daftar slot, pratinjau, nama pilot, penerima, jenis video, band, kanal, MHz, deteksi format, pindai, terapkan dan batal. Simpan profil lokal secara atomik. Tolak satu dongle untuk dua slot, beri peringatan kanal dengan MHz sama. Batalkan perubahan yang gagal tanpa merusak slot lain.

## Penerima dan pemindaian

- Target pertama TP-Link Archer T3U Plus USB 3, VID:PID `2357:0138`. Deteksi USB dan pemindaian frekuensi adalah dua aksi terpisah. Gunakan satu penerima per kanal simultan. Pilih perangkat spesifik saat membuka, memindai dan menyambung kembali. Hindari `open(-1)`. Gunakan identitas unik bila tersedia, jika tidak gunakan jalur port fisik dan minta pemetaan ulang jika ambigu. Uji beberapa dongle identik dan urutan colok berbeda.
- Analog memakai NTSC/PAL dan tabel kanal Studio termasuk Raceband serta Low Band. Gabungkan alias MHz, urutkan hasil berdasarkan sinkronisasi video dan stabilitas. Untuk HDZero gunakan decoder nyata, uji Raceband R1–R8 dan deteksi mode otomatis. Terima hasil hanya setelah ada frame digital yang valid. Tampilkan kemajuan, batas tunggu dan tombol batal.
- Pindai lewat dongle bebas. Jika semua sibuk, tawarkan jeda satu sumber dengan konfirmasi, pulihkan kanal awal setelah batal, gagal atau selesai tanpa pilihan. Jangan mengganggu pilot lain. Perlihatkan kecepatan sambungan dan beban per pengendali USB bila tersedia. Empat sumber aktif dengan pemindaian tanpa jeda memerlukan penerima kelima.
- Pisahkan pembacaan USB dan dekode tiap sumber dari thread UI. Batasi antrean, sajikan frame terbaru, pakai ulang buffer dan tekstur, bangunkan egui saat ada gambar baru. Hindari kompresi JPEG per frame untuk layar lokal. Hitung frame yang dilewati. Pisahkan statistik USB, dekode, antrean, unggah tekstur dan presentasi.

## Bukti selesai

- Uji 1, 4 dan 9 sumber dengan input bergerak independen bernomor. Sertakan kehilangan sinyal, input lambat, cabut-pasang, pembatalan scan, konflik pemetaan, perubahan ukuran, Retina, layar penuh dan pemulihan profil. Jalankan minimal 10 menit pada empat sumber. Laporkan FPS per sumber, frame hilang, p50/p95/p99 umur frame, CPU, RAM dan laju USB. Uji fisik empat kanal dan HDZero dilaporkan terpisah bila perangkat tersedia. Jika perangkat kurang, lanjutkan semua pengujian yang bisa dilakukan dan jelaskan sisa validasi.
- Bandingkan baseline dan kandidat pada sumber, perangkat, durasi dan kualitas yang sama. Untuk klaim kamera ke layar gunakan pengukuran optik eksternal. Jaga usia frame tetap terkendali saat salah satu sumber macet.
- Gunakan direktori sementara sendiri di `ubuntu-build` untuk tes host dan `mac-kantor` untuk build macOS. Bersihkan setelah pengujian. Serahkan kode, cara menjalankan, panduan sambungan, tangkapan layar simulasi dan tabel hasil yang bisa diulang. Aplikasi hanya menerima video lomba yang diizinkan. Jangan mengirim kontrol drone, mengubah firmware, menyimpan rekaman pribadi ke Git atau mengunggah repo.
