# Ark Race Monitor

Prototipe monitor lomba FPV berbasis **Rust, egui dan eframe 0.37**. Buka [prompt implementasi](PROMPT-OPUS.md) untuk melanjutkan integrasi penerima, atau [hasil uji dekoder](bench/README.md) untuk melihat perbandingan analog.

## Mencoba prototipe

Jalankan `cargo run --locked --release` pada host pengembangan. Gambar di `design/demo/` adalah sembilan sudut lintasan sintetis yang dibuat untuk pratinjau. Semuanya statis. Prototipe tidak mengakses USB, kamera, radio atau jaringan. Pengaturan berlaku selama aplikasi terbuka.

| Aksi | Hasil |
|---|---|
| Buka aplikasi | Empat pilot pada kisi 2×2 |
| Pilih 3×3 | Sembilan pilot |
| Klik gambar atau tekan angka pilot | Fokus satu pilot di layar penuh |
| Klik lagi atau tekan Esc | Kembali ke kisi sebelumnya |
| F | Ganti mode jendela dan layar penuh |
| Sumber video | Pilih slot, nama pilot, penerima, sistem dan kanal |
| Deteksi USB | Tampilkan sepuluh penerima contoh |
| Pindai analog atau Verifikasi kanal | Simulasikan pemakaian penerima cadangan dan tampilkan hasil |
| Terapkan | Simpan perubahan di memori dan peringatkan jika ada frekuensi ganda |

## Keputusan teknis

Pertahankan tekstur native egui dan gunakan jalur analog Studio sebagai titik awal. Dalam [uji I/Q sintetis](bench/results.csv) empat proses, dekoder ini memakai sekitar 27% waktu CPU yang dibutuhkan konfigurasi PlayRX yang diuji. Biaya filter dan ukuran keluaran berbeda. Kualitas visual, latensi di Mac dan HDZero masih perlu diuji dengan masukan sebanding.

- [PlayRX 0.9.3.74](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/README.md#L18-L75) menyediakan hingga delapan video. [Kode pengelola slot](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/src/feeds/feed_server.h#L23-L30) cocok dipelajari untuk menjaga nomor pilot tetap stabil. Monitor ini menyiapkan sembilan slot sendiri.
- [Mode latensi rendah per baris](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/README.md#L41-L65) khusus Windows. Jalur Live biasa [mengirim JPEG](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/src/feeds/feed_server.cpp#L590-L626) ke [penampil web](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/web/arx.js#L199-L233).
- [Pemindaian analog](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/src/radio/radio.cpp#L924-L982) dan [pemilihan format HDZero](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/README.md#L67-L76) perlu indikator berbeda. Pada HDZero konfirmasi gambar valid pada kanal Raceband. Deteksi energi saja belum membuktikan ada video digital.
- [Kepyur pada versi Studio](https://github.com/gilankpam/kepyur/blob/16139da7e41820cfb44cda711f23e8c7dbb2c30c/native/tools/kp_live.cpp#L82-L96) memakai `radio.open(-1)`. Pilih dongle tertentu sebelum mengaktifkan banyak sumber agar pilot tidak tertukar ketika USB disambung ulang.
- Dalam rancangan satu dongle per kanal, siapkan empat penerima untuk empat pilot. Pemindaian tanpa menjeda keempat sumber memakai penerima kelima. [Panduan USB PlayRX](https://github.com/scerstt/PlayRX/blob/c7c4f1020a2debfa18ca53963ff449ce23a9096d/README.md#L133-L140) memperkirakan sekitar dua penerima per pengendali USB 3. Hitung pengendali independen dan periksa beban nyata sebelum membeli banyak dongle. Jumlah port hub sendiri belum menentukan kapasitas.

## Uji pengembangan

Gunakan `cargo fmt --check`, `cargo test --locked` dan `cargo clippy --locked --all-targets -- -D warnings`. Cek manual tampilan 2×2, pilih 3×3, klik pilot 09, tekan Esc, buka Sumber video dan coba kedua jenis pencarian. Hasil simulasi harus muncul tanpa menggerakkan mouse. Pengujian ini terpisah dari pengukuran dekoder di direktori `bench/`.
