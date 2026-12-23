#!/usr/bin/env bash
# Mutu gambar dan biaya CPU dekoder analog terhadap gambar yang benar-benar dilihat kamera maya.
# Pembandingnya dekoder PlayRX dengan pengaturan gambar terbaiknya. Pemakaian: bench/mutu.sh hasil.csv
set -euo pipefail
out=${1:?Gunakan bench/mutu.sh hasil.csv}
here=$(cd "$(dirname "$0")/../receiver" && pwd)
"$here/bangun.sh" >/dev/null
sources=$(sed -n 's/^SUMBER:PATH=//p' "$here/build/CMakeCache.txt")
rx=c7c4f1020a2debfa18ca53963ff449ce23a9096d kp=0083f5b661b5db8ffc7f6a064ae57a1aca0b4186
play=$here/sumber/playrx-${rx:0:8}
if [[ ! -d $play ]]; then
  tmp=$(mktemp -d "$here/sumber/baru.XXXXXX")
  for one in "rx scerstt/PlayRX $rx" "kp gilankpam/kepyur $kp"; do
    read -r dir repo rev <<<"$one"
    git init -q "$tmp/$dir"
    git -C "$tmp/$dir" fetch -q --depth 1 --no-tags "https://github.com/$repo.git" "$rev"
    git -C "$tmp/$dir" checkout -q --detach FETCH_HEAD
  done
  test "$(git -C "$tmp/rx" rev-parse HEAD:third_party/kepyur)" = "$kp"
  git -C "$tmp/kp" apply --whitespace=nowarn "$tmp"/rx/patches/kepyur-00*.patch
  mv "$tmp/kp" "$play"
fi
build=$here/build
cmake -S "$here" -B "$build" -DSUMBER="$sources" -DPLAYRX_KEPYUR="$play" >/dev/null
cmake --build "$build" --target mutu mutu-playrx -j "$(getconf _NPROCESSORS_ONLN)" >/dev/null

# ganda: bidang tampil dengan baris digandakan, cara paling sederhana. gpu: jalur aplikasi ini. halus: penghalusan baris di
# CPU milik Kepyur. playrx: comb adaptif, garis halus, warna tepi dan still weave. playrx-ringan: tanpa tiga terakhir.
export BUILD=$build WORK BIDANG=${BIDANG:-100}
WORK=$(mktemp -d)
trap 'rm -r "$WORK"' EXIT
i=100
for kind in NTSC PAL; do
  for cn in 40 15.4 8; do
    for v in "mutu ganda 20" "mutu gpu 20" "mutu halus 20" "mutu-playrx playrx 20" "mutu-playrx playrx-ringan 20" "mutu gpu 40"; do
      read -r tool name rate <<<"$v"
      echo $((i += 1)) "$tool" "$name" "$kind" "$rate" "$cn"
    done
  done
done | xargs -P "${PROSES:-3}" -n 6 bash -c '
  "$BUILD/$1" "$2" "$3" "$4" "$5" "$BIDANG" "$WORK/$2-$3-$4-$5.ppm" >"$WORK/$0.csv" 2>>"$WORK/catatan.txt"'
echo 'jalur,sinyal,msps,cn_db,gambar,tak_terbaca,cpu_ms,cpu_p95_ms,teks,judul,garis,miring,gerak,angka,warna,kedip' >"$out"
cat "$WORK"/*.csv >>"$out"
if [[ -n ${GAMBAR:-} ]]; then mkdir -p "$GAMBAR" && cp "$WORK"/*.{ppm,txt} "$GAMBAR"; fi
column -s, -t "$out"
