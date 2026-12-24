#!/usr/bin/env python3
"""Uji ark-rx-sim dari ujung ke ujung: dongle dan pemancar maya, tetapi radio, dekoder dan memori bersama yang asli.

    python3 uji_sim.py <ark-rx-sim> [nama uji ...]

Setiap gambar membawa nomor sumber dan nomor bidangnya sendiri, jadi gambar yang tertukar, hilang atau terulang
langsung terlihat."""
import concurrent.futures
import json
import mmap
import os
import signal
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time

import _posixshmem

SLOTS, SLOT_BYTES = 4, 1440 * 1080 * 4
CLOCK = getattr(time, "CLOCK_MONOTONIC_RAW" if sys.platform == "darwin" else "CLOCK_MONOTONIC")
now = lambda: time.clock_gettime(CLOCK)
FONT = os.environ.get("ARK_FONT", "")


class Ring:
    def __init__(self):
        name = f"/ark-uji-{os.getpid()}-{id(self) & 0xFFFFFF:x}"
        size = 64 + SLOTS * (64 + SLOT_BYTES)
        self.fd = _posixshmem.shm_open(name, os.O_CREAT | os.O_EXCL | os.O_RDWR, 0o600)
        _posixshmem.shm_unlink(name)
        os.ftruncate(self.fd, size)
        self.m = mmap.mmap(self.fd, size)
        struct.pack_into("<IIII", self.m, 0, 0x474B5241, 1, SLOTS, SLOT_BYTES)

    def read(self, n):
        at = 64 + (n % SLOTS) * (64 + SLOT_BYTES)
        if struct.unpack_from("<Q", self.m, at)[0] != 2 * n:
            return None
        w, h, field, aspect, tag, _, first, last, ready = struct.unpack_from("<IIiIIIddd", self.m, at + 8)
        px = self.m[at + 64 : at + 64 + w * h * 4]
        if struct.unpack_from("<Q", self.m, at)[0] != 2 * n:
            return None
        return Pic(n, w, h, field, aspect, tag, first, last, ready, px)


class Pic:
    def __init__(self, *a):
        self.n, self.w, self.h, self.field, self.aspect, self.tag, self.first, self.last, self.ready, self.px = a

    def rgb(self, x, y):
        i = (int(y) * self.w + int(x)) * 4
        return tuple(self.px[i : i + 3])

    def luma(self, x, y, half=4):
        vals = []
        for yy in (y - 1, y, y + 1):
            i = (int(yy) * self.w + int(x) - half) * 4
            row = self.px[i : i + 8 * half]
            vals += [0.299 * row[k] + 0.587 * row[k + 1] + 0.114 * row[k + 2] for k in range(0, len(row), 4)]
        return sum(vals) / len(vals)

    def mark(self):
        """(nomor sumber, nomor bidang) yang tertulis di gambarnya, atau None"""
        if self.field >= 0:
            pal = self.h > 260
            start, width = ((132 / 13.5 - 0.49), (720 / 13.5 + 0.77)) if pal else ((122 / 13.5 - 0.49), (720 / 13.5 + 0.77))
            front, active = (10.5, 52.0) if pal else (9.4, 52.6)
            xs = [(front + (40 + 32 * i + 16) / 720 * active - start) / width * self.w for i in range(20)]
            y = 20
        else:
            cell = self.w // 8 // 22 * 8
            xs = [cell * (i + 1) + cell / 2 for i in range(20)]
            y = 24 + cell / 2
        v = [self.luma(x, y) for x in xs]
        if v[0] - v[1] < 60:
            return None
        mid = (v[0] + v[1]) / 2
        bits = "".join("1" if a > mid else "0" for a in v[2:])
        return int(bits[:4], 2), int(bits[4:], 2)


