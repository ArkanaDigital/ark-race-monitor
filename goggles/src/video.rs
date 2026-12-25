//! Dari bita H.264 atau NV12 ke gambar RGBX di memori bersama milik aplikasi.
use std::{
    ffi::{c_int, c_void},
    io, ptr,
    sync::atomic::{AtomicU64, Ordering::*, fence},
};

unsafe extern "C" {
    fn ark_dekoder_buka() -> *mut c_void;
    fn ark_dekoder_tutup(d: *mut c_void);
    fn ark_dekoder_putus(d: *mut c_void) -> c_int;
    fn ark_dekoder_potong(
        d: *mut c_void,
        data: *const u8,
        size: c_int,
        out: *mut *const u8,
        n: *mut c_int,
    ) -> c_int;
    fn ark_dekoder_gambar(
        d: *mut c_void,
        data: *const u8,
        size: c_int,
        width: *mut c_int,
        height: *mut c_int,
    ) -> c_int;
    fn ark_dekoder_rgbx(d: *const c_void, dst: *mut u8);
    fn ark_nv12_rgbx(src: *const u8, width: c_int, height: c_int, dst: *mut u8);
}

const PADDING: usize = 64; // AV_INPUT_BUFFER_PADDING_SIZE

/// Jam yang sama dengan `shm::now` di aplikasi, dalam detik.
pub fn now() -> f64 {
    let clock = if cfg!(target_os = "macos") {
        libc::CLOCK_MONOTONIC_RAW
    } else {
        libc::CLOCK_MONOTONIC
    };
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(clock, &mut t) };
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}

pub struct Decoder {
    raw: *mut c_void,
    scratch: Vec<u8>,
    /// Ukuran gambar terakhir yang selesai didekode.
    pub size: (u32, u32),
}

impl Decoder {
    pub fn new() -> Result<Self, String> {
        let raw = unsafe { ark_dekoder_buka() };
        if raw.is_null() {
            return Err("the H.264 decoder did not start".into());
        }
        Ok(Self {
            raw,
            scratch: Vec::new(),
            size: (0, 0),
        })
    }

    /// Sesi baru: potongan lama yang belum lengkap tidak boleh menyambung ke aliran barunya.
    pub fn cut(&mut self) -> Result<(), String> {
        match unsafe { ark_dekoder_putus(self.raw) } {
            0 => Ok(()),
            _ => Err("the H.264 parser did not start".into()),
        }
    }

    /// Bita aliran yang batas gambarnya tidak diketahui. Hasilnya gambar-gambar utuh yang masih terkompresi.
    /// shortcut: ujung gambar baru diketahui dari awal gambar berikutnya, jadi gambarnya tertahan satu bingkai.
    /// Ganti bila rekaman dari goggles menunjukkan penanda ujung gambar yang bisa dipercaya.
    pub fn split(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.scratch.clear();
        self.scratch.extend_from_slice(bytes);
        self.scratch.resize(bytes.len() + PADDING, 0);
        let (mut at, mut all) = (0, Vec::new());
        while at < bytes.len() {
            let (mut out, mut n) = (ptr::null(), 0);
            let left = (bytes.len() - at) as c_int;
            let used = unsafe {
                ark_dekoder_potong(
                    self.raw,
                    self.scratch.as_ptr().add(at),
                    left,
                    &mut out,
                    &mut n,
                )
            };
            if n > 0 && !out.is_null() {
                all.push(unsafe { std::slice::from_raw_parts(out, n as usize) }.to_vec());
            }
            if used < 0 || (used == 0 && n == 0) {
                break;
            }
            at += used as usize;
        }
        all
    }

    /// Dekode satu gambar. true: hasilnya siap diambil dengan `Ring::h264`.
    pub fn decode(&mut self, picture: &[u8]) -> bool {
        let (mut w, mut h) = (0, 0);
        let size = picture.len() as c_int;
        let got = unsafe { ark_dekoder_gambar(self.raw, picture.as_ptr(), size, &mut w, &mut h) };
        self.size = (w.max(0) as u32, h.max(0) as u32);
        got == 1 && w > 0 && h > 0
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { ark_dekoder_tutup(self.raw) };
    }
}

