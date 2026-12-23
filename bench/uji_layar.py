#!/usr/bin/env python3
"""Ukur aplikasi yang sesungguhnya di layar dengan dongle dan pemancar maya. Dekodernya asli, gambarnya bergerak dan
bernomor, dan setiap sumber berbeda. Hasilnya bukan pengukuran radio maupun latensi kamera ke layar.

contoh:
  python3 bench/uji_layar.py --sumber 4 --detik 60
  python3 bench/uji_layar.py --sumber 4 --detik 50 --cerita "5 hilang 2, 12 kembali 2, 18 cabut 3, 26 pasang 3 8 1"

perintah cerita, diawali detiknya: hilang N, kembali N, cabut N, pasang N BUS PORT, macet N, lambat N, lancar N
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MHZ = {"R1": 5658, "R2": 5695, "R3": 5732, "R4": 5769, "R5": 5806, "R6": 5843, "R7": 5880, "R8": 5917, "L5": 5510}
# HDZero 720p60 dan 540p90 di R7 dan R2, satu-satunya Raceband yang tepat di kelipatan 5 MHz milik penerima.
CHANNELS = ["R1", "R3", "R7", "R8", "R2", "R4", "R5", "R6", "L5"]
MIX = ["NTSC", "PAL", "HDZ720", "NTSC", "HDZ540", "PAL", "NTSC", "HDZ1080", "NTSC"]
NAMES = ["Vector", "Orbit", "Nova", "Blitz", "Volt", "Ember", "Glide", "Zenith", "Atlas"]


def mac(i):
    return f"02:00:00:00:00:{i + 1:02x}"


class Stage:
    """Panggung simulasi. Berkasnya dibaca ulang oleh ark-rx-sim setiap kali berubah."""

    def __init__(self, path, kinds):
        self.path = path
        self.dongles = {i: [i // 2 + 1, i % 2 + 1, ""] for i in range(len(kinds))}
        self.kinds, self.silent, self.gone = kinds, set(), set()
        self.write()

    def write(self):
        lines = [f"dongle {bus} {port} 5000 {mac(i)} {how}".strip()
                 for i, (bus, port, how) in self.dongles.items() if i not in self.gone]
        lines += [f"vtx {MHZ[CHANNELS[i]]} {kind} {i + 1}" for i, kind in enumerate(self.kinds) if i not in self.silent]
        with open(self.path + ".baru", "w") as f:
            f.write("\n".join(lines) + "\n")
        os.replace(self.path + ".baru", self.path)

    def act(self, what, i, *rest):
        i = int(i) - 1
        if what in ("hilang", "kembali"):
            (self.silent.add if what == "hilang" else self.silent.discard)(i)
        elif what == "cabut":
            self.gone.add(i)
        elif what == "pasang":
            self.gone.discard(i)
            if rest:
                self.dongles[i][:2] = rest
        else:
            self.dongles[i][2] = {"macet": "macet", "lambat": "lambat", "lancar": ""}[what]
        self.write()


def seconds(text):
    """waktu CPU dari ps, misalnya 1:02.50"""
    total = 0.0
    for part in text.replace("-", ":").split(":"):
        total = total * 60 + float(part)
    return total


def processes(root):
    """{pid: (nama, detik CPU, MB)} untuk aplikasi dan semua pembantunya"""
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,time=,rss=,comm="], capture_output=True, text=True).stdout
    rows = [line.split(None, 4) for line in out.splitlines()]
    mine = {}
    for pid, ppid, cpu, rss, name in rows:
        if int(pid) == root or int(ppid) == root:
            mine[int(pid)] = (os.path.basename(name), seconds(cpu), int(rss) / 1024)
    return mine


def gpu():
    """beban GPU seluruh komputer dalam persen, atau None"""
    try:
        out = subprocess.run(["ioreg", "-r", "-d", "1", "-c", "IOAccelerator"], capture_output=True, text=True).stdout
        return max(int(v) for v in re.findall(r'"Device Utilization %"=(\d+)', out))
    except (OSError, ValueError):
        return None


def percentiles(values):
    values = sorted(values)
    return [round(values[min(len(values) - 1, len(values) * q // 100)], 2) for q in (50, 95, 99)] if values else None


def on_screen(lines, slot, trail, digital):
    """Umur gambar (ms) saat penyusun layar menampilkannya, dari baris terakhirnya tiba lewat USB."""
    # Nomor bidang berulang setiap beberapa menit, jadi yang dicocokkan selalu kedatangan terakhir sebelum tampil.
    trail, arrived, ages, seen = sorted(trail, key=lambda r: -r[1]), {}, [], None
    for line in lines:
        t, which, *cells = line.split()
        if int(which) != slot:
            continue
        while trail and trail[-1][1] <= float(t):
            n, at = trail.pop()
            arrived[n] = at
        v = [float(c) for c in cells]
        if v[0] - v[1] < 60:
            continue
        n = 0
        # Bit terendah nomor bidang analog tampak bergaris karena kedua bidangnya disatukan, jadi hanya bidang genap
        # yang waktunya bisa dibaca.
        for c in v[6:] if digital else v[6:19]:
            n = n << 1 | (c > (v[0] + v[1]) / 2)
        n = n if digital else n << 1
        if n != seen and seen is not None and n in arrived:
            ages.append((float(t) - arrived[n]) * 1e3)
        seen = n
    return ages


def middle(values):
    values = sorted(v for v in values if v is not None)
    return values[len(values) // 2] if values else None


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--aplikasi", default=os.path.join(REPO, "target/release/ark-race-monitor"))
    p.add_argument("--pembantu", default=os.path.join(REPO, "receiver/keluaran/ark-rx-sim"))
    p.add_argument("--sumber", type=int, default=4)
    p.add_argument("--jenis", default="campur", help="campur, atau satu jenis untuk semua: NTSC, PAL, HDZ720, ...")
    p.add_argument("--detik", type=float, default=60)
    p.add_argument("--ukuran", default="", help="misalnya '1512 945'")
    p.add_argument("--tekan", default="", help="tombol sebelum mengukur, misalnya 'F' atau '3 P'")
    p.add_argument("--cerita", default="")
    p.add_argument("--keluaran", default="", help="direktori hasil")
    p.add_argument("--nama", default="")
    p.add_argument("--tampil", default="", help="alat dari bench/tampil.swift, untuk mengukur sampai penyusun layar")
    p.add_argument("lain", nargs="*", help="argumen lain untuk aplikasi, setelah --")
    a = p.parse_args()

    kinds = MIX[: a.sumber] if a.jenis == "campur" else [a.jenis] * a.sumber
    name = a.nama or f"{a.sumber}-sumber"
    work = tempfile.mkdtemp(prefix="ark-layar.")
    out = os.path.abspath(a.keluaran or os.path.join(REPO, "runs/uji"))
    os.makedirs(out, exist_ok=True)
    report, shot = os.path.join(out, name + ".json"), os.path.join(out, name + ".jpg")
    stage = Stage(os.path.join(work, "panggung.txt"), kinds)
    slots = [{"nama": NAMES[i], "sistem": "hdzero" if i < a.sumber and kinds[i].startswith("HDZ") else "analog",
              "kanal": CHANNELS[i], "rasio": "otomatis",
              "penerima": {"mac": mac(i), "usb3": None, "usb2": None} if i < a.sumber else None} for i in range(9)]
    with open(os.path.join(work, "profil.json"), "w") as f:
        json.dump({"versi": 1, "kisi": 2 if a.sumber <= 4 else 3, "slot": slots}, f)
    steps = [f"ukuran {a.ukuran}"] if a.ukuran else []
    steps += ["siap"] + [f"tekan {k}" for k in a.tekan.split()] + ["tunggu 2"]
    steps += [f"ukur {a.detik} {work}/laporan.json" + " jejak" * bool(a.tampil), f"potret {shot}", "tutup"]
    with open(os.path.join(work, "skenario.txt"), "w") as f:
        f.write("\n".join(steps))

    env = {**os.environ, "ARK_RX": a.pembantu, "ARK_SIM": stage.path, "ARK_PROFIL": os.path.join(work, "profil.json")}
    calm = middle([gpu() for _ in range(5)])
    app = subprocess.Popen([a.aplikasi, "--skenario", os.path.join(work, "skenario.txt"), *a.lain], env=env,
                           stdout=subprocess.PIPE, text=True)
    began, seen, busy, places, screen, measuring = time.time(), [], [], [], [], threading.Event()

    def watch():
        for line in app.stdout:
            if line.startswith('{"tanda"'):
                measuring.set()
                places.extend(json.loads(line)["tanda"])
                if not a.tampil:
                    continue
                rows = [" ".join(map(str, where)) for _, *where in places]
                got = subprocess.run([a.tampil, str(app.pid), str(a.detik - 2), *rows], capture_output=True, text=True)
                screen.extend(got.stdout.splitlines())
                sys.stderr.write(got.stderr)

    watcher = threading.Thread(target=watch, daemon=True)
    watcher.start()
    try:
        while app.poll() is None and not measuring.wait(0.1):
            if time.time() - began > 60:
                sys.exit("tidak semua sumber menghasilkan gambar")
        start = time.time()

        def tell():
            for line in filter(None, (s.strip() for s in a.cerita.split(","))):
                at, *what = line.split()
                time.sleep(max(0, start + float(at) - time.time()))
                stage.act(*what)

        threading.Thread(target=tell, daemon=True).start()
        limit = began + a.detik + 60
        while app.poll() is None and time.time() < limit:
            if time.time() - start < a.detik - 2:
                seen.append((time.time(), processes(app.pid)))
                busy.append(gpu())
            time.sleep(1)
        if app.poll() is None:
            app.terminate()
            sys.exit("aplikasi melewati batas waktu, ditutup")
    finally:
        if app.poll() is None:
            app.kill()

    watcher.join(10)
    with open(os.path.join(work, "laporan.json")) as f:
        result = json.load(f)
    for s in result["sumber"]:
        trail, order = s.pop("jejak"), [n for n, *_ in places]
        if screen and s["slot"] in order:
            ages = on_screen(screen, order.index(s["slot"]), trail, kinds[s["slot"] - 1].startswith("HDZ"))
            s["layar_ms_p50_p95_p99"], s["layar_terbaca"] = percentiles(ages), len(ages)
    shutil.rmtree(work)
    (t0, first), (t1, last) = seen[0], seen[-1]
    same = [pid for pid in last if pid in first]
    use = {pid: 100 * (last[pid][1] - first[pid][1]) / (t1 - t0) for pid in same}
    result["aplikasi"] = {
        "cpu_persen": round(use.get(app.pid, 0), 1),
        "ram_mb_awal_akhir": [round(first[app.pid][2]), round(last[app.pid][2])],
        "ram_mb_per_menit": [round(row[app.pid][2]) for _, row in seen[::60] if app.pid in row],
    }
    helpers = [pid for pid in same if pid != app.pid and last[pid][0] == "ark-rx-sim"]
    result["pembantu"] = {
        "catatan": "termasuk pembuatan sinyal maya, jadi lebih berat daripada dongle sungguhan",
        "cpu_persen": round(sum(use[pid] for pid in helpers), 1),
        "ram_mb": round(sum(last[pid][2] for pid in helpers)),
    }
    result["gpu_persen_tenang_uji"] = [calm, middle(busy)]
    result["jenis"], result["cerita"] = kinds, a.cerita
    covered = set(result["tertutup"])
    for k, s in enumerate(result["sumber"]):  # yang terlewat selagi jendelanya tertutup bukan karena aplikasinya lambat
        s["dilewati"] = sum(row[k][2] for t, row in enumerate(result["per_detik"]) if t not in covered)
    with open(report, "w") as f:
        json.dump(result, f, ensure_ascii=False)
    show(result)
    print(f"\n{report}\n{shot}")


def show(r):
    print(f"{r['detik']} detik, {r['bingkai_per_detik']} bingkai per detik, tukar layar {r['tukar_ms_p50_p95_p99']} ms, "
          f"aplikasi {r['aplikasi']['cpu_persen']} % CPU {r['aplikasi']['ram_mb_awal_akhir']} MB, "
          f"pembantu {r['pembantu']['cpu_persen']} % CPU, GPU {r['gpu_persen_tenang_uji']} %")
    if r["tertutup"]:
        print(f"Jendela tertutup aplikasi lain selama {len(r['tertutup'])} detik. Detik itu tidak ikut dihitung.")
    print("Layar tersendat lebih dari 100 ms [detik ke-, lama ms, sesudah gambar selesai ms]:", r["tersendat"] or "tidak pernah")
    if any("layar_ms_p50_p95_p99" in s for s in r["sumber"]):
        print("Umur saat ditampilkan penyusun layar, p50/p95/p99 ms: " +
              ", ".join(f"{s['slot']}: {s.get('layar_ms_p50_p95_p99')} ({s.get('layar_terbaca')})" for s in r["sumber"]))
    odd = [[s["slot"], *o] for s in r["sumber"] for o in s["tanda"]["aneh"]]
    if odd:
        print("Tanda yang tidak cocok [slot, detik ke-, sumber, nomor, nomor sebelumnya]:", odd)
    print("| Slot | Jenis | USB MB/s | Masuk/s | Tampil/s | Dilewati | Hilang | Mundur | Sumber | Dekode | Antrean | Unggah | Gambar | Total p50/p95/p99 ms |")
    print("|" + " --- |" * 14)
    for s, kind in zip(r["sumber"], r["jenis"]):
        ms, mark = s["ms_p50_p95_p99"], s["tanda"]
        cell = [" / ".join(f"{v:.1f}" for v in ms[k] or []) or "—" for k in ("Dekode", "Antrean", "Unggah", "Gambar", "Total")]
        rate = "—" if s["usb_mb_s"] is None else f"{s['usb_mb_s']:.0f}"
        print("| " + " | ".join(map(str, [s["slot"], kind, rate, s["masuk_per_detik"], s["tampil_per_detik"], s["dilewati"],
                                          s["bank_hilang"], mark["mundur"], mark["sumber"], *cell])) + " |")


if __name__ == "__main__":
    main()
