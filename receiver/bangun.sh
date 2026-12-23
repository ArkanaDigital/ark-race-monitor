#!/usr/bin/env bash
# Bangun pembantu penerima ark-rx dan versi simulasinya. Hasilnya di receiver/keluaran/.
# Perlu git, cmake 3.22 atau lebih baru, kompiler C++20 dan jaringan saat pertama kali.
#   macOS:  xcode-select --install; brew install cmake
#   Linux:  apt install git cmake make pkg-config g++-12 libusb-1.0-0-dev   (hanya diuji untuk simulasi)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# Direktorinya diberi nama dari isi ambil.sh dan patch, jadi revisi baru selalu diambil ulang.
name=$(cat "$here/ambil.sh" "$here"/patches/*.patch | git hash-object --stdin | cut -c1-12)
sources=$here/sumber/$name
if [[ ! -d $sources ]]; then
  mkdir -p "$here/sumber"
  fresh=$(mktemp -d "$here/sumber/baru.XXXXXX")
  "$here/ambil.sh" "$fresh/isi"
  mv "$fresh/isi" "$sources"
  rmdir "$fresh"
fi
cmake -S "$here" -B "$here/build" -DSUMBER="$sources"
cmake --build "$here/build" --target ark-rx ark-rx-sim -j "$(getconf _NPROCESSORS_ONLN)"
mkdir -p "$here/keluaran"
cp "$here/build/ark-rx" "$here/build/ark-rx-sim" "$sources/fpvdroid/android/app/src/main/assets/osd/BTFL_000.bmp" "$here/keluaran/"
ls -l "$here/keluaran"
