//! Pengelola penerima. Setiap dongle punya proses pembantu sendiri (`receiver/`), dan satu utas di sini mengawasi
//! semuanya. Tampilan hanya membaca `View` dan memori bersama, jadi layar yang sibuk tidak menahan USB atau dekode.
use crate::{
    channels,
    lang::{Lang, Text, t},
    profile::{Port, Profile, Slot, System},
    shm::{Picture, Ring},
    tr,
};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

/// Membangunkan tampilan. Dipanggil dari utas lain untuk setiap gambar baru.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

const OPEN_LIMIT: Duration = Duration::from_secs(20);
/// Dongle bebas segera dilepas. Selama terbuka ia tetap mengalir 160 MB/s di pengendali yang dipakai sumber lain.
const IDLE_LIMIT: Duration = Duration::from_secs(3);
const BANK_BYTES: u64 = 65536;

// ---------------------------------------------------------------- yang dibaca tampilan

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Origin {
    #[default]
    Live,
    /// ark-rx-sim: dongle dan pemancar maya, dekoder asli.
    Simulated,
    /// Gambar diam tanpa penerima sama sekali.
    Demo,
}

#[derive(Clone, PartialEq, Default)]
pub struct View {
    pub origin: Origin,
    pub helper_missing: bool,
    /// Penerima goggles DJI tidak ditemukan. Dongle tetap bisa dipakai.
    pub goggles_missing: bool,
    /// Sedang mencari goggles di jaringan.
    pub syncing: bool,
    pub adapters: Vec<AdapterView>,
    pub slots: Vec<SlotView>,
    pub side: u8,
    pub scan: Option<ScanView>,
    pub apply: Option<ApplyView>,
    pub note: Option<Text>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum User {
    Free,
    Slot(usize),
    Scan,
}

#[derive(Clone, PartialEq, Debug)]
pub struct AdapterView {
    pub at: Port,
    pub name: String,
    pub mbps: u32,
    pub mac: Option<String>,
    pub user: User,
    /// Laju nyata dari USB, MB/s. None selama tidak mengalir.
    pub rate: Option<f32>,
    pub trouble: Option<Text>,
    pub goggles: bool,
    pub twglass: bool,
}

#[derive(Clone, PartialEq)]
pub struct SlotView {
    pub setup: Slot,
    pub link: Link,
}

#[derive(Clone, PartialEq)]
pub enum Link {
    Empty,
    Unplugged,
    /// Dongle yang terpasang bukan milik slot ini.
    Remap,
    Opening(&'static str),
    Trouble(Text),
    /// Dongle slot ini sedang dipakai memindai.
    Borrowed,
    Live(Live),
    /// Hanya dibuat oleh mode demo. Jalur penerima tidak pernah menghasilkannya.
    Demo,
}

#[derive(Clone)]
pub struct Live {
    pub feed: Arc<Feed>,
    pub tag: u32,
    pub signal: Signal,
}
/// Angka sinyal tidak ikut dibandingkan, supaya perubahannya tidak membangunkan tampilan.
impl PartialEq for Live {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.feed, &o.feed) && self.tag == o.tag
    }
}