class Rx:
    def __init__(self, scene, bus, port, *more):
        self.ring, self.scene = Ring(), scene
        args = [BIN, "jalan", "--bus", str(bus), "--port", port, "--gambar", str(self.ring.fd), *more]
        if FONT:
            args += ["--font", FONT]
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                  pass_fds=[self.ring.fd], env={**os.environ, "ARK_SIM": scene.path}, text=True, bufsize=1)
        self.status, self.fatal, self.seen, self.times, self.lock = {}, None, [], [], threading.Lock()
        self.log, self.stages = [], []
        self.marks, self.every = True, 50  # piksel hanya disimpan untuk satu dari sekian gambar
        self.out = threading.Thread(target=self._out, daemon=True)
        self.out.start()
        threading.Thread(target=lambda: self.log.extend(self.p.stderr), daemon=True).start()

    def _out(self):
        for line in self.p.stdout:
            if line.startswith("f "):
                t = now()
                pic = self.ring.read(int(line[2:]))
                if pic:
                    pic.seen = t
                    pic.id = pic.mark() if self.marks else None
                    keep = pic if len(self.seen) % self.every == 0 else None
                    if not keep:
                        pic.px = b""
                    with self.lock:
                        self.seen.append(pic)
            else:
                d = json.loads(line)
                if "fatal" in d:
                    self.fatal = d
                elif "stage" in d:
                    self.stages.append(d)
                elif "job" in d:
                    self.status = d

    def send(self, line):
        with self.lock:
            self.seen = []
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()

    def pics(self):
        with self.lock:
            return list(self.seen)

    def until(self, what, limit, why):
        t0 = time.time()
        while time.time() - t0 < limit:
            if what(self):
                return time.time() - t0
            if self.p.poll() is not None and not self.fatal:
                break
            time.sleep(0.02)
        raise AssertionError(f"{why}: tidak terjadi dalam {limit} s; status={json.dumps(self.status)[:900]} fatal={self.fatal} log={self.log[-3:]}")

    def wait(self, limit):
        """Kode keluarnya, setelah baris terakhirnya ikut terbaca."""
        code = self.p.wait(limit)
        self.out.join(limit)
        return code

    def close(self, limit=5):
        if self.p.poll() is None:
            self.p.stdin.close()
        return self.wait(limit)

    def __enter__(self):
        return self

    def __exit__(self, *a):
        if self.p.poll() is None:
            self.p.kill()


WORK = tempfile.TemporaryDirectory(prefix="ark-sim-")  # terhapus sendiri saat uji selesai


class Scene:
    def __init__(self, *lines):
        f, self.path = tempfile.mkstemp(dir=WORK.name)
        os.close(f)
        self.lines = list(lines)
        self.write()

    def write(self, *lines):
        if lines:
            self.lines = list(lines)
        with open(self.path + ".baru", "w") as f:
            f.write("\n".join(self.lines) + "\n")
        os.replace(self.path + ".baru", self.path)


D1, D2 = "dongle 1 2.2 5000 02:00:00:00:00:01", "dongle 2 1 5000 02:00:00:00:00:02"


def quality(pics, who, step, rate):
    """Nomor sumber benar, urutan nomor bidang rapat, laju benar."""
    good = [p for p in pics if p.id]
    assert len(good) >= 0.97 * len(pics), f"{len(pics) - len(good)} dari {len(pics)} gambar tanpa nomor"
    assert {p.id[0] for p in good} == {who}, f"nomor sumber {({p.id[0] for p in good})}, seharusnya {who}"
    gaps = [(b.id[1] - a.id[1]) % 16384 for a, b in zip(good, good[1:])]
    ok = sum(g == step for g in gaps)
    assert ok >= 0.98 * len(gaps), f"urutan putus: {[g for g in gaps if g != step][:10]} dari {len(gaps)}"
    fps = (len(pics) - 1) / (pics[-1].seen - pics[0].seen)
    assert abs(fps - rate) < 0.04 * rate, f"laju {fps:.2f}, seharusnya {rate}"
    age = sorted((p.seen - p.last) * 1000 for p in pics)
    return f"{fps:.2f} gambar/s, dari USB sampai siap p50 {statistics.median(age):.1f} ms, p95 {age[int(.95 * len(age))]:.1f} ms"


