//! Berbagi gambar bawaan goggles lewat kabel USB, tanpa firmware khusus.
//!
//! Goggles tampil sebagai kartu jaringan USB (RNDIS). macOS tidak punya penggeraknya, jadi Ethernet, ARP dan UDP-nya
//! dikerjakan di sini. Tiap goggles punya kabelnya sendiri, sehingga alamat yang sama di semua goggles tidak bertabrakan.
//! Dipindahkan dari fpv-hub milik pembuat aplikasi ini.
use crate::{
    Fail, Station,
    usb::{self, Ends, Handle, Reader},
    video::now,
};
use rusb::{Direction, TransferType};
use std::{
    collections::{HashMap, VecDeque},
    thread,
    time::{Duration, Instant},
};

const HOST_MAC: [u8; 6] = [0x02, 0x41, 0x52, 0x4b, 0x00, 0x01];
const HOST_IP: [u8; 4] = [192, 168, 60, 1];
const GOGGLES_IP: [u8; 4] = [192, 168, 60, 2];
const GOGGLES_PORT: u16 = 9003;

fn broken(what: &str) -> Fail {
    Fail::new("putus", what.into())
}

fn u16_le(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}
fn u16_be(d: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([d[at], d[at + 1]])
}
fn u32_le(d: &[u8], at: usize) -> usize {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as usize
}
fn words(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|w| w.to_le_bytes()).collect()
}

// ---- RNDIS, Ethernet, IPv4 dan UDP

