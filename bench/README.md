# Alat ukur

Hasil dan batasnya ada di [docs/pengukuran.md](../docs/pengukuran.md). Semua alat memakai pemancar simulasi dengan dekoder yang asli. Tidak ada yang memancar.

## Aplikasi di layar

Bangun aplikasi dan penerimanya, lalu jalankan empat sumber selama satu menit:

```bash
receiver/bangun.sh && cargo build --release --locked
```

```bash
python3 bench/uji_layar.py --sumber 4 --detik 60
```

Setiap sumber mengirim gambar bergerak dengan nomor sumber dan nomor bidangnya sendiri. Gambar yang tertukar, hilang atau mundur langsung terhitung. Hasilnya di `runs/uji/`. Pakai `--help` untuk sumber sembilan, ukuran jendela dan gangguan seperti sinyal hilang atau dongle dicabut.

`tampil.swift` menambahkan kapan gambar benar-benar ditampilkan penyusun layar macOS. Alat ini hanya merekam jendela aplikasi uji dan macOS akan meminta izin Rekam Layar.

```bash
mkdir -p runs && swiftc -O bench/tampil.swift -o runs/tampil
```

```bash
python3 bench/uji_layar.py --sumber 4 --detik 60 --tampil runs/tampil
```

## Mutu dan biaya dekoder analog

Membandingkan gambar hasil dekode dengan gambar kamera simulasi yang sebenarnya, untuk dekoder aplikasi ini dan dekoder PlayRX. Sinyal, komputer dan jumlah bidangnya sama.

```bash
bench/mutu.sh runs/mutu.csv
```

Hasil yang dipakai di dokumentasi ada di [mutu.csv](mutu.csv).

## Perbandingan awal di Linux

[linux/](linux/README.md) berisi pengukuran sebelum aplikasinya jadi.