def analog(kind, who, rate, lines, *more):
    with Rx(Scene(D1, f"vtx 5658 {kind} {who}"), 1, "2.2", *more) as rx:
        rx.send("analog 5658 7")
        lock = rx.until(lambda r: len([p for p in r.pics() if p.id]) > 5, 10, "kunci")
        time.sleep(1)
        rx.send("analog 5658 8")  # kanal sama, nomor perintah baru
        rx.until(lambda r: r.pics(), 5, "gambar setelah perintah kedua")
        time.sleep(6)
        pics = rx.pics()
        # Di awal masih boleh ada gambar dari perintah pertama. Setelah itu tidak lagi.
        pics = pics[[p.tag for p in pics].index(8):]
        assert {p.tag for p in pics} == {8}, "gambar perintah lama muncul lagi"
        assert {(p.w, p.h) for p in pics} == {(720, lines)}, {(p.w, p.h) for p in pics}
        # Letak baris mengikuti waktu sejak sinkron vertikal. Bidang genap pemancar maya mulai di awal garis pada NTSC
        # (bidang bawah) dan setengah garis lebih awal pada PAL (bidang atas).
        lower = 0 if kind == "NTSC" else 1
        assert all((p.id[1] & 1 == lower) == (p.field == 0) for p in pics[5:] if p.id), "paritas bidang terbalik"
        said = rx.status["radio"]["video"]["std"]
        assert said == kind, said
        text = quality(pics[5:], who, 1, rate)
        code = rx.close()
        assert code == 0, f"kode keluar {code}"
        return f"terkunci {lock:.2f} s, {text}"


def test_ntsc():
    return analog("NTSC", 5, 59.94, 242)


def test_ntsc_40():
    return analog("NTSC", 6, 59.94, 242, "--laju", "40")


def test_pal():
    return analog("PAL", 9, 50, 288)


def hdz(kind, who, size, rate, aspect, mode):
    # Kristal pemancar dan dongle berselisih 26 ppm. Pasangan yang diukur berselisih 13 ppm.
    with Rx(Scene(D1, f"vtx 5731.85 {kind} {who}"), 1, "2.2") as rx:
        rx.send("hdzero 5732 3")
        lock = rx.until(lambda r: len([p for p in r.pics() if p.id]) > 5, 12, "kunci HDZero")
        time.sleep(5)
        pics = rx.pics()[5:]
        assert {(p.w, p.h) for p in pics} == {size}, {(p.w, p.h) for p in pics}
        assert rx.status["hdz"]["mode"] == "HDZero " + mode, rx.status["hdz"]
        assert pics[-1].aspect == aspect, pics[-1].aspect
        text = quality(pics, who, 1, rate)
        code = rx.close()
        assert code == 0, f"kode keluar {code}"
        return f"terkunci {lock:.2f} s, {mode}, {text}, beban {rx.status['hdz']['load']}"


def test_hdz720():
    return hdz("HDZ720", 3, (960, 720), 60, 43, "720p60")


def test_hdz540():
    return hdz("HDZ540", 4, (720, 536), 90, 43, "540p90 crop")


def test_hdz540_sempit():
    return hdz("HDZ540S", 5, (720, 536), 60, 43, "540p60")