fn wrap(frame: &[u8]) -> Vec<u8> {
    let n = frame.len() as u32;
    let mut out = words(&[1, 44 + n, 36, n, 0, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(frame);
    out
}

fn frames(mut transfer: &[u8]) -> Vec<&[u8]> {
    let mut all = Vec::new();
    while transfer.len() >= 44 && u32_le(transfer, 0) == 1 {
        let (size, n) = (u32_le(transfer, 4), u32_le(transfer, 12));
        let from = u32_le(transfer, 8) + 8;
        if size < 44 || size > transfer.len() || from + n > size {
            break;
        }
        all.push(&transfer[from..from + n]);
        transfer = &transfer[size..];
    }
    all
}

fn arp(kind: u8, to: [u8; 6], ip: [u8; 4]) -> Vec<u8> {
    let mut f = Vec::with_capacity(60);
    f.extend_from_slice(if kind == 1 { &[0xff; 6] } else { &to });
    f.extend_from_slice(&HOST_MAC);
    f.extend_from_slice(&[8, 6, 0, 1, 8, 0, 6, 4, 0, kind]);
    f.extend_from_slice(&HOST_MAC);
    f.extend_from_slice(&HOST_IP);
    f.extend_from_slice(&to);
    f.extend_from_slice(&ip);
    f.resize(60, 0);
    f
}

fn is_arp(f: &[u8]) -> bool {
    f.len() >= 42 && f[12..14] == [8, 6] && f[38..42] == HOST_IP
}

/// Jawaban bila goggles menanyakan alamat kita.
fn arp_reply(f: &[u8]) -> Option<Vec<u8>> {
    (is_arp(f) && u16_be(f, 20) == 1).then(|| {
        arp(
            2,
            f[22..28].try_into().unwrap(),
            f[28..32].try_into().unwrap(),
        )
    })
}

fn udp(to: [u8; 6], port: u16, id: u16, payload: &[u8]) -> Vec<u8> {
    let n = (28 + payload.len()) as u16;
    let mut ip = vec![0x45, 0];
    ip.extend_from_slice(&n.to_be_bytes());
    ip.extend_from_slice(&id.to_be_bytes());
    ip.extend_from_slice(&[0x40, 0, 64, 17, 0, 0]);
    ip.extend_from_slice(&HOST_IP);
    ip.extend_from_slice(&GOGGLES_IP);
    let mut sum: u32 = (0..10).map(|i| u32::from(u16_be(&ip, i * 2))).sum();
    sum = (sum & 0xffff) + (sum >> 16);
    sum = (sum & 0xffff) + (sum >> 16);
    ip[10..12].copy_from_slice(&(!(sum as u16)).to_be_bytes());
    let mut f = Vec::with_capacity(42 + payload.len());
    f.extend_from_slice(&to);
    f.extend_from_slice(&HOST_MAC);
    f.extend_from_slice(&[8, 0]);
    f.extend_from_slice(&ip);
    f.extend_from_slice(&port.to_be_bytes());
    f.extend_from_slice(&GOGGLES_PORT.to_be_bytes());
    f.extend_from_slice(&(n - 20).to_be_bytes());
    f.extend_from_slice(&[0, 0]); // IPv4 membolehkan UDP tanpa jumlah periksa
    f.extend_from_slice(payload);
    f
}

fn udp_payload(f: &[u8], port: u16) -> Option<&[u8]> {
    if f.len() < 42 || f[12..14] != [8, 0] || f[14] >> 4 != 4 || f[23] != 17 {
        return None;
    }
    let (head, total) = (usize::from(f[14] & 15) * 4, usize::from(u16_be(f, 16)));
    if head < 20 || f.len() < 14 + total || total < head + 8 || f[26..30] != GOGGLES_IP {
        return None;
    }
    let at = 14 + head;
    let n = usize::from(u16_be(f, at + 4));
    (f[30..34] == HOST_IP && u16_be(f, at + 2) == port && n >= 8 && at + n <= 14 + total)
        .then(|| &f[at + 8..at + n])
}

/// Jaringan satu goggles.
struct Link {
    h: Handle,
    ends: Ends,
    reader: Reader,
    mac: [u8; 6],
    port: u16,
    id: u16,
    waiting: VecDeque<Vec<u8>>,
}

impl Link {
    fn open(h: &Handle) -> Result<Self, Fail> {
        let config = h.device().active_config_descriptor();
        let config = config.map_err(|e| usb::says("USB descriptor", e))?;
        let mut all = config.interfaces().flat_map(|i| i.descriptors());
        // Antarmuka kontrol RNDIS, dan antarmuka datanya tepat sesudahnya.
        let (control, bell) = all
            .find(|a| a.class_code() == 0xe0)
            .and_then(|a| {
                let mut ends = a.endpoint_descriptors();
                let bell = ends.find(|e| {
                    e.transfer_type() == TransferType::Interrupt && e.direction() == Direction::In
                })?;
                Some((a.interface_number(), bell.address()))
            })
            .ok_or_else(|| Fail::new("gagal", "the goggles offer no USB network".into()))?;
        let ends = usb::ends(h, control + 1)?;
        usb::claim(h, control)?;
        usb::claim(h, ends.number)?;
        command(h, control, bell, &[2, 24, 1, 1, 0, 16384])?;
        // Saringan paket: untuk kita, multicast dan broadcast.
        command(h, control, bell, &[5, 32, 2, 0x0001_010e, 4, 20, 0, 0xf])?;
        let mut link = Self {
            h: h.clone(),
            ends,
            reader: Reader::usb(h, ends.input),
            mac: [0; 6],
            port: 40000 + (crate::random() % 20000) as u16,
            id: 0,
            waiting: VecDeque::new(),
        };
        link.find()?;
        Ok(link)
    }

    fn put(&self, frame: &[u8]) -> Result<(), Fail> {
        let sent = self
            .h
            .write_bulk(self.ends.output, &wrap(frame), Duration::from_secs(1));
        sent.map(|_| ())
            .map_err(|e| broken(&format!("USB write: {e}")))
    }

    /// Tanyakan alamat goggles.
    fn find(&mut self) -> Result<(), Fail> {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) {
            self.put(&arp(1, [0; 6], GOGGLES_IP))?;
            let asked = Instant::now();
            while asked.elapsed() < Duration::from_millis(250) {
                let Some(part) = self.reader.next(Duration::from_millis(20))? else {
                    continue;
                };
                for f in frames(&part) {
                    if let Some(reply) = arp_reply(f) {
                        self.put(&reply)?;
                    }
                    if is_arp(f) && f[28..32] == GOGGLES_IP {
                        self.mac.copy_from_slice(&f[22..28]);
                        return Ok(());
                    }
                }
            }
        }
        Err(broken("the goggles' USB network did not answer"))
    }

    fn send(&mut self, payload: &[u8]) -> Result<(), Fail> {
        self.id = self.id.wrapping_add(1);
        self.put(&udp(self.mac, self.port, self.id, payload))
    }

    fn recv(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, Fail> {
        if self.waiting.is_empty()
            && let Some(part) = self.reader.next(wait)?
        {
            for f in frames(&part) {
                if let Some(reply) = arp_reply(f) {
                    self.put(&reply)?;
                } else if let Some(payload) = udp_payload(f, self.port) {
                    self.waiting.push_back(payload.to_vec());
                }
            }
        }
        Ok(self.waiting.pop_front())
    }
}

/// Satu perintah RNDIS. Kata ketiganya nomor permintaan.
fn command(h: &Handle, control: u8, bell: u8, message: &[u32]) -> Result<(), Fail> {
    let second = Duration::from_secs(1);
    let number = u16::from(control);
    let failed = |e| broken(&format!("USB network setup: {e}"));
    h.write_control(0x21, 0, 0, number, &words(message), second)
        .map_err(failed)?;
    let _ = h.read_interrupt(bell, &mut [0; 16], second);
    // Jawaban dari sesi sebelumnya bisa masih mengantre.
    for _ in 0..64 {
        let mut r = [0; 4096];
        match h.read_control(0xa1, 1, 0, number, &mut r, Duration::from_millis(100)) {
            Ok(n) if n >= 16 => {
                let ours = u32_le(&r, 0) == (message[0] | 0x8000_0000) as usize
                    && u32_le(&r, 8) == message[2] as usize;
                match (ours, u32_le(&r, 12)) {
                    (true, 0) => return Ok(()),
                    (true, code) => return Err(broken(&format!("USB network refused: {code:#x}"))),
                    _ => {}
                }
            }
            Ok(_) | Err(rusb::Error::Timeout | rusb::Error::Pipe) => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(e) => return Err(failed(e)),
        }
    }
    Err(broken("the USB network setup got no answer"))
}

// ---- Sesi gambar

const HEAD: usize = 20;
const OPENER: [u8; 48] = [
    0x30, 0x80, 0x2b, 0xf3, 0x00, 0x00, 0x00, 0x68, 0x58, 0x99, 0x64, 0x00, 0x64, 0x00, 0xc0, 0x05,
    0x14, 0x00, 0x00, 0x64, 0x00, 0x00, 0x01, 0x90, 0x01, 0xc0, 0x05, 0x14, 0x00, 0x00, 0x64, 0x00,
    0x14, 0x00, 0x64, 0x00, 0xc0, 0x05, 0x14, 0x00, 0x00, 0x64, 0x00, 0x01, 0x01, 0x04, 0x01, 0x02,
];

fn crc8(d: &[u8]) -> u8 {
    d.iter().fold(0x77, |sum, b| {
        (0..8).fold(sum ^ b, |s, _| (s >> 1) ^ if s & 1 != 0 { 0x8c } else { 0 })
    })
}
fn crc16(d: &[u8]) -> u16 {
    d.iter().fold(0x3692, |sum, b| {
        (0..8).fold(sum ^ u16::from(*b), |s, _| {
            (s >> 1) ^ if s & 1 != 0 { 0x8408 } else { 0 }
        })
    })
}
/// Panjang, nomor sesi dan jumlah periksa di kepala setiap paket.
fn seal(p: &mut [u8], session: u16) {
    let n = 0x8000 | p.len() as u16;
    p[..2].copy_from_slice(&n.to_le_bytes());
    p[2..4].copy_from_slice(&session.to_le_bytes());
    p[7] = p[..7].iter().fold(0, |a, b| a ^ b);
}

fn opener(session: u16, sequence: u16) -> Vec<u8> {
    let mut p = OPENER.to_vec();
    p[8..10].copy_from_slice(&sequence.to_le_bytes());
    seal(&mut p, session);
    p
}

/// Pesan berkala yang menjaga sesinya tetap hidup.
fn alive(session: u16, sequence: u16, peer: u16, count: u8, inner: u16) -> Vec<u8> {
    let turn = usize::from(count.wrapping_sub(1)) % 5;
    let (command, body): (u8, &[u8]) = match turn {
        4 => (0xb7, &[1, 1, 0, 12, 0]),
        _ => (1, &[]),
    };
    let mut m = vec![0x55, 13 + body.len() as u8, 4];
    m.push(crc8(&m));
    m.extend_from_slice(&[2, [0x0e, 0x1f, 0xa2, 0x00, 0x28][turn]]);
    m.extend_from_slice(&inner.to_le_bytes());
    m.extend_from_slice(&[0x40, 0, command]);
    m.extend_from_slice(body);
    m.extend_from_slice(&crc16(&m).to_le_bytes());
    let mut p = vec![0; HEAD];
    p[4..6].copy_from_slice(&sequence.to_le_bytes());
    p[6] = 5;
    p[8..10].copy_from_slice(&peer.to_le_bytes());
    p[10..12].copy_from_slice(&sequence.to_le_bytes());
    p[16] = count;
    p[17] = 1;
    p.extend_from_slice(&m);
    seal(&mut p, session);
    p
}

/// Kabar gambar terakhir yang sudah diterima.
fn received(session: u16, sequence: u16, state: &[u8]) -> Vec<u8> {
    let mut p = vec![0; 16];
    p[6] = 4;
    p[8..10].copy_from_slice(&sequence.to_le_bytes());
    p[10..12].copy_from_slice(&sequence.to_le_bytes());
    p.extend_from_slice(state);
    seal(&mut p, session);
    p
}

struct Unit {
    parts: Vec<Option<Vec<u8>>>,
    end: u16,
}
impl Unit {
    fn whole(&self) -> bool {
        self.parts.iter().all(Option::is_some)
    }
}

/// Menyambung potongan gambar menurut nomornya.
#[derive(Default)]
struct Joiner {
    units: HashMap<u8, Unit>,
    last: Option<u8>,
    lost: u64,
}

impl Joiner {
    /// Unit yang sudah utuh dan berurutan, masing-masing dengan nomor paket terakhirnya.
    fn push(&mut self, d: &[u8]) -> Vec<(Vec<u8>, u16)> {
        let mut ready = Vec::new();
        if d.len() <= HEAD {
            return ready;
        }
        let (unit, count) = (d[16], usize::from(d[17] & 0x7f));
        let at = usize::from(d[18] & 0x1f) * 2 + usize::from(d[17] >> 7);
        let ahead = |u: u8, last: Option<u8>| match last {
            Some(last) => (1..0x80).contains(&u.wrapping_sub(last)),
            None => true,
        };
        if at >= count || !ahead(unit, self.last) {
            return ready;
        }
        let u = self.units.entry(unit).or_insert_with(|| Unit {
            parts: vec![None; count],
            end: 0,
        });
        if u.parts.len() != count {
            self.units.remove(&unit);
            return ready;
        }
        u.parts[at] = Some(d[HEAD..].to_vec());
        if at + 1 == count {
            u.end = u16_le(d, 4);
        }
        if self.last.is_none() && u.whole() {
            self.last = Some(unit.wrapping_sub(1));
        }
        while let Some(last) = self.last {
            let mut next = last.wrapping_add(1);
            if !self.units.get(&next).is_some_and(Unit::whole) {
                // Yang benar-benar hilang tidak boleh menahan gambar berikutnya.
                let whole = self.units.iter().filter(|(_, u)| u.whole());
                if whole.clone().count() < 8 {
                    break;
                }
                let gap = whole.map(|(u, _)| u.wrapping_sub(last)).min().unwrap_or(1);
                self.lost += u64::from(gap - 1);
                next = last.wrapping_add(gap);
            }
            let u = self.units.remove(&next).unwrap();
            ready.push((u.parts.into_iter().flatten().flatten().collect(), u.end));
            self.last = Some(next);
            self.units.retain(|u, _| ahead(*u, Some(next)));
        }
        ready
    }
}

/// Terima sampai aplikasi meminta pekerjaan lain.
pub fn run(h: &Handle, station: &mut Station) -> Result<(), Fail> {
    let mut link = Link::open(h)?;
    while !session(&mut link, station)? {}
    Ok(())
}

/// true: ada pekerjaan lain. false: sesinya perlu dibuka lagi.
fn session(link: &mut Link, station: &mut Station) -> Result<bool, Fail> {
    let ms = Duration::from_millis;
    let id = (crate::random() as u16).max(1);
    let first = crate::random() as u16 & 0xfff8;
    let mut inner = crate::random() as u16;
    let (mut sequence, mut peer, mut count) = (first, first, 0u8);
    let (mut open, mut state, mut done) = (false, None::<[u8; 18]>, None::<u16>);
    let (mut joiner, mut lost) = (Joiner::default(), 0);
    station.decoder.cut()?;
    link.send(&opener(id, first))?;
    let t0 = Instant::now();
    let (mut asked, mut spoke, mut told) = (t0, t0, t0);
    let (mut heard, mut seen, mut any) = (t0, t0, false);
    loop {
        if station.tend()? {
            return Ok(true);
        }
        let t = Instant::now();
        if t - spoke >= ms(16) {
            sequence = sequence.wrapping_add(8);
            inner = inner.wrapping_add(1);
            count = count.wrapping_add(1);
            link.send(&alive(id, sequence, peer, count, inner))?;
            spoke = t;
        }
        if let (Some(s), Some(end)) = (&state, done)
            && t - told >= ms(20)
        {
            link.send(&received(id, end, s))?;
            told = t;
        }
        if !open && t - asked >= ms(400) {
            link.send(&opener(id, first))?;
            asked = t;
        }
        if let Some(d) = link.recv(ms(2))? {
            heard = Instant::now();
            if d.len() == 9 && u16_le(&d, 2) == id {
                open = true;
            }
            if d.len() < HEAD || u16_le(&d, 2) != id || u16_le(&d, 0) != 0x8000 | d.len() as u16 {
                continue;
            }
            if u16_le(&d, 4) != 0 {
                peer = u16_le(&d, 4);
            }
            if d[6] == 1 && d.len() >= 34 {
                state = d[16..34].try_into().ok();
            }
            if d[6] == 2 {
                (seen, any) = (heard, true);
                let at = now();
                for (bytes, end) in joiner.push(&d) {
                    done = Some(end);
                    station.bytes += bytes.len() as u64;
                    let late = link.reader.behind() > 256;
                    for picture in station.decoder.split(&bytes) {
                        station.h264(&picture, at, late);
                    }
                }
                station.lost += joiner.lost - lost;
                lost = joiner.lost;
            }
        }
        let t = Instant::now();
        if !open && t - t0 >= ms(2000) {
            station.note("tutup", "the goggles are not sharing their view");
            return Ok(false);
        }
        if open && t - heard >= ms(3000) {
            return Err(broken("the goggles stopped answering"));
        }
        // Gambar yang diam disegarkan dengan sesi baru. Goggles yang menampilkan menunya sendiri juga begini.
        if open && t - seen >= ms(if any { 6000 } else { 4000 }) {
            station.note("diam", "the goggles answer but send no video");
            return Ok(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(d: &[u8]) -> String {
        d.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn paket_sesi_sama_dengan_rekaman() {
        assert_eq!(opener(0xf32b, 0x9958), OPENER);
        assert_eq!(
            hex(&alive(0xf32b, 0x9960, 0x9958, 1, 0x1234)),
            "21802bf360990585589960990000000001010000550d0433020e341240000112de"
        );
        let state = [
            0x68, 0xed, 0x68, 0xed, 0, 0, 0, 0, 0x68, 0xc1, 0x88, 0xc1, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(
            hex(&received(0x5dad, 0xf850, &state)),
            "2280ad5d0000045650f850f80000000068ed68ed0000000068c188c1000000000000"
        );
    }

    #[test]
    fn jaringan_bolak_balik() {
        let ask = arp(1, [0; 6], GOGGLES_IP);
        let mut two = wrap(&ask);
        two.extend(wrap(b"dua"));
        assert_eq!(frames(&two), vec![&ask[..], b"dua"]);
        assert!(frames(&two[..50]).is_empty());

        let mut f = udp([2; 6], 45678, 7, b"dji");
        // Balik arahnya, seperti paket dari goggles.
        f[26..30].copy_from_slice(&GOGGLES_IP);
        f[30..34].copy_from_slice(&HOST_IP);
        f[36..38].copy_from_slice(&45678u16.to_be_bytes());
        assert_eq!(udp_payload(&f, 45678), Some(&b"dji"[..]));
        assert_eq!(udp_payload(&f, 1), None);
        assert_eq!(udp_payload(&f[..44], 45678), None);
        let sum: u32 = (0..10).map(|i| u32::from(u16_be(&f, 14 + i * 2))).sum();
        assert_eq!((sum & 0xffff) + (sum >> 16), 0xffff);
    }

    fn piece(unit: u8, count: u8, at: u8, sequence: u16, body: &[u8]) -> Vec<u8> {
        let mut d = vec![0; HEAD];
        d[4..6].copy_from_slice(&sequence.to_le_bytes());
        d[6] = 2;
        d[16] = unit;
        d[17] = count | ((at & 1) << 7);
        d[18] = at >> 1;
        d.extend_from_slice(body);
        d
    }

    #[test]
    fn potongan_disambung_berurutan() {
        let mut j = Joiner::default();
        assert!(j.push(&piece(255, 2, 1, 0x10, b"b")).is_empty());
        assert_eq!(j.push(&piece(255, 2, 0, 8, b"a")), [(b"ab".to_vec(), 0x10)]);
        assert!(j.push(&piece(255, 2, 0, 8, b"a")).is_empty());
        assert!(j.push(&piece(1, 1, 0, 0x20, b"d")).is_empty());
        let two = j.push(&piece(0, 1, 0, 0x18, b"c"));
        assert_eq!(two, [(b"c".to_vec(), 0x18), (b"d".to_vec(), 0x20)]);
        // Unit 2 hilang. Tujuh unit berikutnya menunggu, yang kedelapan melewatinya.
        for u in 3..10 {
            assert!(j.push(&piece(u, 1, 0, 0, b"x")).is_empty());
        }
        assert_eq!(j.push(&piece(10, 1, 0, 0, b"x")).len(), 8);
        assert_eq!(j.lost, 1);
    }
}