/// Angka terakhir dari pembantu penerima. None: belum diukur.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Signal {
    pub locked: bool,
    /// "NTSC", "PAL", "720p60". Kosong bila belum diketahui.
    pub format: String,
    pub snr_db: Option<i32>,
    pub gain_db: Option<i32>,
    pub rate: Option<f32>,
    pub stalled: bool,
    pub lost_banks: u64,
    pub restarts: u64,
    pub load: Option<i32>,
    pub unsupported: Option<String>,
    /// HDZero terlalu kuat untuk dongle walau penguatannya sudah terendah. Gambarnya rusak.
    pub strong: bool,
    /// Mengapa goggles belum mengirim gambar.
    pub why: Option<Text>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Analog,
    Low,
    Hdzero,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Phase {
    Opening,
    Running,
    Done,
    Cancelled,
    Failed(Text),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Hit {
    pub mhz: u16,
    pub measured: f32,
    pub format: String,
    /// Bagian waktu yang sinkronisasi videonya terkunci, 0 sampai 1.
    pub lock: Option<f32>,
    pub snr_db: Option<i32>,
    /// HDZero dengan format yang belum didukung dekoder.
    pub unsupported: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ScanView {
    pub kind: Kind,
    pub port: Port,
    pub borrowed: Option<usize>,
    pub phase: Phase,
    pub progress: f32,
    pub hits: Vec<Hit>,
}
impl ScanView {
    pub fn active(&self) -> bool {
        matches!(self.phase, Phase::Opening | Phase::Running)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct ApplyView {
    /// Urutan permintaan, supaya jawaban lama tidak dikira jawaban yang baru.
    pub n: u32,
    pub slot: usize,
    pub result: Option<Result<(), Text>>,
}

pub enum Msg {
    /// Ganti isi satu slot. Dongle baru dicoba dulu, dan slot lama tetap jalan sampai yang baru siap.
    Apply(usize, Slot),
    /// Pindai dengan dongle bebas, atau dengan dongle slot ini.
    Scan(Kind, Option<usize>),
    StopScan,
    ForgetScan,
    Detect,
    /// Cari goggles DJI, juga di jaringan.
    Sync,
    Side(u8),
    Language(Lang),
    /// Lepaskan semua dongle dan akhiri pengawasnya.
    Quit,
    #[doc(hidden)]
    Said(u64, Box<Said>),
    #[doc(hidden)]
    Gone(u64, Option<i32>),
    #[doc(hidden)]
    Adapters(Source, Vec<Adapter>),
    #[doc(hidden)]
    ListerGone(Source),
    #[doc(hidden)]
    Synced,
}

/// Gambar satu proses pembantu, dipakai bersama oleh utas pembaca dan tampilan.
pub struct Feed {
    pub ring: Ring,
    last: Mutex<Last>,
}
#[derive(Clone, Copy, Default)]
pub struct Last {
    pub n: u64,
    pub picture: Picture,
    pub count: u64,
}
impl Feed {
    fn new() -> io::Result<Self> {
        Ok(Self {
            ring: Ring::new()?,
            last: Mutex::default(),
        })
    }
    /// Gambar terbaru dari perintah kanal ini. Gambar kanal sebelumnya tidak pernah ikut.
    pub fn last(&self, tag: u32) -> Option<Last> {
        let l = *self.last.lock().unwrap();
        (l.n > 0 && l.picture.tag == tag).then_some(l)
    }
    fn arrived(&self, n: u64) -> bool {
        let Some(picture) = self.ring.with(n, |p, _| *p) else {
            return false;
        };
        let mut l = self.last.lock().unwrap();
        *l = Last {
            n,
            picture,
            count: l.count + 1,
        };
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Empty,
    Opening,
    Searching,
    Locked,
    Stale,
    Lost,
    Unplugged,
    Remap,
    Trouble,
    Borrowed,
}

/// Gambar yang lebih tua dari ini ditandai kedaluwarsa, lalu disingkirkan setelah sedetik.
const FRESH: f64 = 0.15;
const GONE: f64 = 1.0;

impl Link {
    pub fn state(&self, now: f64) -> State {
        match self {
            Link::Empty => State::Empty,
            Link::Unplugged => State::Unplugged,
            Link::Remap => State::Remap,
            Link::Opening(_) => State::Opening,
            Link::Trouble(_) => State::Trouble,
            Link::Borrowed => State::Borrowed,
            Link::Demo => State::Locked,
            Link::Live(l) => match l.feed.last(l.tag).map(|p| now - p.picture.t_ready) {
                None => State::Searching,
                Some(age) if age < FRESH => State::Locked,
                Some(age) if age < GONE => State::Stale,
                Some(_) => State::Lost,
            },
        }
    }
    pub fn too_strong(&self) -> bool {
        matches!(self, Link::Live(l) if l.signal.strong)
    }
}

// ---------------------------------------------------------------- yang dikirim pembantu

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Adapter {
    #[serde(flatten)]
    pub at: Port,
    pub name: String,
    pub mbps: u32,
    #[serde(skip)]
    goggles: bool,
    #[serde(default)]
    twglass: bool,
}

/// Program yang mendaftar dan membuka perangkatnya: ark-rx untuk dongle, ark-goggles untuk goggles DJI.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Dongle,
    Goggles,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Listed {
    Adapters { adapters: Vec<Adapter> },
    Synced { dicari: bool },
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Said {
    fatal: Option<String>,
    detail: String,
    stage: Option<String>,
    job: Option<String>,
    tag: u32,
    t: f64,
    bus: i32,
    port: String,
    mac: String,
    radio: Radio,
    hdz: Hdz,
    hdz_scan: Option<HdzScan>,
    goggles: Option<Goggles>,
}
impl Said {
    /// Potongan sinyal yang hilang karena komputernya terlambat, di mana pun itu terjadi.
    fn lost(&self) -> u64 {
        let r = &self.radio;
        let goggles = self.goggles.as_ref().map_or(0, |g| g.lost);
        r.usb_dropped + r.dropped + r.decode_dropped + self.hdz.lost + goggles
    }
    /// Bita yang sudah masuk dari USB atau jaringan.
    fn bytes(&self) -> u64 {
        let raw = self.radio.banks * BANK_BYTES;
        self.goggles.as_ref().map_or(raw, |g| g.bytes)
    }
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Goggles {
    state: String,
    why: String,
    height: u32,
    bytes: u64,
    lost: u64,
}
impl Goggles {
    fn why(&self) -> Option<Text> {
        let why = &self.why;
        Some(match self.state.as_str() {
            "tutup" => tr!(
                "The goggles are connected but not sharing. Turn on Share Liveview in their menu.",
                "Goggles tersambung, tetapi belum berbagi gambar. Nyalakan Share Liveview di menunya."
            ),
            "diam" => tr!(
                "The goggles are connected but send no video. Check that the drone is on.",
                "Goggles tersambung, tetapi belum mengirim video. Pastikan dronenya menyala."
            ),
            "tanpa_kamera" => tr!(
                "Camera only needs TWGlass on the goggles. Choose the view with OSD.",
                "Kamera saja memerlukan TWGlass di goggles. Pilih tampilan dengan OSD."
            ),
            "ulang" | "ukuran" => tr!("{why}", "{why}"),
            _ => return None,
        })
    }
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Radio {
    rx_state: String,
    banks: u64,
    /// Terlambat diambil dari USB, tertinggal di antrean radio, dan di antrean dekoder analog.
    usb_dropped: u64,
    dropped: u64,
    decode_dropped: u64,
    restarts: u64,
    gain_db: f64,
    snr_db: f64,
    decode_load: f64,
    passes: u32,
    scan_step: u32,
    scan_steps: u32,
    video: Video,
    pilots: Vec<Pilot>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Video {
    locked: bool,
    std: String,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Pilot {
    mhz: f64,
    std: String,
    snr: f64,
    lock: f64,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Hdz {
    locked: bool,
    mode: String,
    unsupported: String,
    snr: f64,
    load: f64,
    gain: f64,
    strong: bool,
    /// Yang tertinggal di antrean dekoder HDZero.
    lost: u64,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct HdzScan {
    step: u32,
    steps: u32,
    done: bool,
    found: Vec<HdzFound>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct HdzFound {
    mhz: f64,
    mode: String,
    unsupported: String,
    snr: f64,
}

// ---------------------------------------------------------------- pemetaan dongle ke slot

#[derive(Clone, PartialEq, Debug)]
enum Place {
    Empty,
    At(Port),
    Unplugged,
    Remap,
}

/// Dongle mana untuk slot mana. MAC yang sudah terbaca menang atas jalur port. Dongle yang belum pernah dibuka
/// dianggap benar bila jalurnya cocok, lalu diperiksa setelah terbuka. `pinned`: slot yang dongle-nya sedang
/// berpindah dari USB 2 ke USB 3.
fn resolve(
    slots: &[Slot],
    attached: &[Adapter],
    known: &HashMap<Port, String>,
    pinned: &HashMap<usize, Port>,
) -> Vec<Place> {
    let mut out = vec![Place::Empty; slots.len()];
    let mut taken: HashSet<&Port> = pinned.values().collect();
    // Dongle kembar, yang MAC-nya sama, hanya bisa dibedakan dari jalurnya. Kembarannya bisa saja sedang dicabut.
    let mac_at = |p: &Port| {
        let mac = known.get(p);
        let plugged = attached.iter().filter(|a| known.get(&a.at) == mac);
        let owners = slots.iter().flat_map(|s| &s.receiver);
        let owned = owners.filter(|r| r.mac.as_ref() == mac).count();
        mac.filter(|_| plugged.count() == 1 && owned == 1)
    };
    let mut open: Vec<usize> = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        match (pinned.get(&i), &slot.receiver) {
            (_, None) => {}
            (Some(p), _) => out[i] = Place::At(p.clone()),
            _ => open.push(i),
        }
    }
    for step in 0..3 {
        if step == 2 && !pinned.is_empty() {
            break; // dongle yang baru muncul bisa jadi yang sedang pindah ke USB 3
        }
        open.retain(|&i| {
            let r = slots[i].receiver.as_ref().unwrap();
            let fits = |a: &&Adapter| match step {
                _ if a.goggles != slots[i].system.goggles() => false,
                0 => r.mac.is_some() && mac_at(&a.at) == r.mac.as_ref(),
                1 => r.ports().any(|p| *p == a.at) && r.same(known.get(&a.at), [&a.at]),
                _ => r.mac.is_some() && !known.contains_key(&a.at),
            };
            let Some(a) = attached
                .iter()
                .filter(|a| !taken.contains(&a.at))
                .find(fits)
            else {
                return true;
            };
            taken.insert(&a.at);
            out[i] = Place::At(a.at.clone());
            false
        });
    }
    // Perlu dipilih ulang bila jalurnya kini diisi dongle lain, atau bila MAC-nya tidak ada atau tidak memastikan.
    for i in open {
        let r = slots[i].receiver.as_ref().unwrap();
        let doubt = |a: &Adapter| {
            let (here, twin) = (
                r.ports().any(|p| *p == a.at),
                known.get(&a.at) == r.mac.as_ref(),
            );
            r.mac.is_none() || here || twin
        };
        let kind = slots[i].system.goggles();
        let spare = attached
            .iter()
            .filter(|a| a.goggles == kind && !taken.contains(&a.at));
        out[i] = match spare.into_iter().any(doubt) {
            true => Place::Remap,
            false => Place::Unplugged,
        };
    }
    out
}

// ---------------------------------------------------------------- satu proses pembantu

#[derive(Clone, PartialEq, Debug)]
enum Job {
    Idle,
    Watch(System, u16),
    Scan(Kind, u32),
}

#[derive(PartialEq, Clone, Copy)]
enum Stage {
    Starting,
    Usb3,
    Opening,
    Ready,
}

struct Station {
    port: Port,
    feed: Arc<Feed>,
    stdin: Option<ChildStdin>,
    child: Arc<Mutex<Child>>,
    stage: Stage,
    said: Said,
    job: Job,
    tag: u32,
    slot: Option<usize>,
    /// Sejak kapan di port ini. Daftar USB bisa tertinggal sesaat.
    placed: Instant,
    last_line: Instant,
    idle_since: Instant,
    closing: Option<Instant>,
    rate_from: (f64, u64),
    rate: Option<f32>,
    fatal: Option<(String, String)>,
}

impl Station {
    fn start(boss: &Boss, id: u64, helper: &Path, port: &Port) -> io::Result<Self> {
        let feed = Arc::new(Feed::new()?);
        let fd = feed.ring.fd();
        let switch = boss.adapters.iter().any(|a| a.at == *port && a.mbps < 5000)
            && !boss.tried.contains(port);
        let goggles = boss.goggles_at(port);
        let mut c = Command::new(helper);
        c.args([
            "jalan",
            "--bus",
            &port.bus.to_string(),
            "--port",
            &port.path,
            "--gambar",
            &fd.to_string(),
        ]);
        if !goggles {
            c.args(["--usb3", if switch { "paksa" } else { "jangan" }]);
        }
        if let Some(font) = boss.font.as_ref().filter(|_| !goggles) {
            c.arg("--font").arg(font);
        }
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log_file(port).map_or_else(|_| Stdio::null(), Stdio::from));
        // Hanya anak ini yang mewarisi memori gambarnya.
        unsafe {
            c.pre_exec(move || match libc::fcntl(fd, libc::F_SETFD, 0) {
                -1 => Err(io::Error::last_os_error()),
                _ => Ok(()),
            });
        }
        let mut child = c.spawn()?;
        let (stdin, stdout) = (
            child.stdin.take(),
            child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?,
        );
        let child = Arc::new(Mutex::new(child));
        let (wake, tx, pictures, reaped) = (
            boss.wake.clone(),
            boss.tx.clone(),
            feed.clone(),
            child.clone(),
        );
        thread::Builder::new()
            .name(format!("rx {}-{}", port.bus, port.path))
            .spawn(move || {
                urgent();
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if let Some(n) = line.strip_prefix("f ").and_then(|n| n.parse().ok()) {
                        if pictures.arrived(n) {
                            wake();
                        }
                    } else if let Ok(said) = serde_json::from_str(&line) {
                        let _ = tx.send(Msg::Said(id, said));
                    } else {
                        eprintln!("ark-rx: baris tidak dikenal: {line:.200}");
                    }
                }
                let code = reaped.lock().unwrap().wait().ok().and_then(|s| s.code());
                let _ = tx.send(Msg::Gone(id, code));
            })?;
        let now = Instant::now();
        Ok(Self {
            port: port.clone(),
            feed,
            stdin,
            child,
            stage: Stage::Starting,
            said: Said::default(),
            job: Job::Idle,
            tag: 0,
            slot: None,
            placed: now,
            last_line: now,
            idle_since: now,
            closing: None,
            rate_from: (0., 0),
            rate: None,
            fatal: None,
        })
    }

    fn assign(&mut self, job: Job, tag: u32) {
        let line = match &job {
            Job::Idle => format!("diam {tag}\n"),
            Job::Watch(System::Analog, mhz) => format!("analog {mhz} {tag}\n"),
            Job::Watch(System::Hdzero, mhz) => format!("hdzero {mhz} {tag}\n"),
            Job::Watch(System::Goggles, _) => format!("layar {tag}\n"),
            Job::Watch(System::GogglesCamera, _) => format!("kamera {tag}\n"),
            Job::Scan(Kind::Analog, _) => format!("pindai analog {tag}\n"),
            Job::Scan(Kind::Low, _) => format!("pindai rendah {tag}\n"),
            Job::Scan(Kind::Hdzero, _) => format!("pindai hdzero {tag}\n"),
        };
        if job == Job::Idle {
            self.idle_since = Instant::now();
        }
        (self.job, self.tag) = (job, tag);
        if self
            .stdin
            .as_mut()
            .is_none_or(|s| s.write_all(line.as_bytes()).is_err())
        {
            self.close();
        }
    }

    /// Menutup stdin meminta pembantunya melepas USB dengan rapi. Yang tidak keluar juga dihentikan.
    fn close(&mut self) {
        self.stdin = None;
        let since = *self.closing.get_or_insert_with(Instant::now);
        if since.elapsed() > Duration::from_secs(3) {
            let _ = self.child.lock().map(|mut c| c.kill());
        }
    }

    /// Sudah bekerja pada perintah terakhirnya.
    fn current(&self) -> bool {
        self.stage == Stage::Ready && self.said.tag == self.tag
    }

    fn signal(&self) -> Signal {
        let (r, h) = (&self.said.radio, &self.said.hdz);
        let number = |on: bool, v: f64| (on && v.is_finite()).then_some(v.round() as i32);
        let now = self.current();
        let flowing = Signal {
            rate: self.rate.filter(|_| now),
            stalled: now && self.rate == Some(0.) && r.rx_state == "streaming",
            lost_banks: self.said.lost(),
            restarts: r.restarts,
            ..Signal::default()
        };
        if let Some(g) = &self.said.goggles {
            let locked = now && g.state == "gambar";
            return Signal {
                locked,
                format: match g.height {
                    n if locked => format!("{n}p"),
                    _ => String::new(),
                },
                why: g.why().filter(|_| now),
                ..flowing
            };
        }
        match self.job {
            Job::Watch(System::Hdzero, _) => Signal {
                locked: now && h.locked,
                format: h.mode.trim_start_matches("HDZero ").to_owned(),
                snr_db: number(now && h.locked, h.snr),
                gain_db: number(now, h.gain),
                load: number(now, h.load * 100.),
                unsupported: Some(h.unsupported.clone()).filter(|u| now && !u.is_empty()),
                strong: now && h.strong,
                ..flowing
            },
            _ => Signal {
                locked: now && r.video.locked,
                format: if now && r.video.locked {
                    r.video.std.clone()
                } else {
                    String::new()
                },
                snr_db: number(now && r.video.locked, r.snr_db),
                gain_db: number(now && r.gain_db >= 0., r.gain_db),
                load: number(now, r.decode_load * 100.),
                ..flowing
            },
        }
    }
}

fn urgent() {
    #[cfg(target_os = "macos")]
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

fn log_file(port: &Port) -> io::Result<fs::File> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dir = if cfg!(target_os = "macos") {
        "Library/Logs/Ark Race Monitor"
    } else {
        ".cache/ark-race-monitor"
    };
    let dir = home.join(dir);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("penerima-{}-{}.log", port.bus, port.path));
    let _ = fs::rename(&path, path.with_extension("log.lama"));
    fs::File::create(path)
}

/// Pembantu penerima: dari variabelnya, lalu di samping aplikasi, lalu hasil bangun.sh-nya saat pengembangan.
fn find_helper(variable: &str, built: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(variable) {
        return Some(PathBuf::from(p)).filter(|p| p.is_file());
    }
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join(built);
    let beside = std::env::current_exe().ok()?;
    let beside = beside.with_file_name(built.file_name()?);
    [beside, built].into_iter().find(|p| p.is_file())
}
pub fn helper() -> Option<PathBuf> {
    find_helper("ARK_RX", "receiver/keluaran/ark-rx")
}
pub fn goggles_helper() -> Option<PathBuf> {
    find_helper("ARK_GOGGLES", "goggles/keluaran/ark-goggles")
}

/// Huruf OSD HDZero, di samping pembantunya atau di Resources aplikasi.
fn font(helper: &Path) -> Option<PathBuf> {
    let dir = helper.parent()?;
    [dir.to_path_buf(), dir.join("../Resources")]
        .iter()
        .map(|d| d.join("BTFL_000.bmp"))
        .find(|p| p.is_file())
}

// ---------------------------------------------------------------- pengawas

struct Failure {
    why: Text,
    tries: u32,
    until: Instant,
}

struct Scan {
    view: ScanView,
    serial: u32,
    since: Instant,
}

/// Menutup stdin-nya mengakhiri proses itu.
struct Lister {
    running: Option<(Arc<Mutex<Child>>, Option<ChildStdin>)>,
    again: Instant,
    last: Vec<Adapter>,
}

struct Trial {
    slot: usize,
    to: Slot,
    port: Port,
    since: Instant,
}

struct Boss {
    helper: Option<PathBuf>,
    goggles: Option<PathBuf>,
    font: Option<PathBuf>,
    path: PathBuf,
    wake: Wake,
    tx: Sender<Msg>,
    out: Arc<Mutex<Arc<View>>>,
    profile: Profile,
    note: Option<Text>,
    /// Pendaftar dongle dan pendaftar goggles, masing-masing dengan daftar terakhirnya.
    listers: [Lister; 2],
    syncing: bool,
    adapters: Vec<Adapter>,
    known: HashMap<Port, String>,
    /// Port yang dongle-nya sudah pernah diminta pindah ke USB 3 sejak dicolok.
    tried: HashSet<Port>,
    failed: HashMap<Port, Failure>,
    stations: HashMap<u64, Station>,
    scan: Option<Scan>,
    trial: Option<Trial>,
    apply: Option<ApplyView>,
    serial: u32,
}

pub struct Engine {
    view: Arc<Mutex<Arc<View>>>,
    tx: Sender<Msg>,
}

impl Engine {
    pub fn live(
        helper: Option<PathBuf>,
        goggles: Option<PathBuf>,
        path: PathBuf,
        wake: Wake,
    ) -> Self {
        let (profile, note) = Profile::load(&path);
        let (tx, rx) = mpsc::channel();
        let view = Arc::new(Mutex::new(Arc::new(View::default())));
        let mut boss = Boss {
            font: helper.as_deref().and_then(font),
            helper,
            goggles,
            path,
            wake,
            tx: tx.clone(),
            out: view.clone(),
            profile,
            note,
            listers: [(); 2].map(|()| Lister {
                running: None,
                again: Instant::now(),
                last: Vec::new(),
            }),
            syncing: false,
            adapters: Vec::new(),
            known: HashMap::new(),
            tried: HashSet::new(),
            failed: HashMap::new(),
            stations: HashMap::new(),
            scan: None,
            trial: None,
            apply: None,
            serial: 0,
        };
        boss.publish();
        thread::Builder::new()
            .name("pengawas".into())
            .spawn(move || {
                loop {
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                        Ok(m) => boss.hear(m),
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    while let Ok(m) = rx.try_recv() {
                        if matches!(m, Msg::Quit) {
                            return;
                        }
                        boss.hear(m);
                    }
                    boss.step();
                }
            })
            .expect("utas pengawas");
        Self { view, tx }
    }

    /// Dipakai mode demo, yang menulis View-nya sendiri.
    pub fn from_parts(view: Arc<Mutex<Arc<View>>>, tx: Sender<Msg>) -> Self {
        Self { view, tx }
    }

    pub fn view(&self) -> Arc<View> {
        self.view.lock().unwrap().clone()
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.send(Msg::Quit);
    }
}

impl Boss {
    fn hear(&mut self, m: Msg) {
        match m {
            Msg::Adapters(from, list) => {
                self.listers[from as usize].last = list;
                let all = self.listers.iter().flat_map(|l| &l.last);
                self.attached(all.cloned().collect());
            }
            Msg::ListerGone(from) => {
                self.listers[from as usize].running = None;
                self.syncing &= from != Source::Goggles;
            }
            Msg::Synced => self.syncing = false,
            Msg::Said(id, said) => self.said(id, *said),
            Msg::Gone(id, code) => self.gone(id, code),
            Msg::Apply(i, to) => self.apply(i, to),
            Msg::Scan(kind, borrow) => self.start_scan(kind, borrow),
            Msg::StopScan => self.end_scan(Phase::Cancelled),
            Msg::ForgetScan => {
                self.end_scan(Phase::Cancelled);
                self.scan = None;
            }
            Msg::Detect => {
                self.failed.clear();
                let l = &mut self.listers[Source::Dongle as usize];
                l.again = Instant::now();
                if let Some((l, _)) = &l.running {
                    let _ = l.lock().map(|mut c| c.kill());
                }
            }
            Msg::Sync => {
                self.failed.clear();
                let l = &mut self.listers[Source::Goggles as usize];
                let input = l.running.as_mut().and_then(|l| l.1.as_mut());
                self.syncing = input.is_some_and(|i| i.write_all(b"cari\n").is_ok());
            }
            Msg::Quit => {}
            Msg::Side(side) => {
                self.profile.side = side.clamp(2, 3);
                self.save();
            }
            Msg::Language(l) if l != self.profile.lang => {
                self.profile.lang = l;
                self.save();
            }
            Msg::Language(_) => {}
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.profile.save(&self.path) {
            self.note = Some(tr!(
                "The profile was not saved: {e}",
                "Profil belum tersimpan: {e}"
            ));
        }
    }

    fn next(&mut self) -> u32 {
        self.serial += 1;
        self.serial
    }

    fn at(&self, port: &Port) -> Option<&Station> {
        self.stations.values().find(|s| s.port == *port)
    }

    fn goggles_at(&self, port: &Port) -> bool {
        self.adapters.iter().any(|a| a.goggles && a.at == *port)
    }

    fn switching(&self) -> bool {
        self.stations.values().any(|s| s.stage == Stage::Usb3)
    }

    fn attached(&mut self, list: Vec<Adapter>) {
        self.adapters = list;
        if self.switching() {
            return; // yang hilang sebentar lagi muncul di jalur lain
        }
        let here: HashSet<_> = self.adapters.iter().map(|a| a.at.clone()).collect();
        self.known.retain(|p, _| here.contains(p));
        self.tried.retain(|p| here.contains(p));
        self.failed.retain(|p, _| here.contains(p));
        let scanned = self.scan.as_ref().filter(|s| s.view.active());
        if scanned.is_some_and(|s| !here.contains(&s.view.port)) {
            self.end_scan(Phase::Failed(left_usb(false)));
        }
        if self.trial.as_ref().is_some_and(|t| !here.contains(&t.port)) {
            let goggles = self.trial.as_ref().is_some_and(|t| t.to.system.goggles());
            self.end_trial(Err(left_usb(goggles)));
        }
    }

    fn said(&mut self, id: u64, said: Said) {
        let Some(s) = self.stations.get_mut(&id) else {
            return;
        };
        s.last_line = Instant::now();
        if let Some(why) = said.fatal {
            s.fatal = Some((why, said.detail));
            return;
        }
        let port = Port {
            bus: said.bus,
            path: said.port.clone(),
        };
        if !port.path.is_empty() && s.port != port {
            self.moved(id, port.clone());
        }
        let Some(s) = self.stations.get_mut(&id) else {
            return;
        };
        if let Some(stage) = said.stage {
            match stage.as_str() {
                "usb3" => {
                    s.stage = Stage::Usb3;
                    self.tried.insert(s.port.clone());
                }
                // Yang baru pindah tetap dijaga sampai status pertamanya: MAC-nya belum terbaca di jalur baru.
                "buka" if s.stage != Stage::Usb3 => s.stage = Stage::Opening,
                _ => {}
            }
            return;
        }
        if said.job.is_none() {
            return;
        }
        let bytes = said.bytes();
        if bytes < s.rate_from.1 || s.rate_from.0 == 0. {
            s.rate_from = (said.t, bytes);
        } else if said.t - s.rate_from.0 >= 0.95 {
            let mb = (bytes - s.rate_from.1) as f64 / (said.t - s.rate_from.0) / 1e6;
            s.rate = Some(mb.round() as f32);
            s.rate_from = (said.t, bytes);
        }
        s.stage = Stage::Ready;
        s.said = said;
        self.failed.remove(&port);
        let mac = self.stations[&id].said.mac.clone();
        if !mac.is_empty() && self.known.insert(port.clone(), mac.clone()).as_ref() != Some(&mac) {
            self.learn(&port, &mac);
        }
        self.watch_scan(id);
        self.watch_trial(id);
    }

    /// Dongle ini sudah pindah ke USB 3 di jalur lain. Percobaan dan pemindaian yang menunggunya ikut pindah.
    fn moved(&mut self, id: u64, port: Port) {
        let Some(s) = self.stations.get_mut(&id) else {
            return;
        };
        let old = std::mem::replace(&mut s.port, port.clone());
        s.placed = Instant::now();
        self.known.remove(&old);
        self.tried.insert(port.clone());
        if let Some(t) = self.trial.as_mut().filter(|t| t.port == old) {
            t.port = port.clone();
        }
        if let Some(c) = self.scan.as_mut().filter(|c| c.view.port == old) {
            c.view.port = port;
        }
    }

    /// Dua dongle terpasang, atau dua slot tercatat, dengan MAC yang sama. Keduanya hanya bisa dibedakan dari jalurnya.
    fn twins(&self, mac: &str) -> bool {
        let is = |m: Option<&String>| m.is_some_and(|m| m == mac);
        let plugged = self.adapters.iter().filter(|a| is(self.known.get(&a.at)));
        let slots = self.profile.slots.iter().flat_map(|s| &s.receiver);
        plugged.count() > 1 || slots.filter(|r| is(r.mac.as_ref())).count() > 1
    }

    /// Dongle ini baru dikenali: catat MAC dan jalur terbarunya di slot pemiliknya.
    fn learn(&mut self, port: &Port, mac: &str) {
        if self.twins(mac) {
            return; // jalur pemiliknya tidak dipindah ke kembarannya
        }
        let mbps = self
            .adapters
            .iter()
            .find(|a| a.at == *port)
            .map_or(5000, |a| a.mbps);
        let owner = self.profile.slots.iter().any(|s| {
            s.receiver
                .as_ref()
                .is_some_and(|r| r.mac.as_deref() == Some(mac))
        });
        let before = self.profile.clone();
        for r in self.profile.slots.iter_mut().flat_map(|s| &mut s.receiver) {
            let mine = r.mac.as_deref() == Some(mac);
            if mine || (!owner && r.mac.is_none() && r.ports().any(|p| p == port)) {
                r.mac = Some(mac.into());
                r.moved(port.clone(), mbps);
            }
        }
        if self.profile != before {
            self.save();
        }
    }

    fn gone(&mut self, id: u64, code: Option<i32>) {
        let Some(s) = self.stations.remove(&id) else {
            return;
        };
        if s.closing.is_some() {
            return;
        }
        let (kind, detail) = s.fatal.unwrap_or_default();
        let goggles = matches!(s.job, Job::Watch(system, _) if system.goggles());
        let why = match kind.as_str() {
            "hilang" | "lepas" => left_usb(goggles),
            "sibuk" if goggles => tr!(
                "Another app is using the goggles",
                "Goggles dipakai aplikasi lain"
            ),
            "izin" if goggles => tr!(
                "macOS denied access to the goggles",
                "macOS menolak akses ke goggles"
            ),
            "gagal" if goggles => tr!(
                "The goggles failed to open: {detail}",
                "Goggles gagal dibuka: {detail}"
            ),
            "usb2" => tr!(
                "The dongle runs at USB 2, too slow for video. Move it to a USB 3 port",
                "Dongle berjalan di USB 2, terlalu lambat untuk video. Pindahkan ke port USB 3"
            ),
            "sibuk" => tr!(
                "Another app is using the dongle",
                "Dongle dipakai aplikasi lain"
            ),
            "izin" => tr!(
                "macOS denied access to the dongle",
                "macOS menolak akses ke dongle"
            ),
            "gagal" => tr!(
                "The dongle failed to open: {detail}",
                "Dongle gagal dibuka: {detail}"
            ),
            _ => {
                let code = code.map_or("—".into(), |c| c.to_string());
                tr!(
                    "The receiver helper stopped (code {code})",
                    "Pembantu penerima berhenti (kode {code})"
                )
            }
        };
        if self.adapters.iter().any(|a| a.at == s.port) {
            let tries = self.failed.get(&s.port).map_or(1, |f| f.tries + 1);
            let until = Instant::now() + Duration::from_millis(500 << tries.min(4));
            self.failed.insert(
                s.port.clone(),
                Failure {
                    why: why.clone(),
                    tries,
                    until,
                },
            );
        }
        if self
            .scan
            .as_ref()
            .is_some_and(|c| c.view.active() && c.view.port == s.port)
        {
            self.end_scan(Phase::Failed(why.clone()));
        }
        if self.trial.as_ref().is_some_and(|t| t.port == s.port) {
            self.end_trial(Err(why));
        }
    }

    // ---- perubahan slot

    fn apply(&mut self, i: usize, mut to: Slot) {
        if i >= self.profile.slots.len() {
            return;
        }
        to.name = to.name.trim().to_owned();
        let n = self.apply.as_ref().map_or(0, |a| a.n) + 1;
        self.apply = Some(ApplyView {
            n,
            slot: i,
            result: None,
        });
        if let Err(e) = to.check() {
            return self.end_apply(i, Err(e));
        }
        let Some(r) = &mut to.receiver else {
            return self.commit(i, to);
        };
        // Di jalur yang tercatat bisa jadi kini ada dongle lain. Yang itu tidak ikut terambil.
        let port = r
            .ports()
            .find(|p| {
                let here = |a: &Adapter| a.at == **p && a.goggles == to.system.goggles();
                self.adapters.iter().any(here) && r.same(self.known.get(p), [*p])
            })
            .cloned();
        if let Some(mac) = port.as_ref().and_then(|p| self.known.get(p)) {
            r.mac = Some(mac.clone());
        }
        let places = self.places();
        let twins = r.mac.as_ref().is_some_and(|m| self.twins(m));
        let clash = self.profile.slots.iter().enumerate().find(|(j, s)| {
            let same = !twins
                && s.receiver
                    .as_ref()
                    .is_some_and(|q| q.mac.is_some() && q.mac == r.mac);
            *j != i
                && (same
                    || port
                        .as_ref()
                        .is_some_and(|p| places[*j] == Place::At(p.clone())))
        });
        if let Some((_, s)) = clash {
            let Text { en, id } = used_by(&s.name);
            return self.end_apply(i, Err(tr!("{en}.", "{id}.")));
        }
        if to.receiver == self.profile.slots[i].receiver {
            return self.commit(i, to);
        }
        let Some(port) = port else {
            let why = if to.system.goggles() {
                tr!(
                    "Those goggles are not connected.",
                    "Goggles itu tidak tersambung."
                )
            } else {
                tr!(
                    "That dongle is not plugged in.",
                    "Dongle itu tidak terpasang."
                )
            };
            return self.end_apply(i, Err(why));
        };
        if places[i] == Place::At(port.clone()) {
            return self.commit(i, to);
        }
        if self
            .scan
            .as_ref()
            .is_some_and(|s| s.view.active() && s.view.port == port)
        {
            self.end_scan(Phase::Cancelled);
        }
        self.failed.remove(&port);
        self.trial = Some(Trial {
            slot: i,
            to,
            port,
            since: Instant::now(),
        });
    }

    fn commit(&mut self, i: usize, to: Slot) {
        self.profile.slots[i] = to;
        self.save();
        self.end_apply(i, Ok(()));
    }

    fn end_apply(&mut self, slot: usize, result: Result<(), Text>) {
        self.trial = None;
        let n = self.apply.as_ref().map_or(1, |a| a.n);
        self.apply = Some(ApplyView {
            n,
            slot,
            result: Some(result),
        });
    }

    fn end_trial(&mut self, result: Result<(), Text>) {
        let Some(t) = self.trial.take() else { return };
        match result {
            Ok(()) => self.commit(t.slot, t.to),
            Err(Text { en, id }) => {
                let why = tr!(
                    "{en}. The previous setup stays in use.",
                    "{id}. Susunan sebelumnya tetap dipakai."
                );
                self.end_apply(t.slot, Err(why));
            }
        }
    }

    fn watch_trial(&mut self, id: u64) {
        let (Some(t), Some(s)) = (&mut self.trial, self.stations.get(&id)) else {
            return;
        };
        // Goggles yang belum berbagi gambar tetap boleh dipasang. Alasannya tampil di ubinnya.
        let ready = match &s.said.goggles {
            Some(g) => g.state != "buka",
            None => s.said.radio.banks > 0,
        };
        if t.port != s.port || !s.current() || s.job == Job::Idle || !ready {
            return;
        }
        let (slot, port, mac) = (t.slot, s.port.clone(), self.known.get(&s.port).cloned());
        if let Some(r) = &mut t.to.receiver {
            r.mac = mac.clone();
            r.moved(port, if s.said.goggles.is_some() { 0 } else { 5000 });
        }
        // MAC-nya baru terbaca sekarang, jadi baru sekarang ketahuan bila dongle ini milik slot lain.
        let owner = self.profile.slots.iter().enumerate().find(|(j, s)| {
            let theirs = s.receiver.as_ref().and_then(|r| r.mac.as_ref());
            *j != slot && theirs.is_some() && theirs == mac.as_ref()
        });
        let result = match owner {
            Some((_, s)) if !mac.is_some_and(|m| self.twins(&m)) => Err(used_by(&s.name)),
            _ => Ok(()),
        };
        self.end_trial(result);
    }

    // ---- pemindaian

    fn start_scan(&mut self, kind: Kind, borrow: Option<usize>) {
        self.end_scan(Phase::Cancelled);
        let places = self.places();
        let busy = |p: &Port| {
            places.contains(&Place::At(p.clone()))
                || self.trial.as_ref().is_some_and(|t| t.port == *p)
        };
        let port = match borrow {
            Some(i) => match places.get(i) {
                Some(Place::At(p)) => Some(p.clone()),
                _ => None,
            },
            None => {
                let dongles = self.adapters.iter().filter(|a| !a.goggles);
                let mut free: Vec<_> = dongles.filter(|a| !busy(&a.at)).collect();
                // Yang sudah terbuka lebih dulu, lalu yang di USB 3.
                free.sort_by_key(|a| (self.at(&a.at).is_none(), a.mbps < 5000));
                free.first().map(|a| a.at.clone())
            }
        };
        let Some(port) = port else { return };
        self.failed.remove(&port);
        let view = ScanView {
            kind,
            port,
            borrowed: borrow,
            phase: Phase::Opening,
            progress: 0.,
            hits: Vec::new(),
        };
        self.scan = Some(Scan {
            view,
            serial: self.serial,
            since: Instant::now(),
        });
        self.serial += 1;
    }

    fn end_scan(&mut self, phase: Phase) {
        if let Some(s) = &mut self.scan
            && s.view.active()
        {
            s.view.phase = phase;
        }
    }

    fn watch_scan(&mut self, id: u64) {
        let (Some(c), Some(s)) = (&mut self.scan, self.stations.get(&id)) else {
            return;
        };
        if !c.view.active()
            || c.view.port != s.port
            || !s.current()
            || s.job != Job::Scan(c.view.kind, c.serial)
        {
            return;
        }
        if c.view.phase == Phase::Opening {
            (c.view.phase, c.since) = (Phase::Running, Instant::now());
        }
        let r = &s.said.radio;
        let done = if let (Kind::Hdzero, Some(h)) = (c.view.kind, &s.said.hdz_scan) {
            c.view.progress = h.step as f32 / h.steps.max(1) as f32;
            c.view.hits = h.found.iter().filter_map(hdz_hit).collect();
            h.done
        } else {
            let passes = if c.view.kind == Kind::Low { 2 } else { 3 };
            let step = r.scan_step as f32 / r.scan_steps.max(1) as f32;
            c.view.progress = ((r.passes as f32 + step) / passes as f32).min(1.);
            c.view.hits = analog_hits(&r.pilots);
            r.passes >= passes
        };
        if done {
            self.end_scan(Phase::Done);
        }
    }

    // ---- setiap langkah

    fn places(&self) -> Vec<Place> {
        let moving = self.stations.values().filter(|s| s.stage == Stage::Usb3);
        let pinned = moving
            .filter_map(|s| Some((s.slot?, s.port.clone())))
            .collect();
        resolve(&self.profile.slots, &self.adapters, &self.known, &pinned)
    }

    fn step(&mut self) {
        let now = Instant::now();
        for from in [Source::Dongle, Source::Goggles] {
            let l = &mut self.listers[from as usize];
            if l.running.is_none() && now >= l.again {
                l.again = now + Duration::from_secs(1);
                self.list_adapters(from);
            }
        }
        if let Some(s) = &self.scan
            && s.view.active()
        {
            let limit = match (&s.view.phase, s.view.kind) {
                (Phase::Opening, _) => OPEN_LIMIT,
                (_, Kind::Analog) => Duration::from_secs(20),
                _ => Duration::from_secs(35),
            };
            if s.since.elapsed() > limit {
                self.end_scan(Phase::Failed(tr!(
                    "The dongle did not finish the scan",
                    "Dongle tidak menyelesaikan pemindaian"
                )));
            }
        }
        if self
            .trial
            .as_ref()
            .is_some_and(|t| t.since.elapsed() > OPEN_LIMIT)
        {
            self.end_trial(Err(tr!(
                "The new receiver was not ready within 20 seconds",
                "Penerima baru tidak siap dalam 20 detik"
            )));
        }
        self.reconcile(now);
        self.publish();
    }

    fn reconcile(&mut self, now: Instant) {
        let places = self.places();
        let mut want: HashMap<Port, (Job, Option<usize>)> = HashMap::new();
        for (i, (place, slot)) in places.iter().zip(&self.profile.slots).enumerate() {
            if let Place::At(p) = place {
                want.insert(p.clone(), (Job::Watch(slot.system, slot.mhz()), Some(i)));
            }
        }
        if let Some(t) = &self.trial {
            want.insert(t.port.clone(), (Job::Watch(t.to.system, t.to.mhz()), None));
        }
        if let Some(s) = self.scan.as_ref().filter(|s| s.view.active()) {
            let owner = want.get(&s.view.port).and_then(|w| w.1);
            want.insert(
                s.view.port.clone(),
                (Job::Scan(s.view.kind, s.serial), owner),
            );
        }
        let moving = self.switching();
        for s in self.stations.values_mut() {
            let present = self.adapters.iter().any(|a| a.at == s.port);
            let hung = now - s.last_line
                > if s.stage == Stage::Ready && s.said.goggles.is_none() {
                    Duration::from_secs(4)
                } else {
                    OPEN_LIMIT
                };
            let unused = !want.contains_key(&s.port)
                && s.job == Job::Idle
                && now - s.idle_since > IDLE_LIMIT;
            if s.closing.is_some()
                || hung
                || unused
                || (!present && !moving && s.placed.elapsed() > Duration::from_secs(2))
            {
                s.close();
                continue;
            }
            let (job, slot) = want.get(&s.port).cloned().unwrap_or((Job::Idle, None));
            s.slot = slot;
            if s.stage == Stage::Ready && s.job != job {
                self.serial += 1;
                s.assign(job, self.serial);
            }
        }
        for port in want.keys() {
            let goggles = self.goggles_at(port);
            let Some(helper) = (if goggles { &self.goggles } else { &self.helper }).clone() else {
                continue;
            };
            let waiting = self.failed.get(port).is_some_and(|f| now < f.until);
            let present = self.adapters.iter().any(|a| a.at == *port);
            if waiting || !present || self.at(port).is_some() {
                continue;
            }
            let id = u64::from(self.next());
            match Station::start(self, id, &helper, port) {
                Ok(mut s) => {
                    s.slot = want[port].1;
                    self.stations.insert(id, s);
                }
                Err(e) => {
                    let why = tr!(
                        "The receiver helper could not start: {e}",
                        "Pembantu penerima tidak bisa dijalankan: {e}"
                    );
                    self.failed.insert(
                        port.clone(),
                        Failure {
                            why,
                            tries: 1,
                            until: now + Duration::from_secs(5),
                        },
                    );
                }
            }
        }
    }

    /// Daftar dongle datang dari proses sendiri yang tidak pernah membuka perangkatnya.
    fn list_adapters(&mut self, from: Source) {
        let helper = match from {
            Source::Dongle => &self.helper,
            Source::Goggles => &self.goggles,
        };
        let Some(helper) = helper else { return };
        let spawned = Command::new(helper)
            .arg("pantau")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut child) = spawned else { return };
        let (stdin, Some(out)) = (child.stdin.take(), child.stdout.take()) else {
            return;
        };
        let child = Arc::new(Mutex::new(child));
        self.listers[from as usize].running = Some((child.clone(), stdin));
        let tx = self.tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let said = match serde_json::from_str(&line) {
                    Ok(Listed::Adapters { mut adapters }) => {
                        for a in &mut adapters {
                            a.goggles = from == Source::Goggles;
                        }
                        Msg::Adapters(from, adapters)
                    }
                    Ok(Listed::Synced { dicari: true }) => Msg::Synced,
                    _ => continue,
                };
                let _ = tx.send(said);
            }
            let _ = child.lock().map(|mut c| c.wait());
            let _ = tx.send(Msg::ListerGone(from));
        });
    }

    fn publish(&mut self) {
        let places = self.places();
        let scanned = self
            .scan
            .as_ref()
            .filter(|s| s.view.active())
            .map(|s| &s.view.port);
        let link = |i: usize| {
            let port = match &places[i] {
                Place::Empty => return Link::Empty,
                Place::Unplugged => return Link::Unplugged,
                Place::Remap => return Link::Remap,
                Place::At(p) => p,
            };
            if scanned == Some(port) {
                return Link::Borrowed;
            }
            let watching = Job::Watch(self.profile.slots[i].system, self.profile.slots[i].mhz());
            let opening = Link::Opening(match self.goggles_at(port) {
                true => t("Opening goggles", "Membuka goggles"),
                false => t("Opening dongle", "Membuka dongle"),
            });
            match self.at(port) {
                Some(s) if s.closing.is_some() => {
                    Link::Opening(t("Reconnecting", "Menyambung ulang"))
                }
                Some(s) if s.stage == Stage::Usb3 => {
                    Link::Opening(t("Moving to USB 3", "Memindahkan ke USB 3"))
                }
                Some(s) if s.job == watching => Link::Live(Live {
                    feed: s.feed.clone(),
                    tag: s.tag,
                    signal: s.signal(),
                }),
                Some(_) => opening,
                None => match self.failed.get(port) {
                    Some(f) => Link::Trouble(f.why.clone()),
                    None => opening,
                },
            }
        };
        let slots = self.profile.slots.iter().enumerate();
        let slots = slots
            .map(|(i, s)| SlotView {
                setup: s.clone(),
                link: link(i),
            })
            .collect();
        let adapter = |a: &Adapter| AdapterView {
            at: a.at.clone(),
            name: a.name.clone(),
            mbps: a.mbps,
            mac: self.known.get(&a.at).cloned(),
            user: match places.iter().position(|p| *p == Place::At(a.at.clone())) {
                Some(i) => User::Slot(i),
                None if scanned == Some(&a.at) => User::Scan,
                None => User::Free,
            },
            rate: self.at(&a.at).and_then(|s| s.rate),
            trouble: self.failed.get(&a.at).map(|f| f.why.clone()),
            goggles: a.goggles,
            twglass: a.twglass,
        };
        let simulated = self
            .helper
            .as_ref()
            .is_some_and(|h| h.file_name().is_some_and(|n| n == "ark-rx-sim"));
        let view = View {
            origin: if simulated {
                Origin::Simulated
            } else {
                Origin::Live
            },
            helper_missing: self.helper.is_none(),
            goggles_missing: self.goggles.is_none(),
            syncing: self.syncing,
            adapters: self.adapters.iter().map(adapter).collect(),
            slots,
            side: self.profile.side,
            scan: self.scan.as_ref().map(|s| s.view.clone()),
            apply: self.apply.clone(),
            note: self.note.clone(),
        };
        let mut out = self.out.lock().unwrap();
        let changed = **out != view;
        *out = Arc::new(view);
        drop(out);
        if changed {
            (self.wake)();
        }
    }
}

fn used_by(name: &str) -> Text {
    tr!(
        "{name} is using this dongle",
        "Dongle ini sedang dipakai {name}"
    )
}

fn left_usb(goggles: bool) -> Text {
    match goggles {
        true => tr!("The goggles were disconnected", "Goggles terputus"),
        false => tr!("The dongle left USB", "Dongle lepas dari USB"),
    }
}

fn whole(v: f64) -> Option<i32> {
    v.is_finite().then_some(v.round() as i32)
}

fn hdz_hit(f: &HdzFound) -> Option<Hit> {
    let other = !f.unsupported.is_empty();
    Some(Hit {
        mhz: channels::nearest(f.mhz)?,
        measured: f.mhz as f32,
        format: if other {
            f.unsupported.clone()
        } else {
            f.mode.trim_start_matches("HDZero ").into()
        },
        lock: None,
        snr_db: whole(f.snr),
        unsupported: other,
    })
}

/// Satu baris per kanal, dari sinkronisasi video yang paling stabil.
fn analog_hits(pilots: &[Pilot]) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut found: Vec<&Pilot> = pilots.iter().filter(|p| !p.std.is_empty()).collect();
    found.sort_by(|a, b| {
        (b.lock, b.snr)
            .partial_cmp(&(a.lock, a.snr))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for p in found {
        if let Some(mhz) = channels::nearest(p.mhz)
            && hits.iter().all(|h| h.mhz != mhz)
        {
            let format = p
                .std
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_owned();
            let lock = Some(p.lock as f32);
            hits.push(Hit {
                mhz,
                measured: p.mhz as f32,
                format,
                lock,
                snr_db: whole(p.snr),
                unsupported: false,
            });
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        profile::{Receiver, SLOTS},
        shm,
    };

    fn port(n: i32) -> Port {
        Port {
            bus: n,
            path: "1".into(),
        }
    }
    fn adapter(n: i32) -> Adapter {
        Adapter {
            at: port(n),
            name: "uji".into(),
            mbps: 5000,
            goggles: false,
            twglass: false,
        }
    }
    fn slot(mac: Option<&str>, n: Option<i32>) -> Slot {
        let mut s = Profile::default().slots[0].clone();
        s.receiver = Some(Receiver {
            mac: mac.map(Into::into),
            usb3: n.map(port),
            usb2: None,
        });
        s
    }
    fn known(all: &[(i32, &str)]) -> HashMap<Port, String> {
        all.iter().map(|(n, m)| (port(*n), m.to_string())).collect()
    }
    fn places(slots: &[Slot], attached: &[i32], known_: &[(i32, &str)]) -> Vec<Place> {
        let attached: Vec<_> = attached.iter().map(|n| adapter(*n)).collect();
        resolve(slots, &attached, &known(known_), &HashMap::new())
    }
    fn at(n: i32) -> Place {
        Place::At(port(n))
    }

    #[test]
    fn dongle_dikenali_lewat_mac_walau_ditukar_portnya() {
        let slots = [slot(Some("a"), Some(1)), slot(Some("b"), Some(2))];
        // Belum pernah dibuka: jalurnya dipercaya dulu.
        assert_eq!(places(&slots, &[1, 2], &[]), [at(1), at(2)]);
        // Setelah terbaca ternyata tertukar.
        assert_eq!(
            places(&slots, &[1, 2], &[(1, "b"), (2, "a")]),
            [at(2), at(1)]
        );
        // Baru satu yang terbaca: slot b sudah pasti, slot a memeriksa dongle yang tersisa.
        assert_eq!(places(&slots, &[1, 2], &[(1, "b")]), [at(2), at(1)]);
        // Pindah ke port yang sama sekali baru, urutan daftar dari sistem tidak berpengaruh.
        assert_eq!(
            places(&slots, &[9, 7], &[(7, "a"), (9, "b")]),
            [at(7), at(9)]
        );
    }

    #[test]
    fn dongle_lepas_dibedakan_dari_dongle_yang_bukan_miliknya() {
        let slots = [slot(Some("a"), Some(1)), slot(Some("b"), Some(2))];
        assert_eq!(places(&slots, &[2], &[(2, "b")]), [Place::Unplugged, at(2)]);
        // Ada dongle lain yang belum terbaca: dibuka dulu untuk memastikan.
        assert_eq!(places(&slots, &[2, 5], &[(2, "b")]), [at(5), at(2)]);
        assert_eq!(
            places(&slots, &[2, 5], &[(2, "b"), (5, "c")]),
            [Place::Unplugged, at(2)]
        );
        // Dongle asing di jalurnya sendiri: ada yang menukar, jadi operator yang memutuskan.
        assert_eq!(
            places(&slots, &[1, 2], &[(1, "c"), (2, "b")]),
            [Place::Remap, at(2)]
        );
        // Tanpa MAC hanya jalurnya yang bisa dipercaya.
        let slots = [slot(None, Some(1))];
        assert_eq!(places(&slots, &[1], &[]), [at(1)]);
        assert_eq!(places(&slots, &[3], &[]), [Place::Remap]);
    }

    #[test]
    fn goggles_dan_dongle_tidak_saling_menggantikan() {
        let goggles = |n| Adapter {
            goggles: true,
            ..adapter(n)
        };
        let mut slots = [slot(Some("a"), Some(1)), slot(Some("g"), Some(2))];
        slots[1].system = System::Goggles;
        let got = |all: &[Adapter]| resolve(&slots, all, &HashMap::new(), &HashMap::new());
        // Yang belum dikenal dibuka untuk memastikan, tetapi hanya yang sejenis.
        assert_eq!(got(&[goggles(7)]), [Place::Unplugged, at(7)]);
        assert_eq!(got(&[adapter(7)]), [at(7), Place::Unplugged]);
        assert_eq!(got(&[goggles(1), adapter(2)]), [at(2), at(1)]);
    }

    #[test]
    fn mac_kembar_memakai_jalur_port() {
        let slots = [slot(Some("x"), Some(1)), slot(Some("x"), Some(2))];
        assert_eq!(
            places(&slots, &[2, 1], &[(1, "x"), (2, "x")]),
            [at(1), at(2)]
        );
        // Kembarannya dicabut: yang tersisa tetap milik slotnya, bukan milik slot yang disebut lebih dulu.
        assert_eq!(places(&slots, &[2], &[(2, "x")]), [Place::Unplugged, at(2)]);
        assert_eq!(places(&slots, &[1], &[(1, "x")]), [at(1), Place::Unplugged]);
        // Dipindah ke port lain: tidak bisa dipastikan, jadi operator yang memutuskan.
        assert_eq!(
            places(&slots, &[2, 3], &[(2, "x"), (3, "x")]),
            [Place::Remap, at(2)]
        );
        // Dongle kembar yang kebetulan ada di jalur slot lain.
        assert_eq!(
            places(&[slot(Some("b"), Some(2))], &[1, 2], &[(1, "x"), (2, "x")]),
            [Place::Remap]
        );
    }

    #[test]
    fn selama_pindah_ke_usb3_dongle_baru_tidak_direbut_slot_lain() {
        let slots = [slot(Some("a"), Some(1)), slot(Some("b"), Some(2))];
        let pinned = HashMap::from([(0, port(1))]);
        let got = resolve(&slots, &[adapter(8)], &HashMap::new(), &pinned);
        assert_eq!(got, [at(1), Place::Unplugged]);
    }

    #[test]
    fn hasil_pindai_digabung_per_kanal_dan_diurutkan_dari_kunci_terbaik() {
        let p = |mhz, std: &str, lock, snr| Pilot {
            mhz,
            std: std.into(),
            snr,
            lock,
        };
        let hits = analog_hits(&[
            p(5740.4, "PAL 4 bidang", 0.5, 30.),
            p(5880.1, "NTSC", 0.9, 12.),
            p(5879.2, "NTSC", 0.4, 11.),
            p(5715., "NTSC", 1., 40.),
            p(5658., "", 1., 40.),
        ]);
        let short: Vec<_> = hits.iter().map(|h| (h.mhz, h.format.as_str())).collect();
        assert_eq!(short, [(5880, "NTSC"), (5740, "PAL")]);
    }

    #[test]
    fn yang_hilang_di_semua_antrean_terhitung() {
        let said = r#"{"radio":{"usb_dropped":1,"dropped":2,"decode_dropped":4},"hdz":{"lost":8}}"#;
        assert_eq!(serde_json::from_str::<Said>(said).unwrap().lost(), 15);
    }

    #[test]
    fn status_mengikuti_umur_gambar_dan_nomor_perintah() {
        let feed = Arc::new(Feed::new().unwrap());
        let live = |tag| {
            Link::Live(Live {
                feed: feed.clone(),
                tag,
                signal: Signal::default(),
            })
        };
        assert_eq!(live(1).state(10.), State::Searching);
        feed.ring.write(
            1,
            Picture {
                width: 4,
                height: 4,
                tag: 1,
                t_ready: 10.,
                ..Picture::default()
            },
            0,
        );
        assert!(feed.arrived(1));
        assert_eq!(live(1).state(10.05), State::Locked);
        assert_eq!(live(1).state(10.4), State::Stale);
        assert_eq!(live(1).state(11.5), State::Lost);
        assert_eq!(
            live(2).state(10.05),
            State::Searching,
            "gambar kanal lama tidak dihitung"
        );
        assert_eq!(Link::Unplugged.state(0.), State::Unplugged);
    }

    // ---- dari ujung ke ujung dengan ark-rx-sim, hanya bila ARK_RX_SIM menunjuk ke sana

    struct Rig {
        engine: Engine,
        scene: PathBuf,
        profile: PathBuf,
    }
    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.scene.parent().unwrap());
        }
    }
    const DONGLES: &str = "dongle 1 1 5000 02:00:00:00:00:01\ndongle 2 1 5000 02:00:00:00:00:02\n";
    const AIR: &str = "vtx 5658 NTSC 1\nvtx 5732 PAL 2\nvtx 5843 HDZ720 3\n";

    impl Rig {
        fn new(name: &str, scene: &str) -> Option<Self> {
            let Some(helper) = std::env::var_os("ARK_RX_SIM") else {
                eprintln!("dilewati: ARK_RX_SIM belum diisi");
                return None;
            };
            let dir = std::env::temp_dir().join(format!("ark-uji-{}-{name}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            // Setiap uji punya panggungnya sendiri, sedangkan ARK_SIM berlaku untuk satu proses.
            let (run, stage, profile) = (
                dir.join("ark-rx-uji"),
                dir.join("panggung"),
                dir.join("profil.json"),
            );
            let text = format!(
                "#!/bin/sh\nARK_SIM='{}' exec '{}' \"$@\"\n",
                stage.display(),
                Path::new(&helper).display()
            );
            fs::write(&run, text).unwrap();
            fs::set_permissions(&run, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            fs::write(&stage, scene).unwrap();
            Some(Self {
                engine: Engine::live(Some(run), None, profile.clone(), Arc::new(|| {})),
                scene: stage,
                profile,
            })
        }
        fn stage(&self, scene: &str) {
            let fresh = self.scene.with_extension("baru");
            fs::write(&fresh, scene).unwrap();
            fs::rename(fresh, &self.scene).unwrap();
        }
        fn until(&self, what: &str, seconds: u64, ok: impl Fn(&View) -> bool) -> Arc<View> {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(seconds) {
                let v = self.engine.view();
                if ok(&v) {
                    return v;
                }
                thread::sleep(Duration::from_millis(10));
            }
            let v = self.engine.view();
            let states: Vec<_> = v
                .slots
                .iter()
                .take(3)
                .map(|s| s.link.state(shm::now()))
                .collect();
            panic!(
                "{what}: tidak terjadi dalam {seconds} s. {states:?} {:?} {:?} {:?}",
                v.adapters, v.scan, v.apply
            );
        }
        fn slot(&self, i: usize, channel: &str, system: System, dongle: Option<i32>) -> Slot {
            let receiver = dongle.map(|n| Receiver::at(port(n), 5000, None));
            Slot {
                channel: channel.into(),
                system,
                receiver,
                ..self.engine.view().slots[i].setup.clone()
            }
        }
        fn apply(&self, i: usize, to: Slot) -> Result<(), Text> {
            self.engine.send(Msg::Apply(i, to));
            thread::sleep(Duration::from_millis(30));
            let v = self.until("jawaban terapkan", 25, |v| {
                v.apply
                    .as_ref()
                    .is_some_and(|a| a.slot == i && a.result.is_some())
            });
            v.apply.clone().unwrap().result.unwrap()
        }
        fn locked(&self, i: usize) -> Arc<View> {
            self.until("terkunci", 12, |v| {
                v.slots[i].link.state(shm::now()) == State::Locked
            })
        }
    }

    #[test]
    fn ujung_ke_ujung_dua_dongle_ditukar_port_dan_dicabut() {
        let Some(rig) = Rig::new("tukar", &format!("{DONGLES}{AIR}")) else {
            return;
        };
        rig.until("dua dongle", 5, |v| v.adapters.len() == 2);
        rig.apply(0, rig.slot(0, "R1", System::Analog, Some(1)))
            .unwrap();
        rig.apply(1, rig.slot(1, "R3", System::Analog, Some(2)))
            .unwrap();
        rig.locked(0);
        let v = rig.locked(1);
        let macs: Vec<_> = v.slots[..2]
            .iter()
            .map(|s| s.setup.receiver.clone().unwrap().mac.unwrap())
            .collect();
        assert_eq!(macs, ["02:00:00:00:00:01", "02:00:00:00:00:02"]);
        // Satu dongle tidak boleh dipakai dua slot.
        let clash = rig.apply(2, rig.slot(2, "R6", System::Analog, Some(1)));
        assert!(clash.unwrap_err().en.contains("Pilot 1"));
        // Cabut keduanya, lalu pasang tertukar: setiap slot tetap mendapat dongle miliknya.
        rig.stage(AIR);
        rig.until("USB lepas", 6, |v| {
            v.slots[..2]
                .iter()
                .all(|s| s.link.state(shm::now()) == State::Unplugged)
        });
        rig.stage(&format!(
            "dongle 1 1 5000 02:00:00:00:00:02\ndongle 2 1 5000 02:00:00:00:00:01\n{AIR}"
        ));
        let v = rig.until("tersambung lagi di port baru", 15, |v| {
            let on = |i, n| {
                v.adapters
                    .iter()
                    .any(|a| a.at == port(n) && a.user == User::Slot(i))
            };
            on(0, 2)
                && on(1, 1)
                && (0..2).all(|i| v.slots[i].link.state(shm::now()) == State::Locked)
        });
        assert_eq!(v.slots.len(), SLOTS);
        // Profil yang tersimpan sudah mengikuti port barunya.
        let (saved, _) = Profile::load(&rig.profile);
        assert_eq!(
            saved.slots[0].receiver.as_ref().unwrap().usb3,
            Some(port(2))
        );
        // Satu dongle lepas tidak mengganggu yang lain.
        rig.stage(&format!("dongle 1 1 5000 02:00:00:00:00:02\n{AIR}"));
        rig.until("hanya slot 1 lepas", 6, |v| {
            v.slots[0].link.state(shm::now()) == State::Unplugged
        });
        rig.locked(1);
    }

    #[test]
    fn ujung_ke_ujung_pindai_pinjam_batal_dan_pulih() {
        let one = "dongle 1 1 5000 02:00:00:00:00:01\n";
        let Some(rig) = Rig::new("pindai", &format!("{one}{AIR}vtx 5473 HDZ540S 4\n")) else {
            return;
        };
        rig.until("satu dongle", 5, |v| v.adapters.len() == 1);
        rig.engine.send(Msg::Scan(Kind::Analog, None));
        let done = |v: &View| v.scan.as_ref().is_some_and(|s| s.phase == Phase::Done);
        let v = rig.until("pindai dengan dongle bebas", 20, done);
        let found: Vec<_> = v
            .scan
            .as_ref()
            .unwrap()
            .hits
            .iter()
            .map(|h| (h.mhz, h.format.clone()))
            .collect();
        assert!(
            found.contains(&(5658, "NTSC".into())) && found.contains(&(5732, "PAL".into())),
            "{found:?}"
        );
        assert_eq!(found.len(), 2, "HDZero bukan video analog: {found:?}");

        rig.apply(0, rig.slot(0, "R1", System::Analog, Some(1)))
            .unwrap();
        rig.locked(0);
        // Semua dongle terpakai: tanpa izin meminjam tidak ada yang terganggu.
        rig.engine.send(Msg::ForgetScan);
        rig.engine.send(Msg::Scan(Kind::Hdzero, None));
        thread::sleep(Duration::from_millis(300));
        assert!(rig.engine.view().scan.is_none());
        rig.locked(0);
        // Pinjam, lalu batalkan di tengah jalan: kanal awal kembali.
        rig.engine.send(Msg::Scan(Kind::Hdzero, Some(0)));
        let running = |v: &View| v.scan.as_ref().is_some_and(|s| s.progress > 0.1);
        let v = rig.until("pindai jalan", 10, running);
        assert_eq!(v.slots[0].link.state(shm::now()), State::Borrowed);
        rig.engine.send(Msg::StopScan);
        rig.until("dibatalkan", 2, |v| {
            v.scan.as_ref().is_some_and(|s| s.phase == Phase::Cancelled)
        });
        rig.locked(0);
        // Pinjam sampai selesai: hasilnya hanya yang benar-benar terdekode, lalu kanal awal kembali.
        rig.engine.send(Msg::Scan(Kind::Hdzero, Some(0)));
        let v = rig.until("pindai HDZero", 30, done);
        let hits = &v.scan.as_ref().unwrap().hits;
        let found: Vec<_> = hits.iter().map(|h| (h.mhz, h.format.as_str())).collect();
        assert_eq!(found, [(5843, "720p60"), (5473, "540p60")]);
        rig.locked(0);
        // Pindah sistem tanpa membuka ulang dongle.
        rig.apply(0, rig.slot(0, "L4", System::Hdzero, Some(1)))
            .unwrap();
        let v = rig.locked(0);
        assert!(
            matches!(&v.slots[0].link, Link::Live(l) if l.signal.format == "540p60" || l.signal.format.is_empty())
        );
    }

    #[test]
    fn ujung_ke_ujung_dongle_baru_gagal_tidak_merusak_slot() {
        let two = "dongle 1 1 5000 02:00:00:00:00:01\ndongle 2 1 5000 02:00:00:00:00:02 macet\n";
        let Some(rig) = Rig::new("gagal", &format!("{two}{AIR}")) else {
            return;
        };
        rig.until("dua dongle", 5, |v| v.adapters.len() == 2);
        rig.apply(0, rig.slot(0, "R1", System::Analog, Some(1)))
            .unwrap();
        rig.locked(0);
        let before = rig.engine.view().slots[0].setup.clone();
        // Dongle 2 terdaftar tetapi tidak pernah mengalir, lalu dicabut di tengah percobaan.
        rig.engine
            .send(Msg::Apply(0, rig.slot(0, "R3", System::Analog, Some(2))));
        thread::sleep(Duration::from_secs(1));
        assert_eq!(
            rig.engine.view().apply.as_ref().unwrap().result,
            None,
            "belum ada data dari dongle 2"
        );
        rig.locked(0);
        rig.stage(&format!("dongle 1 1 5000 02:00:00:00:00:01\n{AIR}"));
        // Dicabut berarti langsung ditolak, bukan menunggu batas 20 detik.
        let v = rig.until("ditolak", 4, |v| {
            v.apply.as_ref().is_some_and(|a| a.result.is_some())
        });
        match v.apply.clone().unwrap().result.unwrap() {
            Err(why) => {
                assert!(why.en.contains("previous setup stays"), "{why}");
                assert_eq!(v.slots[0].setup, before);
            }
            Ok(()) => panic!("seharusnya ditolak"),
        }
        rig.locked(0);
        let nameless = Slot {
            name: "  ".into(),
            ..before.clone()
        };
        let why = rig.apply(0, nameless).unwrap_err();
        assert_eq!(why.en, "Enter a pilot name first.");
        assert_eq!(rig.engine.view().slots[0].setup, before);
    }

    #[test]
    fn ujung_ke_ujung_dongle_usb2_pindah_ke_usb3() {
        let mac = |n: i32| format!("02:00:00:00:00:0{n}");
        let cold = |n: i32| {
            let (bus, usb3) = (n + 10, n + 20);
            format!("dongle {bus} 1 480 {} pindah:{usb3}:1\n", mac(n))
        };
        let Some(rig) = Rig::new("usb3", &format!("{}{AIR}", cold(1))) else {
            return;
        };
        rig.until("dongle di USB 2", 5, |v| v.adapters.len() == 1);
        // Dongle yang belum pernah dibuka langsung dipakai memindai.
        rig.engine.send(Msg::Scan(Kind::Analog, None));
        let v = rig.until("pindai setelah pindah", 20, |v| {
            v.scan.as_ref().is_some_and(|s| !s.active())
        });
        let scan = v.scan.as_ref().unwrap();
        assert_eq!((&scan.phase, scan.port.clone()), (&Phase::Done, port(21)));
        assert_eq!(scan.hits.len(), 2);
        // Yang ini langsung dipasang ke slot. Slotnya mencatat MAC dan jalur USB 3-nya.
        rig.stage(&format!("{}{AIR}", cold(2)));
        rig.until("dongle kedua", 5, |v| {
            v.adapters.len() == 1 && v.adapters[0].at == port(12)
        });
        let mut to = rig.slot(0, "R1", System::Analog, None);
        to.receiver = Some(Receiver::at(port(12), 480, None));
        rig.apply(0, to).unwrap();
        let v = rig.locked(0);
        let r = v.slots[0].setup.receiver.clone().unwrap();
        assert_eq!(
            (r.mac, r.usb3, r.usb2),
            (Some(mac(2)), Some(port(22)), Some(port(12)))
        );
        // Port yang hanya USB 2 ditolak dengan alasannya, dan slot yang sudah jalan tidak terganggu.
        let slow = format!("dongle 13 1 480 {}\n", mac(3));
        rig.stage(&format!("{slow}dongle 22 1 5000 {}\n{AIR}", mac(2)));
        rig.until("dongle lambat", 5, |v| v.adapters.len() == 2);
        let mut to = rig.slot(1, "R3", System::Analog, None);
        to.receiver = Some(Receiver::at(port(13), 480, None));
        let why = rig.apply(1, to).unwrap_err();
        assert!(why.en.contains("USB 3 port"), "{why}");
        assert!(rig.engine.view().slots[1].link == Link::Empty);
        rig.locked(0);
    }

    #[test]
    fn ujung_ke_ujung_dongle_lain_di_port_lama_tidak_terambil() {
        let Some(rig) = Rig::new("port-lama", &format!("{DONGLES}{AIR}")) else {
            return;
        };
        rig.until("dua dongle", 5, |v| v.adapters.len() == 2);
        rig.apply(0, rig.slot(0, "R1", System::Analog, Some(1)))
            .unwrap();
        rig.apply(1, rig.slot(1, "R3", System::Analog, Some(2)))
            .unwrap();
        // Keduanya dicabut, lalu dongle slot 2 dipasang di port slot 1.
        rig.stage(AIR);
        rig.until("USB lepas", 6, |v| v.adapters.is_empty());
        rig.stage(&format!("dongle 1 1 5000 02:00:00:00:00:02\n{AIR}"));
        rig.until("dongle 2 di port 1", 12, |v| {
            v.adapters.len() == 1
                && v.adapters[0].user == User::Slot(1)
                && v.slots[1].link.state(shm::now()) == State::Locked
        });
        let mut to = rig.engine.view().slots[0].setup.clone();
        to.channel = "R6".into();
        rig.apply(0, to).unwrap();
        let v = rig.engine.view();
        let macs: Vec<_> = v.slots[..2]
            .iter()
            .map(|s| s.setup.receiver.clone().unwrap().mac.unwrap())
            .collect();
        assert_eq!(macs, ["02:00:00:00:00:01", "02:00:00:00:00:02"]);
        rig.locked(1);
    }

    #[test]
    fn ujung_ke_ujung_dongle_kembar_dipakai_dua_slot() {
        let twins = "dongle 1 1 5000 02:00:00:00:00:01\ndongle 2 1 5000 02:00:00:00:00:01\n";
        let Some(rig) = Rig::new("kembar", &format!("{twins}{AIR}")) else {
            return;
        };
        rig.until("dua dongle", 5, |v| v.adapters.len() == 2);
        rig.apply(0, rig.slot(0, "R1", System::Analog, Some(1)))
            .unwrap();
        let tag = |v: &View, i: usize| match &v.slots[i].link {
            Link::Live(l) => l.tag,
            _ => 0,
        };
        let first = tag(&rig.locked(0), 0);
        rig.apply(1, rig.slot(1, "R3", System::Analog, Some(2)))
            .unwrap();
        rig.locked(1);
        let v = rig.locked(0);
        assert_eq!(tag(&v, 0), first, "slot pertama tidak disentuh");
        let ports: Vec<_> = v.slots[..2]
            .iter()
            .map(|s| s.setup.receiver.clone().unwrap().usb3.unwrap())
            .collect();
        assert_eq!(ports, [port(1), port(2)]);
        let clash = rig.apply(2, rig.slot(2, "R6", System::Analog, Some(1)));
        assert!(clash.unwrap_err().en.contains("Pilot 1"));
        // Dongle pertama dicabut: dongle kedua tidak diambil alih slot pertama.
        let second = tag(&v, 1);
        rig.stage(&format!("dongle 2 1 5000 02:00:00:00:00:01\n{AIR}"));
        rig.until("slot pertama lepas", 5, |v| {
            v.slots[0].link == Link::Unplugged
        });
        thread::sleep(Duration::from_secs(1));
        assert_eq!(tag(&rig.locked(1), 1), second);
        let (saved, note) = Profile::load(&rig.profile);
        assert_eq!((saved.slots.len(), note), (SLOTS, None));
        let kept = |i: usize| saved.slots[i].receiver.clone().unwrap().usb3.unwrap();
        assert_eq!([kept(0), kept(1)], [port(1), port(2)]);
    }
}
