//! Gambar dari goggles yang memakai TWGlass, lewat antarmuka USB-nya atau lewat jaringan.
//!
//! Ditulis dari uraian protokol Screen Cast versi 5 dan tautan kendalinya. Tidak ada kode TWGlass di sini.
use crate::{
    Fail, Station, View,
    usb::{self, Ends, Handle, Reader},
    video::now,
};
use std::{
    collections::BTreeSet,
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket},
    time::{Duration, Instant},
};

const VERSION: u32 = 5;
const BIGGEST: usize = 16 << 20;
const PORT: u16 = 47801;

fn broken(what: impl Into<String>) -> Fail {
    Fail::new("putus", what.into())
}

// ---- Tautan kendali: hanya untuk meminta goggles memulai Screen Cast

fn field(out: &mut Vec<u8>, number: u8, body: &[u8]) {
    out.push(number << 3 | 2);
    varint(out, body.len() as u32);
    out.extend_from_slice(body);
}
fn number(out: &mut Vec<u8>, number: u8, value: u32) {
    out.push(number << 3);
    varint(out, value);
}
fn varint(out: &mut Vec<u8>, mut v: u32) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

fn take_varint(d: &mut &[u8]) -> Option<u64> {
    let mut v = 0;
    for shift in (0..64).step_by(7) {
        let (first, rest) = d.split_first()?;
        *d = rest;
        v |= u64::from(first & 127) << shift;
        if first & 128 == 0 {
            return Some(v);
        }
    }
    None
}
/// Isi protobuf: nomor, nilai angka, nilai bita.
fn fields(mut d: &[u8]) -> Vec<(u64, u64, &[u8])> {
    let mut all = Vec::new();
    while let Some(key) = take_varint(&mut d) {
        let skip = match key & 7 {
            0 => {
                let Some(v) = take_varint(&mut d) else { break };
                all.push((key >> 3, v, &d[..0]));
                continue;
            }
            1 => 8,
            5 => 4,
            2 => match take_varint(&mut d) {
                Some(n) => n as usize,
                None => break,
            },
            _ => break,
        };
        let Some((body, rest)) = d.split_at_checked(skip) else {
            break;
        };
        all.push((key >> 3, 0, body));
        d = rest;
    }
    all
}

fn put(h: &Handle, ends: Ends, data: &[u8]) -> Result<(), Fail> {
    let second = Duration::from_secs(1);
    let failed = |e| broken(format!("USB write: {e}"));
    h.write_bulk(ends.output, data, second).map_err(failed)?;
    if data.len().is_multiple_of(ends.packet) {
        h.write_bulk(ends.output, &[], second).map_err(failed)?;
    }
    Ok(())
}

fn tell(h: &Handle, ends: Ends, message: &[u8]) -> Result<(), Fail> {
    let mut frame = vec![b'T', 1, 0, 0];
    frame.extend_from_slice(&(message.len() as u32).to_le_bytes());
    frame.extend_from_slice(message);
    put(h, ends, &frame)
}

/// Balasan dengan nomor ini. Sisa jawaban untuk program sebelumnya dilewati.
fn answer(h: &Handle, ends: Ends, want: u64, wait: Duration) -> Result<Vec<u8>, Fail> {
    let (t0, mut buffer, mut data) = (Instant::now(), vec![0; 32768], Vec::<u8>::new());
    while t0.elapsed() < wait {
        match h.read_bulk(ends.input, &mut buffer, Duration::from_millis(500)) {
            Ok(n) => data.extend_from_slice(&buffer[..n]),
            Err(rusb::Error::Timeout) => continue,
            Err(e) => return Err(broken(format!("USB read: {e}"))),
        }
        while data.len() >= 8 {
            let n = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
            if data[0] != b'T' || data[1] != 1 || n > 16384 {
                data.clear();
                break;
            }
            if data.len() < 8 + n {
                break;
            }
            let found = fields(&data[8..8 + n]).into_iter().find(|f| f.0 == want);
            if let Some((_, _, body)) = found {
                return Ok(body.to_vec());
            }
            data.drain(..8 + n);
        }
    }
    Err(broken("TWGlass on the goggles did not answer"))
}

fn hello() -> Vec<u8> {
    let (mut body, mut all) = (Vec::new(), Vec::new());
    number(&mut body, 1, 2); // program komputer
    number(&mut body, 2, 1);
    field(&mut body, 3, b"ark-goggles");
    field(&mut all, 1, &body);
    all
}

