#!/usr/bin/env bash
# Linux x86_64, dari direktori sementara berisi bench/ dan studio/analog/.
set -euo pipefail
test -f bench/linux/field.cpp && test -f studio/analog/Cargo.toml
test ! -e out
export CARGO_TARGET_DIR="$PWD/target"
fetch_rev(){
  dir=$1; repo=$2; rev=$3
  git init -q "$dir"
  git -C "$dir" fetch --quiet --depth=1 --no-tags "https://github.com/$repo.git" "$rev"
  git -C "$dir" checkout --quiet --detach FETCH_HEAD
  test "$(git -C "$dir" rev-parse HEAD)" = "$rev"
}
fetch_rev rx scerstt/PlayRX c7c4f1020a2debfa18ca53963ff449ce23a9096d
fetch_rev kp gilankpam/kepyur 16139da7e41820cfb44cda711f23e8c7dbb2c30c
fetch_rev play gilankpam/kepyur 0083f5b661b5db8ffc7f6a064ae57a1aca0b4186

test "$(git -C rx rev-parse HEAD:third_party/kepyur)" = "$(git -C play rev-parse HEAD)"
(cd play && git apply --whitespace=nowarn ../rx/patches/kepyur-00*.patch)
cargo build --locked --release --manifest-path studio/analog/Cargo.toml
# Hanya objek DSP yang dipakai FrontEnd. Tanpa radio, layar atau driver USB.
# dc_restore dan stabilize terpisah dari jalur ini dan memerlukan compiler lebih baru.
for impl in kp play; do
  (
    cd "$impl/native/dsp"
    printf '%s\n' *.cpp | grep -vE '^(dc_restore|stabilize)\.cpp$' |
      xargs -n1 -P5 g++ -std=c++20 -O3 -DNDEBUG -pthread -ffast-math -I. -c
  )
done
for impl in kp play; do
  defs=()
  if [[ $impl = play ]];then defs=(-DPLAY_RX);fi
  g++ -std=c++20 -O3 -DNDEBUG -pthread -ffast-math "${defs[@]}" -I"$impl/native/dsp" bench/linux/field.cpp "$impl"/native/dsp/*.o -o "field-$impl"
done
for noise in 0.12 0.28;do
  target/release/iqgen --frames 200 --rate 20 --seed 65 --noise "$noise" > "$noise.cs16"
done
mkdir -p out
for feeds in 1 4; do
  for noise in 0.12 0.28;do
    for round in 1 2;do
      variants=(kp play lite)
      if [[ $round == 2 ]];then variants=(lite play kp);fi
      for v in "${variants[@]}";do
        impl=$v; detail=1
        if [[ "$v" = lite ]];then impl=play;detail=0;fi
        start=$(($(date +%s%3N)+1200))
        pids=()
        for ((i=0;i<feeds;++i));do
          f="out/$feeds-$noise-$round-$v-$i"
          taskset -c "$((2+i))" "./field-$impl" "$noise.cs16" "$start" "$detail" >"$f.txt" 2>"$f.log" &
          pids+=("$!")
        done
        for pid in "${pids[@]}"; do wait "$pid" || { echo "Gagal $f";exit 1; };done
        echo "$feeds $noise $round $v"
      done
    done
  done
done
node bench/linux/summary.mjs > results.csv
cat results.csv
