#!/usr/bin/env bash
# Rakit ulang dua program kecil yang dijalankan di chip penerima selama menerima (stream8822b.h dan
# stream8822c.h), dari sumber wifi-sdr yang revisinya dikunci di ambil.sh. Program ini hanya dimuat ke RAM
# chip dan hilang saat dongle dicabut. Perlu Linux dengan binutils-mipsel-linux-gnu dan xxd.
# Pemakaian: rakit.sh <wifi-sdr/src/fw> <direktori-kerja>, lalu salin kedua berkas .h dari direktori kerja itu.
set -euo pipefail
src=$(cd "$1" && pwd)
mkdir -p "$2"
cd "$2"
rakit() { # nama, alamat muat
  mipsel-linux-gnu-as -EL -march=mips32r2 -mips16 -mmips16e2 "$src/$1.S" -o "$1.o"
  mipsel-linux-gnu-ld -EL -Ttext="$2" -e _start -o "$1.elf" "$1.o"
  mipsel-linux-gnu-objcopy -O binary -j .text "$1.elf" "$1.bin"
  xxd -i "$1.bin" "$1.h"
}
rakit stream8822b 0x80000230
rakit stream8822c 0x8003003c
