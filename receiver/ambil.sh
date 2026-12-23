#!/usr/bin/env bash
# Ambil sumber terbuka pada revisi yang dikunci, lalu terapkan patch dari repo ini.
# Pemakaian: ambil.sh <direktori-baru>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mkdir "${1:?Gunakan ambil.sh direktori-baru}"
cd "$1"

ambil() { # direktori, repo GitHub, revisi penuh, [bagian yang diperlukan ...]
  local dir=$1 repo=$2 rev=$3
  shift 3
  git init -q "$dir"
  git -C "$dir" config core.autocrlf false
  git -C "$dir" remote add origin "https://github.com/$repo.git"
  if (($#)); then git -C "$dir" sparse-checkout set --no-cone "$@"; fi
  git -C "$dir" fetch -q --depth 1 --no-tags --filter=blob:none origin "$rev"
  git -C "$dir" checkout -q --detach FETCH_HEAD
  test "$(git -C "$dir" rev-parse HEAD)" = "$rev"
}
ambil kepyur gilankpam/kepyur 16139da7e41820cfb44cda711f23e8c7dbb2c30c /native/ /LICENSE
ambil wifi-sdr gilankpam/wifi-sdr 802ecaeab7fb49e10682771750200ab4d64227c0 /src/ /README.md
ambil devourer snokvist/devourer aa669e87aee57629516e8daf8a09a2035e2151e2
ambil fpvdroid Auburn/fpvDROID a03c0bb8685ceb8563658a37144c06b020eeb72e \
  /native/ /README.md /THIRD_PARTY_NOTICES.md /android/app/src/main/assets/osd/
ambil libusb libusb/libusb 87a55632db62c9bdc58cd31d3ccfa673f1bb017f

for p in "$here"/patches/*.patch; do
  repo=$(basename "$p")
  git -C "${repo%%-0*}" apply --whitespace=nowarn "$p"
done
echo "Sumber siap di $PWD"
