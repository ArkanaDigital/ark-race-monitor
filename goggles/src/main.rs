//! ark-goggles: penerima gambar satu goggles DJI untuk Ark Race Monitor. Bahasanya sama dengan ark-rx.
mod rndis;
mod twglass;
mod usb;
mod video;

use serde_json::json;
use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    hash::{BuildHasher, Hasher, RandomState},
    io::{self, BufRead, Write},
    net::{SocketAddr, SocketAddrV4},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};
use video::{Decoder, Ring, now};

/// `why`: "putus" dicoba lagi di sini, "selesai" berarti aplikasi menutup, selain itu programnya berhenti.
pub struct Fail {
    why: &'static str,
    detail: String,
}
impl Fail {
    pub fn new(why: &'static str, detail: String) -> Self {
        Self { why, detail }
    }
}
impl From<String> for Fail {
    fn from(detail: String) -> Self {
        Self::new("gagal", detail)
    }
}

pub fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Utas gambar didahulukan sistem.
pub fn urgent() {
    #[cfg(target_os = "macos")]
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    /// Yang dilihat pilot, dengan OSD.
    Screen,
    /// Gambar kamera saja. Hanya lewat TWGlass.
    Camera,
}

fn say(line: &str) {
    // Aplikasi yang sudah ditutup terlihat dari stdin, jadi kegagalan di sini diabaikan.
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

fn commands() -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

pub struct Station {
    pub decoder: Decoder,
    pub bytes: u64,
    pub lost: u64,
    ring: Ring,
    commands: Receiver<String>,
    view: Option<View>,
    tag: u32,
    state: &'static str,
    why: String,
    pictures: u64,
    size: (u32, u32),
    decode_ms: f64,
    next: Instant,
    /// Nama, identitas, jalur, bus dan port.
    about: (String, String, &'static str, i32, String),
}

impl Station {
    /// Layani perintah dan status. true: pekerjaannya berganti.
    pub fn tend(&mut self) -> Result<bool, Fail> {
        let mut changed = false;
        loop {
            match self.commands.try_recv() {
                Ok(line) => changed |= self.command(&line),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err(Fail::new("selesai", String::new())),
            }
        }
        if changed || Instant::now() >= self.next {
            self.next = Instant::now() + Duration::from_millis(200);
            say(&self.status());
        }
        Ok(changed)
    }

    fn command(&mut self, line: &str) -> bool {
        let mut words = line.split(' ');
        let view = match words.next() {
            Some("layar") => Some(View::Screen),
            Some("kamera") => Some(View::Camera),
            Some("diam") => None,
            _ => return false,
        };
        let Some(tag) = words.next().and_then(|t| t.parse().ok()) else {
            return false;
        };
        (self.view, self.tag) = (view, tag);
        self.note(if view.is_some() { "buka" } else { "diam" }, "");
        true
    }

    pub fn note(&mut self, state: &'static str, why: &str) {
        self.state = state;
        self.why = why.into();
    }

    fn status(&self) -> String {
        let (name, id, path, bus, port) = &self.about;
        let job = match self.view {
            None => "diam",
            Some(View::Screen) => "layar",
            Some(View::Camera) => "kamera",
        };
        json!({
            "job": job, "tag": self.tag, "t": now(), "bus": bus, "port": port, "mac": id,
            "goggles": {
                "name": name, "path": path, "state": self.state, "why": self.why,
                "width": self.size.0, "height": self.size.1, "pictures": self.pictures,
                "bytes": self.bytes, "lost": self.lost, "decode_ms": (self.decode_ms * 100.).round() / 100.,
            },
        })
        .to_string()
    }

    /// `late`: antreannya panjang, jadi gambar ini hanya menjadi acuan berikutnya dan tidak ditampilkan.
    pub fn h264(&mut self, picture: &[u8], at: f64, late: bool) {
        let t = now();
        if self.decoder.decode(picture) && !late {
            let n = self.ring.h264(&self.decoder, self.tag, (at, at));
            self.shown(n, self.decoder.size, t);
        }
    }

    pub fn nv12(&mut self, size: (u32, u32), px: &[u8], at: f64, late: bool) {
        let t = now();
        if !late {
            let n = self.ring.nv12(size, px, self.tag, (at, at));
            self.shown(n, size, t);
        }
    }

    fn shown(&mut self, n: Option<u64>, size: (u32, u32), t: f64) {
        let Some(n) = n else {
            self.note(
                "ukuran",
                &format!("unsupported picture size {}x{}", size.0, size.1),
            );
            return;
        };
        say(&format!("f {n}"));
        self.note("gambar", "");
        self.pictures += 1;
        self.size = size;
        self.decode_ms += ((now() - t) * 1000. - self.decode_ms) / 30.;
    }
}

/// Dari mana gambarnya diambil.
enum Place {
    Usb(i32, String),
    Network(SocketAddr),
}

fn watch(place: &Place, station: &mut Station) -> Result<(), Fail> {
    let Some(view) = station.view else {
        while !station.tend()? {
            thread::sleep(Duration::from_millis(20));
        }
        return Ok(());
    };
    let (bus, port) = match place {
        Place::Network(at) => return twglass::over_network(*at, view, station),
        Place::Usb(bus, port) => (bus, port),
    };
    let found = usb::list()
        .into_iter()
        .find(|f| f.bus == *bus && f.port == *port);
    let found = found.ok_or_else(|| Fail::new("lepas", "the goggles were unplugged".into()))?;
    let h = Arc::new(
        found
            .device
            .open()
            .map_err(|e| usb::says("open the goggles", e))?,
    );
    (station.about.0, station.about.1) = usb::identity(&h);
    station.about.2 = if found.twglass { "twglass" } else { "usb" };
    if found.twglass {
        twglass::over_usb(&h, view, station)
    } else if view == View::Camera {
        station.note("tanpa_kamera", "camera only needs TWGlass on the goggles");
        while !station.tend()? {
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    } else {
        rndis::run(&h, station)
    }
}

fn run(place: Place, fd: i32) -> Result<(), Fail> {
    let (bus, port, path) = match &place {
        Place::Usb(bus, port) => (*bus, port.clone(), "usb"),
        Place::Network(at) => (NETWORK, at.to_string(), "jaringan"),
    };
    let id = if bus == NETWORK {
        port.clone()
    } else {
        String::new()
    };
    let mut station = Station {
        decoder: Decoder::new()?,
        ring: Ring::open(fd).map_err(|e| e.to_string())?,
        commands: commands(),
        view: None,
        tag: 0,
        state: "diam",
        why: String::new(),
        bytes: 0,
        lost: 0,
        pictures: 0,
        size: (0, 0),
        decode_ms: 0.,
        next: Instant::now(),
        about: ("DJI Goggles".into(), id, path, bus, port),
    };
    urgent();
    loop {
        match watch(&place, &mut station) {
            Ok(()) => {}
            Err(f) if f.why == "selesai" => return Ok(()),
            Err(f) if f.why == "putus" => {
                eprintln!("ark-goggles: {}", f.detail);
                station.note("ulang", &f.detail);
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(1) {
                    match station.tend() {
                        Ok(true) => break,
                        Ok(false) => thread::sleep(Duration::from_millis(20)),
                        Err(_) => return Ok(()),
                    }
                }
            }
            Err(f) => return Err(f),
        }
    }
}

/// Nomor bus untuk goggles di jaringan. Portnya berisi alamatnya.
const NETWORK: i32 = -1;

/// Goggles N3 in ADB/RNDIS mode also enumerates a standard USB interface, but N3 has no Share
/// Liveview mode: its only source is the Screen Cast loopback adapter. Hide that decoy so Sync
/// goggles cannot pick it.
fn show_usb_goggles(name: &str, twglass: bool) -> bool {
    twglass || name != "Goggles N3"
}

fn list(network: &BTreeSet<SocketAddrV4>) -> String {
    let usb = usb::list().into_iter().filter_map(|f| {
        let name = f
            .device
            .open()
            .map(|h| usb::identity(&h).0)
            .unwrap_or_default();
        let name = if name.is_empty() {
            "DJI Goggles".into()
        } else {
            name
        };
        show_usb_goggles(&name, f.twglass).then(|| {
            json!({"bus": f.bus, "port": f.port, "name": name, "mbps": f.mbps, "twglass": f.twglass})
        })
    });
    let network = network.iter().map(|at| {
        // N3 lewat terusan ADB datang dari loopback; jaringan biasa tetap bernama umum.
        let name = if at.ip().is_loopback() {
            "DJI Goggles N3"
        } else {
            "DJI Goggles"
        };
        json!({"bus": NETWORK, "port": at.to_string(), "name": name, "mbps": 0, "twglass": true})
    });
    let all: Vec<_> = usb.chain(network).collect();
    json!({"adapters": all}).to_string()
}

/// Lokasi `adb`: $ADB, PATH, atau lokasi umum Android platform-tools saat aplikasi dibuka
/// dari Finder/desktop dengan PATH pendek.
fn adb_command() -> OsString {
    if let Some(explicit) = std::env::var_os("ADB") {
        return explicit;
    }
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    let mut candidates = vec![PathBuf::from(exe)];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        candidates.push(home.join("Library/Android/sdk/platform-tools").join(exe));
        candidates.push(home.join("Android/Sdk/platform-tools").join(exe));
    }
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        candidates.push(Path::new(dir).join(exe));
    }
    candidates
        .into_iter()
        .find(|p| p.components().count() == 1 || p.is_file())
        .unwrap_or_else(|| PathBuf::from(exe))
        .into_os_string()
}

/// Nomor seri ADB N3 yang terpasang, atau None bila `adb` tidak ada / N3 tidak terlihat.
fn n3_serial(adb: &OsStr) -> Option<String> {
    let out = Command::new(adb)
        .args(["devices", "-l"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| l.contains("e3t_zv300") && l.split_whitespace().nth(1) == Some("device"))
        .and_then(|l| l.split_whitespace().next())
        .map(str::to_string)
}

/// Pastikan forward port Screen Cast N3 ada. `adb forward` dijalankan ulang setelah USB dicabut
/// dan dicolok lagi bila forward-nya hilang. Diam saja bila adb atau N3 tidak ada.
fn ensure_n3_forward(adb: &OsStr) -> bool {
    let Some(serial) = n3_serial(adb) else {
        return false;
    };
    let listed = Command::new(adb)
        .args(["-s", &serial, "forward", "--list"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout).lines().any(|l| {
                    let mut w = l.split_whitespace();
                    matches!(
                        (w.next(), w.next(), w.next(), w.next()),
                        (Some(s), Some("tcp:47800"), Some("tcp:47800"), None) if s == serial
                    )
                })
        });
    if listed {
        return true;
    }
    Command::new(adb)
        .args(["-s", &serial, "forward", "tcp:47800", "tcp:47800"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Daftar goggles setiap kali berubah. Baris "cari" di stdin juga mencarinya di jaringan.
fn watch_list() {
    let commands = commands();
    let adb = adb_command();
    let (mut network, mut last) = (BTreeSet::new(), String::new());
    let mut seen = Vec::new();
    let mut next_forward = Instant::now();
    loop {
        // N3 menyalakan bridge-nya dari menu/boot goggles; forward ADB dipasang sendiri di sini
        // supaya cukup colok USB lalu aplikasi menemukannya tanpa ./tg.
        if Instant::now() >= next_forward {
            next_forward = Instant::now() + Duration::from_secs(2);
            let at =
                twglass::local().or_else(|| ensure_n3_forward(&adb).then(twglass::local).flatten());
            match (at, network.contains(&twglass::LOCAL)) {
                (Some(at), false) => {
                    network.insert(at);
                    last.clear();
                }
                (None, true) => {
                    network.remove(&twglass::LOCAL);
                    last.clear();
                }
                _ => {}
            }
        }
        // Nama hanya dibaca bila susunannya berubah, supaya goggles yang sedang dipakai tidak diganggu.
        let now: Vec<_> = usb::list()
            .into_iter()
            .map(|f| (f.bus, f.port, f.twglass))
            .collect();
        if last.is_empty() || now != seen {
            last = list(&network);
            say(&last);
            seen = now;
        }
        match commands.recv_timeout(Duration::from_millis(500)) {
            Ok(line) if line == "cari" => {
                network = twglass::discover();
                last.clear();
                say("{\"dicari\":true}");
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn arguments(all: &[String]) -> Option<(Place, i32)> {
    let (mut bus, mut port, mut fd) = (None, None, None);
    for pair in all.chunks(2) {
        let [key, value] = pair else { return None };
        match key.as_str() {
            "--bus" => bus = value.parse().ok(),
            "--port" => port = Some(value.clone()),
            "--gambar" => fd = value.parse().ok(),
            _ => return None,
        }
    }
    let (bus, port) = (bus?, port?);
    let place = match bus {
        NETWORK => Place::Network(port.parse().ok()?),
        _ => Place::Usb(bus, port),
    };
    Some((place, fd?))
}

fn main() -> ExitCode {
    let all: Vec<String> = std::env::args().skip(1).collect();
    match all.first().map(String::as_str) {
        Some("pantau") => watch_list(),
        Some("jalan") => {
            if let Some((place, fd)) = arguments(&all[1..]) {
                let Err(f) = run(place, fd) else {
                    return ExitCode::SUCCESS;
                };
                say(&json!({"fatal": f.why, "detail": f.detail}).to_string());
                return ExitCode::from(7);
            }
            return usage();
        }
        _ => return usage(),
    }
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("ark-goggles pantau\nark-goggles jalan --bus N --port 2.2 --gambar FD");
    eprintln!("ark-goggles jalan --bus -1 --port 192.168.4.1:47800 --gambar FD");
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    #[test]
    fn n3_usb_biasa_tidak_ditawarkan() {
        assert!(!super::show_usb_goggles("Goggles N3", false));
        assert!(super::show_usb_goggles("Goggles N3", true));
        assert!(super::show_usb_goggles("Goggles 3", false));
    }
}