// Tata letaknya sama dengan src/shm.rs dan receiver/src/ring.h, ubah ketiganya bersamaan.
const HEAD: usize = 64;

#[repr(C)]
#[derive(Clone, Copy)]
struct Picture {
    width: u32,
    height: u32,
    field: i32,
    aspect: u32,
    tag: u32,
    unused: u32,
    t_first: f64,
    t_last: f64,
    t_ready: f64,
}
#[repr(C)]
struct Slot {
    seq: AtomicU64,
    picture: Picture,
    pad: u64,
}
const _: () = assert!(size_of::<Slot>() == HEAD);

/// Cincin gambar milik aplikasi, sisi penulis.
pub struct Ring {
    base: *mut u8,
    bytes: usize,
    slots: u64,
    slot_bytes: usize,
    n: u64,
}

impl Ring {
    pub fn open(fd: c_int) -> io::Result<Self> {
        unsafe {
            let mut stat: libc::stat = std::mem::zeroed();
            if libc::fstat(fd, &mut stat) != 0 {
                return Err(io::Error::last_os_error());
            }
            let bytes = stat.st_size as usize;
            let wrong = || io::Error::other("the picture memory does not match this app version");
            if bytes < HEAD {
                return Err(wrong());
            }
            let rw = libc::PROT_READ | libc::PROT_WRITE;
            let base = libc::mmap(ptr::null_mut(), bytes, rw, libc::MAP_SHARED, fd, 0);
            if base == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            let [magic, version, slots, slot_bytes] = base.cast::<[u32; 4]>().read();
            let ring = Self {
                base: base.cast(),
                bytes,
                slots: slots.into(),
                slot_bytes: slot_bytes as usize,
                n: 0,
            };
            let need = HEAD + slots as usize * (HEAD + slot_bytes as usize);
            if magic != 0x474b_5241 || version != 1 || slots < 2 || bytes < need {
                return Err(wrong());
            }
            Ok(ring)
        }
    }

    /// Hasilnya nomor gambar, None bila gambarnya tidak muat.
    fn write(
        &mut self,
        (width, height): (u32, u32),
        tag: u32,
        t: (f64, f64),
        fill: impl FnOnce(*mut u8),
    ) -> Option<u64> {
        if width as usize * height as usize * 4 > self.slot_bytes {
            return None;
        }
        self.n += 1;
        let n = self.n;
        unsafe {
            let at = HEAD + (n % self.slots) as usize * (HEAD + self.slot_bytes);
            let slot = self.base.add(at).cast::<Slot>();
            (*slot).seq.store(2 * n - 1, Relaxed);
            fence(Release);
            fill(self.base.add(at + HEAD));
            let picture = Picture {
                width,
                height,
                field: -1,
                aspect: if width * 2 >= height * 3 { 169 } else { 43 },
                tag,
                unused: 0,
                t_first: t.0,
                t_last: t.1,
                t_ready: now(),
            };
            ptr::addr_of_mut!((*slot).picture).write_volatile(picture);
            (*slot).seq.store(2 * n, Release);
            (*self.base.add(16).cast::<AtomicU64>()).store(n, Release);
        }
        Some(n)
    }

    pub fn h264(&mut self, d: &Decoder, tag: u32, t: (f64, f64)) -> Option<u64> {
        self.write(d.size, tag, t, |dst| unsafe {
            ark_dekoder_rgbx(d.raw, dst)
        })
    }

    pub fn nv12(&mut self, size: (u32, u32), px: &[u8], tag: u32, t: (f64, f64)) -> Option<u64> {
        let (w, h) = (size.0 as usize, size.1 as usize);
        if w == 0
            || h == 0
            || w % 2 + h % 2 > 0
            || px.len() != w.checked_mul(h)?.checked_mul(3)? / 2
        {
            return None;
        }
        self.write(size, tag, t, |dst| unsafe {
            ark_nv12_rgbx(px.as_ptr(), w as c_int, h as c_int, dst)
        })
    }
}
impl Drop for Ring {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.base.cast(), self.bytes) };
    }
}