def test_hdz_dekat():
    """Pemancar yang makin dekat ke dongle: penguatannya turun di bawah 0 dB, lalu diam di tingkat yang bersih. Yang masih
    terlalu kuat dilaporkan. Yang baru menyala selagi penerimanya menunggu di penguatan puncak juga cepat bersih."""
    near = lambda db: (D1, f"vtx 5473 HDZ540S 5 {-db}")
    scene, gains = Scene(*near(38)), []

    def clean(rx):  # penguatan yang bolak-balik tidak pernah sampai di rentang ini
        h = rx.status.get("hdz", {})
        return 85 <= h.get("level", 0) <= 260 and h["snr"] > 28 and not h["strong"]
    with Rx(scene, 1, "2.2") as rx:
        rx.send("hdzero 5473 1")
        took = rx.until(clean, 3, "sinyal bersih")
        time.sleep(3)
        text = quality(rx.pics()[-120:], 5, 1, 60)
        for db in range(24, 49, 2):
            scene.write(*near(db))
            time.sleep(0.6)
            rx.until(clean, 1.5, f"tenang pada {db} dB")
            gains.append(rx.status["hdz"]["gain"])
        assert gains == sorted(gains, reverse=True) and gains[-1] < -25, gains
        scene.write(*near(75))
        rx.until(lambda r: r.status["hdz"]["strong"], 4, "terlalu kuat")
        scene.write(D1)
        rx.until(lambda r: r.status["hdz"]["gain"] > 30, 4, "penguatan puncak")
        scene.write(*near(38))
        late = rx.until(clean, 2, "pemancar yang menyala belakangan")
    return f"bersih setelah {took:.2f} s, menyala belakangan {late:.2f} s, {text}, penguatan {gains[0]:.0f} sampai {gains[-1]:.0f} dB"


