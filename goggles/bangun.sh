#!/usr/bin/env bash
# Bangun penerima goggles DJI ark-goggles. Hasilnya di goggles/keluaran/.
# Perlu Rust, kompiler C, make dan jaringan saat pertama kali.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
version=9.0.1
sum=cf38e0e28c7e5605942c4a77755349b0145804a397af37eb1fb4c77cb237f635
export ARK_FFMPEG=$here/ffmpeg
# Hanya dekoder dan pemilah H.264. Tanpa bagian GPL, jadi lisensinya LGPL-2.1.
if [[ ! -f $ARK_FFMPEG/$version ]]; then
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  curl -fsSL --retry 4 -o "$work/ffmpeg.tar.xz" "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz"
  echo "$sum  $work/ffmpeg.tar.xz" | shasum -a 256 -c - >/dev/null
  tar -xf "$work/ffmpeg.tar.xz" -C "$work"
  cd "$work/ffmpeg-$version"
  flags=-O3
  if [[ $(uname -s) = Darwin ]]; then flags="$flags -mmacosx-version-min=13.3"; fi
  ./configure --prefix="$work/isi" --extra-cflags="$flags" --enable-pic --disable-shared --disable-everything \
    --enable-decoder=h264 --enable-parser=h264 --disable-programs --disable-doc --disable-avdevice --disable-avformat \
    --disable-avfilter --disable-swscale --disable-swresample --disable-network --disable-autodetect --disable-debug \
    >"$work/log" 2>&1 || { tail -30 "$work/log" >&2; exit 1; }
  { make -j "$(getconf _NPROCESSORS_ONLN)" && make install; } >"$work/log" 2>&1 || { tail -30 "$work/log" >&2; exit 1; }
  cp COPYING.LGPLv2.1 "$work/isi/"
  touch "$work/isi/$version"
  if [[ -e $ARK_FFMPEG ]]; then rm -r "$ARK_FFMPEG"; fi
  mv "$work/isi" "$ARK_FFMPEG"
fi
cd "$here"
export MACOSX_DEPLOYMENT_TARGET=13.3
cargo build --release --locked --target-dir "$here/target"
mkdir -p keluaran
cp target/release/ark-goggles keluaran/
ls -l keluaran