fn launch() -> Vec<u8> {
    let (mut app, mut request, mut all) = (Vec::new(), Vec::new(), Vec::new());
    field(&mut app, 1, b"screencast");
    number(&mut app, 3, 1); // ganti yang sedang berjalan
    number(&mut app, 4, 15000);
    number(&mut request, 1, 1);
    field(&mut request, 2, &app);
    field(&mut all, 2, &request);
    all
}

fn start(h: &Handle) -> Result<(), Fail> {
    let ends = usb::twglass(h, usb::CONTROL)?;
    usb::claim(h, ends.number)?;
    let talk = || {
        tell(h, ends, &hello())?;
        answer(h, ends, 1, Duration::from_secs(5))?;
        tell(h, ends, &launch())?;
        let reply = answer(h, ends, 2, Duration::from_secs(20))?;
        let all = fields(&reply);
        if all.iter().any(|f| f.0 == 2 && f.1 != 0) {
            let why = all
                .iter()
                .find(|f| f.0 == 3)
                .map_or(&b"no reason given"[..], |f| f.2);
            return Err(broken(format!("TWGlass: {}", String::from_utf8_lossy(why))));
        }
        Ok(())
    };
    let result = talk();
    let _ = h.release_interface(ends.number);
    result
}

// ---- Aliran gambar

fn record(tag: &[u8; 4], body: &[u32]) -> Vec<u8> {
    let mut out = (4 + 4 * body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(tag);
    out.extend(body.iter().flat_map(|w| w.to_be_bytes()));
    out
}
fn u32_be(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4)
        .map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()))
}

/// Penanda dan isinya.
type Record = ([u8; 4], Vec<u8>);

/// Memotong aliran bita menjadi catatan. Sisa sesi lama dilewati sampai INFO dengan nomor kita.
struct Records {
    data: Vec<u8>,
    nonce: u32,
    synced: bool,
}

impl Records {
    fn new(nonce: u32) -> Self {
        Self {
            data: Vec::new(),
            nonce,
            synced: false,
        }
    }

    /// Catatan berikutnya: penanda dan isinya.
    fn next(&mut self) -> Result<Option<Record>, Fail> {
        while !self.synced {
            let head = record(b"INFO", &[0; 6]);
            let Some(at) = self.data.windows(8).position(|w| *w == head[..8]) else {
                let keep = self.data.len().min(7);
                self.data.drain(..self.data.len() - keep);
                return Ok(None);
            };
            self.data.drain(..at);
            if self.data.len() < head.len() {
                return Ok(None);
            }
            self.synced = u32_be(&self.data, 12) == self.nonce;
            if !self.synced {
                self.data.drain(..8);
            }
        }
        if self.data.len() < 8 {
            return Ok(None);
        }
        let n = u32_be(&self.data, 0) as usize;
        if !(4..=BIGGEST).contains(&n) {
            return Err(broken("the video stream lost its place"));
        }
        if self.data.len() < 4 + n {
            return Ok(None);
        }
        let tag = self.data[4..8].try_into().unwrap();
        let body = self.data[8..4 + n].to_vec();
        self.data.drain(..4 + n);
        Ok(Some((tag, body)))
    }
}

pub fn over_usb(h: &Handle, view: View, station: &mut Station) -> Result<(), Fail> {
    let ends = usb::twglass(h, usb::VIDEO)?;
    usb::claim(h, ends.number)?;
    station.note("buka", "");
    start(h)?;
    let reader = Reader::usb(h, ends.input);
    // Tanpa kompresi, USB 2 membawa 720x540 pada 30 gambar per detik.
    receive(reader, |d| put(h, ends, d), view, 2, station)
}

pub fn over_network(at: SocketAddr, view: View, station: &mut Station) -> Result<(), Fail> {
    station.note("buka", "");
    let failed = |e: std::io::Error| broken(format!("{at}: {e}"));
    let mut out = TcpStream::connect_timeout(&at, Duration::from_secs(3)).map_err(failed)?;
    let _ = out.set_nodelay(true);
    out.set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(failed)?;
    out.set_write_timeout(Some(Duration::from_secs(1)))
        .map_err(failed)?;
    let mut input = out.try_clone().map_err(failed)?;
    let reader = Reader::new(move |buffer| match input.read(buffer) {
        Ok(0) => Err("the goggles closed the connection".into()),
        Ok(n) => Ok(Some(n)),
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(format!("network read: {e}")),
    });
    let put = |d: &[u8]| {
        out.write_all(d)
            .map_err(|e| broken(format!("network write: {e}")))
    };
    receive(reader, put, view, 4, station)
}