def test_hdz_bersih():
    """Di kanal yang bukan kelipatan 5 MHz, penyaring DC dongle jatuh di pembawa gambar. Latar yang rata tetap harus rata.
    Pita sempit ditala di sampingnya, jadi tidak boleh ada satu kotak pun yang rusak."""
    text = []
    for kind, most in ("HDZ540S", 0), ("HDZ720", 2e-3):
        with Rx(Scene(D1, f"vtx 5473 {kind} 5"), 1, "2.2") as rx:
            rx.every = 3
            rx.send("hdzero 5473 1")
            rx.until(lambda r: len(r.pics()) > 130, 6, "gambar")
            bad = blocks = 0
            for p in (p for p in rx.pics()[30:] if p.px):
                for top, end in (.13, .18), (.33, .38), (.63, .71):  # hanya latar, tanpa tanda dan OSD
                    for y in range(int(p.h * top) // 8 * 8 + 4, int(p.h * end), 8):
                        row = [p.rgb(x, y) for x in range(4, p.w, 8)]
                        flat = [statistics.median(c) for c in zip(*row)]
                        bad += sum(max(abs(a - b) for a, b in zip(px, flat)) > 24 for px in row)
                        blocks += len(row)
        assert blocks > 20000 and bad / blocks <= most, f"{kind}: {bad} dari {blocks} kotak rusak"
        text.append(f"{kind} {100 * bad / blocks:.2f}%")
    return "kotak rusak " + ", ".join(text)


def test_hdz_ganti_pita():
    """Pemancar yang berganti mode selagi ditonton. Pita sempit ditala di samping kanalnya, pita lebar di pusat terdekat."""
    scene, took = Scene(D1, "vtx 5473 HDZ540S 5"), []
    with Rx(scene, 1, "2.2") as rx:
        rx.send("hdzero 5473 1")
        for kind, mode in ("HDZ540S", "540p60"), ("HDZ720", "720p60"), ("HDZ540S", "540p60"):
            scene.write(D1, f"vtx 5473 {kind} 5")
            t0 = now()
            rx.until(lambda r: r.status.get("hdz", {}).get("mode") == "HDZero " + mode, 4, f"gambar {mode}")
            took.append(now() - t0)
            time.sleep(1.5)
            quality(rx.pics()[-60:], 5, 1, 60)
    return "berganti dalam " + ", ".join(f"{t:.1f} s" for t in took)


def test_hdz1080():
    return hdz("HDZ1080", 2, (1440, 1080), 30, 169, "1080p30")


def test_pindah_kanal():
    """Gambar bertanda perintah baru tidak pernah berasal dari kanal lama."""
    scene = Scene(D1, "vtx 5658 NTSC 1", "vtx 5732 PAL 2", "vtx 5806 HDZ720 3")
    jobs = [("analog 5658", 1), ("analog 5732", 2), ("hdzero 5806", 3)]
    took = []
    with Rx(scene, 1, "2.2") as rx:
        tag = 0
        for round_ in range(2):
            for job, who in jobs:
                tag += 1
                rx.send(f"{job} {tag}")
                want = tag
                took.append(rx.until(lambda r: len([p for p in r.pics() if p.tag == want and p.id]) > 10, 12, f"{job} {tag}"))
                mixed = {p.id[0] for p in rx.pics() if p.tag == tag and p.id} - {who}
                assert not mixed, f"gambar sumber {mixed} muncul di perintah {tag}"
        return "gambar baru setelah " + ", ".join(f"{t:.2f}" for t in took) + " s"


def test_pindai_analog():
    scene = Scene(D1, "vtx 5658 NTSC 1", "vtx 5740 PAL 2 6", "vtx 5880 NTSC 3 12", "vtx 5806 HDZ720 4")
    with Rx(scene, 1, "2.2") as rx:
        rx.send("pindai analog 1")
        took = rx.until(lambda r: r.status.get("radio", {}).get("passes", 0) >= 3, 15, "tiga putaran")
        found = {p["mhz"]: p for p in rx.status["radio"]["pilots"] if p["std"]}
        near = {want: [m for m in found if abs(m - want) <= 4] for want in (5658, 5740, 5880)}
        assert all(near.values()), f"ketemu {rx.status['radio']['pilots']}"
        assert found[near[5740][0]]["std"].startswith("PAL"), found
        assert found[near[5658][0]]["std"].startswith("NTSC"), found
        assert len(found) == 3, f"hasil palsu: {found}"
        assert not rx.pics(), "pemindaian tidak boleh mengirim gambar"
        rx.send("analog 5740 2")
        back = rx.until(lambda r: len([p for p in r.pics() if p.id]) > 3, 6, "kembali menonton")
        return f"3 putaran {took:.1f} s, kembali menonton {back:.2f} s, kunci {[round(p['lock'], 2) for p in found.values()]}"


def test_pindai_dekat():
    """Pemancar di dekat dongle ditemukan di setiap kanal, juga yang jatuh di antara dua langkah pindai."""
    want = (5658, 5800, 5880, 5945)
    with Rx(Scene(D1, *(f"vtx {mhz} NTSC {i} -16" for i, mhz in enumerate(want, 1))), 1, "2.2") as rx:
        rx.send("pindai analog 1")
        rx.until(lambda r: r.status.get("radio", {}).get("passes", 0) >= 2, 15, "dua putaran")
        found = sorted(p["mhz"] for p in rx.status["radio"]["pilots"] if p["std"])
        assert len(found) == len(want) and all(abs(f - w) <= 4 for f, w in zip(found, want)), f"ketemu {found}, seharusnya {want}"
        return f"{found}"


def test_pindai_rendah():
    with Rx(Scene(D1, "vtx 5362 NTSC 1", "vtx 5621 PAL 2"), 1, "2.2") as rx:
        rx.send("pindai rendah 1")
        took = rx.until(lambda r: r.status.get("radio", {}).get("passes", 0) >= 2, 25, "dua putaran")
        found = [p["mhz"] for p in rx.status["radio"]["pilots"] if p["std"]]
        assert any(abs(m - 5362) <= 4 for m in found) and any(abs(m - 5621) <= 4 for m in found), found
        return f"2 putaran {took:.1f} s, {found}"


def test_pindai_hdzero():
    """Semua kanal pemancar HDZero: Raceband, Low Band, E1, F1, F2 dan F4. Kanal kosong dilewati dengan cepat, yang jauh
    tetap ditemukan, dan SNR-nya dicatat setelah penguatannya pas."""
    scene = Scene(D1, "vtx 5695 HDZ720 1", "vtx 5880 HDZ1080 2", "vtx 5769 NTSC 3", "vtx 5473 HDZ540S 4 -38", "vtx 5399 HDZ720 5 30", "vtx 5800 HDZ720 6")
    with Rx(scene, 1, "2.2") as rx:
        rx.send("pindai hdzero 1")
        took = rx.until(lambda r: r.status.get("hdz_scan", {}).get("done"), 30, "semua kanal")
        scan = rx.status["hdz_scan"]
        found = [(f["mhz"], f["mode"]) for f in scan["found"]]
        want = [(5695, "HDZero 720p60"), (5880, "HDZero 1080p30"), (5399, "HDZero 720p60"), (5473, "HDZero 540p60"), (5800, "HDZero 720p60")]
        assert found == want and scan["steps"] == 20, scan
        assert took < 6, f"{took:.1f} s"
        snr = {f["mhz"]: round(f["snr"]) for f in scan["found"]}
        assert snr[5473] > 35 and 12 < snr[5399] < 22 and min(snr[m] for m in (5695, 5880, 5800)) > 30, snr
        return f"20 kanal {took:.1f} s, SNR {snr}"


def test_pindai_salinan():
    """Pemancar yang sangat dekat terdengar samar di kanal lain, bergeser beberapa MHz. Salinan itu punya simbol HDZero tetapi
    tidak pernah menjadi gambar, jadi tidak boleh ditemukan dan tidak boleh ditunggu lama."""
    ghosts = 5402, 5439, 5507, 5541, 5587, 5626, 5661, 5692, 5735, 5766, 5809
    with Rx(Scene(D1, "vtx 5473 HDZ540S 4 -40", *(f"vtx {mhz} HDZ540S 9 10" for mhz in ghosts)), 1, "2.2") as rx:
        rx.send("pindai hdzero 1")
        took = rx.until(lambda r: r.status.get("hdz_scan", {}).get("done"), 30, "semua kanal")
        found = [f["mhz"] for f in rx.status["hdz_scan"]["found"]]
        assert found == [5473] and took < 11, f"{took:.1f} s, ketemu {found}"
        return f"20 kanal {took:.1f} s"


def test_sinyal_hilang():
    scene = Scene(D1, "vtx 5658 NTSC 5")
    with Rx(scene, 1, "2.2", "--laju", "40") as rx:  # sinyal digital hanya disimulasikan pada 40 MS/s
        rx.send("analog 5658 1")
        rx.until(lambda r: len([p for p in r.pics() if p.id]) > 10, 10, "kunci")
        scene.write(D1)
        gone = now()
        time.sleep(2.5)
        after = len(rx.pics())
        late = rx.pics()[-1].seen - gone
        assert late < 0.5, f"semut masih dikirim sebagai gambar {late:.2f} s setelah pemancar mati"
        scene.write(D1, "vtx 5658 NTSC 5")
        back = rx.until(lambda r: len([p for p in r.pics()[after:] if p.id]) > 5, 8, "kembali")
        time.sleep(1.5)
        scene.write(D1, "vtx 5658 HDZ720 6")  # pemancar lain di kanal yang sama: SNR tinggi, tetapi bukan gambar analog
        gone = now()
        time.sleep(2)
        other, snr = rx.pics()[-1].seen - gone, rx.status["radio"]["snr_db"]
        assert snr > 10 and other < 0.5, f"sinyal digital {snr} dB dikirim sebagai gambar analog {other:.2f} s"
        return f"gambar berhenti {late:.2f} s setelah pemancar mati, {other:.2f} s bila diganti sinyal digital, kembali {back:.2f} s"


def test_sinyal_lemah():
    """Gambar yang lemah tetapi masih terbaca tidak dianggap hilang, juga saat hampir separuh barisnya tanpa sinkron."""
    said = []
    for kind, rate in (("NTSC", 59.94), ("PAL", 50)):
        scene = Scene(D1, f"vtx 5658 {kind} 5")
        with Rx(scene, 1, "2.2") as rx:
            rx.send("analog 5658 1")
            rx.until(lambda r: len([p for p in r.pics() if p.id]) > 10, 10, "kunci")
            scene.write(D1, f"vtx 5658 {kind} 5 38")  # di 42 dB hasilnya bergantung pada kesibukan komputer penguji
            time.sleep(1.5)
            n = len(rx.pics())
            time.sleep(3)
            got = rx.pics()[n:]
            read = sum(1 for p in got if p.id and p.id[0] == 5) / len(got)
            assert len(got) > 0.9 * 3 * rate and read > 0.7, (kind, len(got), read, rx.status["radio"])
            assert rx.status["radio"]["video"]["holding"], "sinyalnya belum cukup lemah untuk menguji penahan baris"
            said.append(f"{kind} SNR {rx.status['radio']['snr_db']:.0f} dB, {read:.0%} terbaca")
    return ", ".join(said)


def test_pindai_ulang():
    """Pindai kedua yang diminta saat yang pertama berjalan mulai dari awal lagi."""
    with Rx(Scene(D1, "vtx 5658 NTSC 1"), 1, "2.2") as rx:
        rx.send("pindai analog 1")
        rx.until(lambda r: r.status.get("radio", {}).get("passes", 0) >= 3, 15, "tiga putaran")
        rx.send("pindai analog 2")
        rx.until(lambda r: r.status.get("tag") == 2, 2, "perintah kedua")
        passes = rx.status["radio"]["passes"]
        assert passes == 0, f"mulai dari putaran {passes}"
        rx.until(lambda r: r.status["radio"]["passes"] >= 1, 8, "putaran pertama")
        return "putaran dihitung dari nol"


def test_pindai_terlewat():
    """Yang sudah ditemukan tetap terdaftar walau putaran berikutnya melewatkannya. Pindai baru mulai dari daftar kosong."""
    scene = Scene(D1, "vtx 5658 NTSC 1")
    with Rx(scene, 1, "2.2") as rx:
        listed = lambda r, tag: r.status.get("tag") == tag and [p["mhz"] for p in r.status["radio"]["pilots"]]
        rx.send("pindai analog 1")
        rx.until(lambda r: listed(r, 1), 8, "ketemu")
        scene.write(D1)
        rx.until(lambda r: r.status["radio"]["passes"] >= 3, 15, "tiga putaran")
        assert listed(rx, 1), "temuan putaran pertama hilang karena putaran berikutnya melewatkannya"
        rx.send("pindai analog 2")
        rx.until(lambda r: r.status.get("tag") == 2, 2, "pindai kedua")
        assert not listed(rx, 2), "temuan pindai sebelumnya terbawa"
        return "temuan bertahan sampai pindainya selesai, lalu dilupakan"


def test_usb3():
    """Dongle di USB 2 pindah ke USB 3 di jalur lain. Yang tidak bisa pindah ditolak dengan alasannya."""
    scene = Scene("dongle 1 3 480 02:00:00:00:00:07 pindah:2:1", "vtx 5658 NTSC 5")
    with Rx(scene, 1, "3", "--usb3", "paksa") as rx:
        rx.send("analog 5658 1")
        took = rx.until(lambda r: len([p for p in r.pics() if p.id]) > 5, 12, "gambar setelah pindah")
        assert [s["stage"] for s in rx.stages] == ["usb3", "buka"], rx.stages
        assert (rx.stages[-1]["bus"], rx.stages[-1]["port"]) == (2, "1"), rx.stages
        assert (rx.status["bus"], rx.status["port"], rx.status["mbps"]) == (2, "1", 5000), rx.status
    with Rx(Scene("dongle 1 3 480 02:00:00:00:00:07"), 1, "3", "--usb3", "paksa") as rx:
        assert rx.wait(6) == 8 and rx.fatal["fatal"] == "usb2", (rx.p.returncode, rx.fatal)
    return f"gambar {took:.1f} s setelah dicolok di USB 2"


def test_macet():
    scene = Scene(D1, "vtx 5658 NTSC 5")
    with Rx(scene, 1, "2.2") as rx:
        rx.send("analog 5658 1")
        rx.until(lambda r: len([p for p in r.pics() if p.id]) > 10, 10, "kunci")
        scene.write(D1 + " macet", "vtx 5658 NTSC 5")
        time.sleep(0.5)
        a, banks = len(rx.pics()), rx.status["radio"]["banks"]
        time.sleep(1)
        assert len(rx.pics()) - a <= 1 and rx.status["radio"]["banks"] == banks, "seharusnya berhenti"
        scene.write(D1, "vtx 5658 NTSC 5")
        back = rx.until(lambda r: len([p for p in r.pics()[a + 5:] if p.id]) > 5, 8, "kembali")
        return f"kembali {back:.2f} s setelah USB jalan lagi"


def test_tersendat():
    with Rx(Scene(D1, "vtx 5658 NTSC 5"), 1, "2.2") as rx:
        rx.send("analog 5658 1")
        rx.until(lambda r: len([p for p in r.pics() if p.id]) > 10, 10, "kunci")
        lost = lambda: sum(rx.status["radio"][k] for k in ("usb_dropped", "dropped", "decode_dropped"))
        before = lost()
        rx.p.send_signal(signal.SIGSTOP)  # seluruh prosesnya berhenti setengah detik, sekitar 1200 bank
        time.sleep(0.5)
        rx.p.send_signal(signal.SIGCONT)
        rx.until(lambda r: lost() - before > 1000, 3, "yang terlewat terhitung")
        a = len(rx.pics())
        back = rx.until(lambda r: len([p for p in r.pics()[a:] if p.id and p.id[0] == 5]) > 5, 5, "gambar kembali")
        return f"{lost() - before} bank terlewat terhitung, gambar kembali {back:.2f} s kemudian"


def test_cabut():
    scene = Scene(D1, D2, "vtx 5658 NTSC 5")
    with Rx(scene, 1, "2.2") as rx, Rx(scene, 2, "1") as other:
        rx.send("analog 5658 1"), other.send("analog 5658 1")
        for r in (rx, other):
            r.until(lambda r: len([p for p in r.pics() if p.id]) > 10, 10, "kunci")
        assert rx.status["mac"] == "02:00:00:00:00:01" and other.status["mac"] == "02:00:00:00:00:02"
        scene.write(D2, "vtx 5658 NTSC 5")
        t0 = time.time()
        code = rx.wait(5)
        assert code == 6 and rx.fatal["fatal"] == "lepas", (code, rx.fatal)
        took = time.time() - t0
        n = len(other.pics())
        time.sleep(1)
        assert len(other.pics()) - n > 50, "dongle lain ikut berhenti"
        assert other.close() == 0
        return f"keluar {took:.2f} s setelah dicabut, dongle lain tetap jalan"


def test_salah_pakai():
    scene = Scene(D1)
    with Rx(scene, 9, "9") as rx:
        assert rx.wait(6) == 3 and rx.fatal["fatal"] == "hilang", rx.fatal
    with Rx(scene, 1, "2.2") as rx:
        rx.until(lambda r: r.status, 5, "siap")
        rx.send("analog 99 1\nmeledak\nhdzero\nanalog 5658 satu")
        time.sleep(0.5)
        assert rx.status["job"] == "diam" and len([l for l in rx.log if "tidak dikenal" in l]) == 4, (rx.status, rx.log)
        code = rx.close()
        assert code == 0, f"kode keluar {code}"
    return "ditolak dengan rapi"


def main():
    global BIN
    BIN = os.path.abspath(sys.argv[1])
    tests = {k[5:]: v for k, v in globals().items() if k.startswith("test_")}
    names = sys.argv[2:] or list(tests)
    bad = 0
    with concurrent.futures.ThreadPoolExecutor(int(os.environ.get("ARK_SEJAJAR", "4"))) as pool:
        jobs = {pool.submit(tests[n]): n for n in names}
        for f in concurrent.futures.as_completed(jobs):
            try:
                print(f"lolos  {jobs[f]:<14} {f.result()}", flush=True)
            except Exception as e:  # noqa: BLE001
                bad += 1
                print(f"GAGAL  {jobs[f]:<14} {type(e).__name__}: {e}", flush=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
