//! Cincin gambar di memori bersama, sisi pembaca. Tata letaknya harus sama dengan receiver/src/ring.h.
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    ptr,
    sync::atomic::{AtomicU32, AtomicU64, Ordering::*, fence},
};

const HEAD: usize = 64;
const SLOTS: u64 = 4;
/// Gambar terbesar: 1080p dari goggles DJI, yang tinggi kodenya dibulatkan ke 1088.
const SLOT_BYTES: usize = 1920 * 1088 * 4;
const SIZE: usize = HEAD + SLOTS as usize * (HEAD + SLOT_BYTES);

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// 0 bidang bawah, 1 bidang atas, -1 gambar utuh.
    pub field: i32,
    /// 43, 169, atau 0 bila belum diketahui.
    pub aspect: u32,
    /// Nomor perintah kanal yang menghasilkan gambar ini.
    pub tag: u32,
    pub unused: u32,
    /// Saat baris pertama dan terakhirnya tiba dari USB, dan saat selesai didekode.
    pub t_first: f64,
    pub t_last: f64,
    pub t_ready: f64,
}

#[repr(C)]
struct SlotHead {
    seq: AtomicU64, // ganjil: sedang ditulis. genap: 2 x nomor gambarnya
    picture: Picture,
    pad: u64,
}
const _: () = assert!(size_of::<SlotHead>() == HEAD);

pub struct Ring {
    base: *mut u8,
    fd: OwnedFd,
}
// Isinya hanya dibaca lewat nomor urut atomik.
unsafe impl Send for Ring {}
unsafe impl Sync for Ring {}

impl Ring {
    pub fn new() -> io::Result<Self> {
        static SERIAL: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "/ark-{}-{}\0",
            std::process::id(),
            SERIAL.fetch_add(1, Relaxed)
        );
        let failed = |r: bool| {
            if r {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        unsafe {
            let name = name.as_ptr().cast();
            let fd = libc::shm_open(name, libc::O_CREAT | libc::O_EXCL | libc::O_RDWR, 0o600);
            failed(fd < 0)?;
            let fd = OwnedFd::from_raw_fd(fd);
            libc::shm_unlink(name); // hanya proses yang mewarisi deskriptornya yang bisa membuka
            failed(libc::ftruncate(fd.as_raw_fd(), SIZE as libc::off_t) != 0)?;
            let rw = libc::PROT_READ | libc::PROT_WRITE;
            let base = libc::mmap(
                ptr::null_mut(),
                SIZE,
                rw,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            );
            failed(base == libc::MAP_FAILED)?;
            let head: [u32; 4] = [0x474b_5241, 1, SLOTS as u32, SLOT_BYTES as u32];
            base.cast::<[u32; 4]>().write(head);
            Ok(Self {
                base: base.cast(),
                fd,
            })
        }
    }

    pub fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// Nomor gambar terbaru, 0 bila belum ada.
    pub fn latest(&self) -> u64 {
        unsafe { &*self.base.add(16).cast::<AtomicU64>() }.load(Acquire)
    }

    fn slot(&self, n: u64) -> *mut u8 {
        unsafe {
            self.base
                .add(HEAD + (n % SLOTS) as usize * (HEAD + SLOT_BYTES))
        }
    }

    /// Pakai gambar nomor n langsung di memori bersama, tanpa salinan. None: sudah ditimpa gambar yang lebih baru,
    /// termasuk bila itu terjadi selagi `take` membacanya, jadi hasil `take` saat itu harus dibuang.
    pub fn with<R>(&self, n: u64, take: impl FnOnce(&Picture, &[u8]) -> R) -> Option<R> {
        let head = self.slot(n).cast::<SlotHead>();
        unsafe {
            let seq = &(*head).seq;
            if n == 0 || seq.load(Acquire) != 2 * n {
                return None;
            }
            let picture = ptr::addr_of!((*head).picture).read_volatile();
            let bytes = u64::from(picture.width) * u64::from(picture.height) * 4;
            if bytes == 0 || bytes > SLOT_BYTES as u64 {
                return None;
            }
            let pixels = std::slice::from_raw_parts(self.slot(n).add(HEAD), bytes as usize);
            let out = take(&picture, pixels);
            fence(Acquire);
            (seq.load(Relaxed) == 2 * n).then_some(out)
        }
    }

    #[cfg(test)]
    pub fn write(&self, n: u64, picture: Picture, value: u8) {
        let head = self.slot(n).cast::<SlotHead>();
        unsafe {
            (*head).seq.store(2 * n - 1, SeqCst);
            ptr::addr_of_mut!((*head).picture).write_volatile(picture);
            let bytes = (picture.width * picture.height * 4) as usize;
            ptr::write_bytes(self.slot(n).add(HEAD), value, bytes);
            (*head).seq.store(2 * n, SeqCst);
            (*self.base.add(16).cast::<AtomicU64>()).store(n, SeqCst);
        }
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.base.cast(), SIZE) };
    }
}

/// Jam yang sama dengan std::chrono::steady_clock di pembantu penerima, dalam detik.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gambar_yang_sudah_ditimpa_tidak_dipakai() {
        let ring = Ring::new().unwrap();
        let p = Picture {
            width: 8,
            height: 4,
            field: 1,
            tag: 3,
            ..Picture::default()
        };
        assert_eq!((ring.latest(), ring.with(0, |_, _| ())), (0, None));
        for n in 1..=6 {
            ring.write(n, p, n as u8);
        }
        assert_eq!(ring.latest(), 6);
        assert_eq!(
            ring.with(6, |q, px| (*q, px.len(), px[127])),
            Some((p, 128, 6))
        );
        assert_eq!(ring.with(3, |_, px| px[0]), Some(3));
        assert_eq!(
            ring.with(2, |_, _| ()),
            None,
            "slotnya sudah dipakai nomor 6"
        );
        // Ditimpa selagi dibaca: hasilnya dibuang.
        assert_eq!(ring.with(6, |_, _| ring.write(10, p, 9)), None);
        // Ukuran yang tidak masuk akal tidak dibaca.
        ring.write(11, Picture { width: 0, ..p }, 0);
        assert_eq!(ring.with(11, |_, _| ()), None);
    }
}