fn receive(
    reader: Reader,
    mut put: impl FnMut(&[u8]) -> Result<(), Fail>,
    view: View,
    scale: u32,
    station: &mut Station,
) -> Result<(), Fail> {
    let nonce = crate::random() as u32;
    let [format, scale, fps] = match view {
        View::Screen => [1, 0, 0],
        View::Camera => [2, scale, 30],
    };
    station.decoder.cut()?;
    put(&record(b"HELO", &[VERSION, nonce, format, scale, fps]))?;
    let mut records = Records::new(nonce);
    let mut size = (0, 0);
    let (mut heard, mut pinged) = (Instant::now(), Instant::now());
    // Gambar kamera baru dijawab setelah gambar pertamanya masuk.
    let patience = Duration::from_secs(if view == View::Camera { 12 } else { 5 });
    loop {
        if station.tend()? {
            if records.synced {
                let _ = put(&record(b"QUIT", &[]));
            }
            return Ok(());
        }
        if records.synced && pinged.elapsed() >= Duration::from_secs(1) {
            put(&record(b"PING", &[0, 0]))?;
            pinged = Instant::now();
        }
        let Some(part) = reader.next(Duration::from_millis(10))? else {
            let limit = if records.synced {
                Duration::from_secs(4)
            } else {
                patience
            };
            if heard.elapsed() >= limit {
                return Err(broken("the goggles sent nothing"));
            }
            continue;
        };
        heard = Instant::now();
        let at = now();
        records.data.extend_from_slice(&part);
        while let Some((tag, body)) = records.next()? {
            match &tag {
                b"INFO" if u32_be(&body, 0) != VERSION => {
                    let v = u32_be(&body, 0);
                    return Err(broken(format!("Screen Cast version {v} is not supported")));
                }
                b"INFO" => {
                    size = (u32_be(&body, 8), u32_be(&body, 12));
                    station.note("tunggu", "waiting for the first picture");
                }
                b"FRAM" if body.len() > 12 => {
                    station.bytes += body.len() as u64;
                    let late = reader.behind() > 256;
                    match view {
                        View::Screen => station.h264(&body[12..], at, late),
                        View::Camera => station.nv12(size, &body[12..], at, late),
                    }
                }
                b"DONE" => return Err(broken(String::from_utf8_lossy(&body))),
                _ => {}
            }
        }
    }
}

// ---- Mencari goggles di jaringan

/// Alamat broadcast dan semua tetangga di jaringan kecil milik komputer ini.
fn addresses() -> (BTreeSet<Ipv4Addr>, BTreeSet<Ipv4Addr>) {
    let mut cast = BTreeSet::from([Ipv4Addr::new(192, 168, 4, 1)]); // hotspot goggles
    let mut near = BTreeSet::new();
    unsafe {
        let mut list = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return (cast, near);
        }
        let mut at = list;
        while let Some(i) = at.as_ref() {
            at = i.ifa_next;
            let v4 = |a: *const libc::sockaddr| {
                let a = a
                    .as_ref()
                    .filter(|a| i32::from(a.sa_family) == libc::AF_INET)?;
                let a = &*std::ptr::from_ref(a).cast::<libc::sockaddr_in>();
                Some(u32::from_be(a.sin_addr.s_addr))
            };
            if i.ifa_flags as i32 & libc::IFF_LOOPBACK != 0 || i.ifa_addr.is_null() {
                continue;
            }
            let (Some(own), false) = (v4(i.ifa_addr), i.ifa_netmask.is_null()) else {
                continue;
            };
            // Di macOS keluarga alamat pada netmask bisa kosong.
            let mask = &*i.ifa_netmask.cast::<libc::sockaddr_in>();
            let mask = u32::from_be(mask.sin_addr.s_addr);
            if mask == 0 || mask == u32::MAX {
                continue;
            }
            cast.insert(Ipv4Addr::from(own | !mask));
            if !mask < 1024 {
                let all = (own & mask) + 1..(own | !mask);
                near.extend(all.filter(|a| *a != own).map(Ipv4Addr::from));
            }
        }
        libc::freeifaddrs(list);
    }
    (cast, near)
}

/// Alamat di jawaban harus alamat pengirimnya, supaya jawaban palsu tidak mengarahkan ke tempat lain.
fn endpoint(reply: &[u8], from: Ipv4Addr) -> Option<SocketAddrV4> {
    let text = std::str::from_utf8(reply).ok()?;
    let (ip, port) = text
        .strip_prefix("TGD! ")?
        .strip_suffix('\n')?
        .split_once(' ')?;
    let ip: Ipv4Addr = ip.parse().ok()?;
    let port: u16 = port.parse().ok()?;
    (ip == from && port > 0).then(|| SocketAddrV4::new(ip, port))
}

/// Alamat bridge N3 yang diteruskan lewat `adb forward` di komputer yang sama. TWGlass di N3
/// mendengarkan di loopback perangkat; tombol Screen Cast di menus N3 menyalakannya, lalu
/// `ark-goggles` meneruskan port ini lewat ADB.
pub const LOCAL: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 47800);

/// Apakah ada yang menerima sambungan TCP di alamat itu. Sambungan langsung ditutup, jadi bridge
/// tidak memulai sesi gambar; hanya dipakai untuk menemukan N3 yang sudah diteruskan ke komputer.
fn reachable(at: SocketAddrV4) -> bool {
    TcpStream::connect_timeout(&SocketAddr::V4(at), Duration::from_millis(200)).is_ok()
}

/// N3 yang sudah diteruskan ke loopback komputer, atau None.
pub fn local() -> Option<SocketAddrV4> {
    reachable(LOCAL).then_some(LOCAL)
}

/// Tanya jaringan sekali: broadcast dulu, lalu tiap alamat, karena Wi-Fi goggles yang tidur melewatkan broadcast.
/// N3 lewat `adb forward` ditambahkan bila port lokalnya menjawab.
pub fn discover() -> BTreeSet<SocketAddrV4> {
    let mut found = BTreeSet::new();
    if let Some(at) = local() {
        found.insert(at);
    }
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return found;
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(50)));
    let (cast, near) = addresses();
    let near: Vec<_> = near.into_iter().collect();
    let mut rounds: Vec<Vec<Ipv4Addr>> = vec![cast.iter().copied().collect(); 4];
    rounds.extend(near.chunks(48).map(<[_]>::to_vec));
    rounds.extend(vec![Vec::new(); 5]);
    for round in rounds {
        for ip in round {
            let _ = socket.send_to(b"TGD?", (ip, PORT));
        }
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(200) {
            let mut buffer = [0; 64];
            if let Ok((n, SocketAddr::V4(from))) = socket.recv_from(&mut buffer) {
                found.extend(endpoint(&buffer[..n], *from.ip()));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sisa_sesi_lama_dilewati() {
        let mut r = Records::new(7);
        let mut all = record(b"FRAM", &[1, 2, 3, 4]);
        all.extend(record(b"INFO", &[5, 6, 1920, 1080, 50, 1]));
        all.extend(record(b"INFO", &[5, 7, 1440, 1080, 50, 1]));
        all.extend(record(b"FRAM", &[0, 0, 1, 0xabcd]));
        // Sedikit demi sedikit, karena batas pembacaan USB bisa jatuh di mana saja.
        let mut got = Vec::new();
        for b in all.chunks(3) {
            r.data.extend_from_slice(b);
            while let Some(one) = r.next().ok().unwrap() {
                got.push(one);
            }
        }
        assert_eq!(got.len(), 2);
        assert_eq!((&got[0].0, u32_be(&got[0].1, 8)), (b"INFO", 1440));
        assert_eq!((&got[1].0, u32_be(&got[1].1, 12)), (b"FRAM", 0xabcd));
        r.data.extend_from_slice(&[0xff; 8]);
        assert!(r.next().is_err());
    }

    #[test]
    fn permintaan_mulai() {
        let all = launch();
        let request = fields(&all)[0].2;
        let app = fields(request).iter().find(|f| f.0 == 2).unwrap().2;
        let app = fields(app);
        assert_eq!(app[0].2, b"screencast");
        assert_eq!((app[2].0, app[2].1), (4, 15000));
        assert!(fields(&[0x0a, 200, 1]).is_empty());
    }

    #[test]
    fn endpoint_lokal_n3_terdeteksi() {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = match listener.local_addr().unwrap() {
            SocketAddr::V4(at) => at,
            _ => unreachable!(),
        };
        assert!(reachable(at));
        drop(listener);
        assert!(!reachable(at));
    }

    #[test]
    fn jawaban_harus_dari_alamatnya_sendiri() {
        let me = Ipv4Addr::new(192, 168, 4, 1);
        let ok = endpoint(b"TGD! 192.168.4.1 47800\n", me);
        assert_eq!(ok, Some(SocketAddrV4::new(me, 47800)));
        assert_eq!(endpoint(b"TGD! 192.168.4.9 47800\n", me), None);
        assert_eq!(endpoint(b"TGD! 192.168.4.1 0\n", me), None);
        assert_eq!(endpoint(b"halo", me), None);
    }
}
