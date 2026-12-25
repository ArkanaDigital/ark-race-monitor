//! Goggles yang terpasang di USB, dan satu pasang endpoint sebagai pipa bita.
use rusb::{Device, DeviceHandle, Direction, GlobalContext, Speed, TransferType};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const DJI: u16 = 0x2ca3;
/// Dipakai Goggles 3 dan, menurut berkas sistemnya, juga Goggles N3.
const GOGGLES: u16 = 0x0020;
/// Antarmuka TWGlass: kelas ff, subkelas 54, lalu protokolnya.
const TWGLASS: (u8, u8) = (0xff, 0x54);
pub const CONTROL: u8 = 1;
pub const VIDEO: u8 = 3;

pub type Handle = Arc<DeviceHandle<GlobalContext>>;

pub struct Found {
    pub device: Device<GlobalContext>,
    pub bus: i32,
    pub port: String,
    pub mbps: u32,
    pub twglass: bool,
}

/// Semua goggles yang bisa dipakai, tanpa membuka satu pun.
pub fn list() -> Vec<Found> {
    let Ok(all) = rusb::devices() else {
        return Vec::new();
    };
    let one = |device: Device<GlobalContext>| {
        let d = device.device_descriptor().ok()?;
        if d.vendor_id() != DJI {
            return None;
        }
        let twglass = interface(&device, |c| c == (TWGLASS.0, TWGLASS.1, VIDEO)).is_some();
        // Kelas e0: jaringan USB standar (RNDIS). Unit udara DJI memakai nomor produk lain.
        let standard = d.product_id() == GOGGLES && interface(&device, |c| c.0 == 0xe0).is_some();
        if !twglass && !standard {
            return None;
        }
        let port: Vec<_> = device
            .port_numbers()
            .ok()?
            .iter()
            .map(u8::to_string)
            .collect();
        Some(Found {
            bus: device.bus_number().into(),
            port: port.join("."),
            mbps: match device.speed() {
                Speed::Low | Speed::Full => 12,
                Speed::High => 480,
                Speed::Super => 5000,
                Speed::SuperPlus => 10000,
                _ => 0,
            },
            twglass,
            device,
        })
    };
    let mut found: Vec<Found> = all.iter().filter_map(one).collect();
    found.sort_by(|a, b| (a.bus, &a.port).cmp(&(b.bus, &b.port)));
    found
}

fn interface(device: &Device<GlobalContext>, is: impl Fn((u8, u8, u8)) -> bool) -> Option<u8> {
    let config = device.active_config_descriptor().ok()?;
    let mut all = config.interfaces().flat_map(|i| i.descriptors());
    all.find(|a| is((a.class_code(), a.sub_class_code(), a.protocol_code())))
        .map(|a| a.interface_number())
}

/// Nama dan identitas goggles ini. Nomor seri USB-nya sama di semua goggles, jadi yang dipakai ekor nama produknya.
/// Yang keluar dari sini hanya ringkasannya, supaya nomor serinya tidak tersimpan di profil.
pub fn identity(h: &DeviceHandle<GlobalContext>) -> (String, String) {
    let d = h.device().device_descriptor();
    let product = d.and_then(|d| h.read_product_string_ascii(&d));
    split_name(&product.unwrap_or_default())
}

fn split_name(product: &str) -> (String, String) {
    let clean = |s: &str| s.trim_matches(['\0', ' ']).replace('_', " ");
    let (name, tail) = product.split_once('-').unwrap_or((product, ""));
    let sum = tail.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let id = if tail.is_empty() {
        String::new()
    } else {
        format!("dji-{sum:016x}")
    };
    (clean(name), id)
}

pub fn says(what: &str, e: rusb::Error) -> crate::Fail {
    use crate::Fail;
    match e {
        rusb::Error::NoDevice | rusb::Error::NotFound => Fail::new("lepas", format!("{what}: {e}")),
        rusb::Error::Busy => Fail::new("sibuk", format!("{what}: {e}")),
        rusb::Error::Access => Fail::new("izin", format!("{what}: {e}")),
        _ => Fail::new("gagal", format!("{what}: {e}")),
    }
}

/// Endpoint bulk satu antarmuka.
#[derive(Clone, Copy)]
pub struct Ends {
    pub number: u8,
    pub input: u8,
    pub output: u8,
    pub packet: usize,
}

pub fn ends(h: &Handle, number: u8) -> Result<Ends, crate::Fail> {
    let config = h.device().active_config_descriptor();
    let config = config.map_err(|e| says("USB descriptor", e))?;
    let (mut input, mut output) = (None, None);
    for a in config.interfaces().flat_map(|i| i.descriptors()) {
        if a.interface_number() != number || a.setting_number() != 0 {
            continue;
        }
        for e in a.endpoint_descriptors() {
            match (e.transfer_type(), e.direction()) {
                (TransferType::Bulk, Direction::In) => input = Some(e.address()),
                (TransferType::Bulk, Direction::Out) => {
                    output = Some((e.address(), usize::from(e.max_packet_size())))
                }
                _ => {}
            }
        }
    }
    match (input, output) {
        (Some(input), Some((output, packet))) if packet > 0 => Ok(Ends {
            number,
            input,
            output,
            packet,
        }),
        _ => Err(crate::Fail::new(
            "gagal",
            format!("USB interface {number} has no data endpoints"),
        )),
    }
}

/// Antarmuka TWGlass dengan protokol ini.
pub fn twglass(h: &Handle, protocol: u8) -> Result<Ends, crate::Fail> {
    let n = interface(&h.device(), |c| c == (TWGLASS.0, TWGLASS.1, protocol))
        .ok_or_else(|| crate::Fail::new("gagal", "the TWGlass USB interface is missing".into()))?;
    ends(h, n)
}

pub fn claim(h: &Handle, number: u8) -> Result<(), crate::Fail> {
    let _ = h.set_auto_detach_kernel_driver(true); // hanya ada di Linux
    h.claim_interface(number)
        .map_err(|e| says("claim the USB interface", e))
}

/// Pembaca di utasnya sendiri, supaya dekode yang lambat tidak menahan USB atau jaringan.
pub struct Reader {
    incoming: Receiver<Result<Vec<u8>, String>>,
    waiting: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Reader {
    /// `read` mengembalikan None bila belum ada data.
    pub fn new(
        mut read: impl FnMut(&mut [u8]) -> Result<Option<usize>, String> + Send + 'static,
    ) -> Self {
        let (tx, incoming) = mpsc::sync_channel(1024);
        let (waiting, stop) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (count, ended) = (waiting.clone(), stop.clone());
        let thread = thread::spawn(move || {
            crate::urgent();
            let mut buffer = vec![0; 65536];
            while !ended.load(Relaxed) {
                let part = match read(&mut buffer) {
                    Ok(None) => continue,
                    Ok(Some(n)) => Ok(buffer[..n].to_vec()),
                    Err(e) => Err(e),
                };
                let last = part.is_err();
                count.fetch_add(1, Relaxed);
                if tx.send(part).is_err() || last {
                    break;
                }
            }
        });
        Self {
            incoming,
            waiting,
            stop,
            thread: Some(thread),
        }
    }

    /// Batas waktunya sengaja panjang: di macOS ratusan pembacaan yang dibatalkan per detik membuat goggles lepas.
    pub fn usb(h: &Handle, input: u8) -> Self {
        let h = h.clone();
        Self::new(
            move |buffer| match h.read_bulk(input, buffer, Duration::from_millis(250)) {
                Ok(n) => Ok(Some(n)),
                Err(rusb::Error::Timeout) => Ok(None),
                Err(e) => Err(format!("USB read: {e}")),
            },
        )
    }

    pub fn next(&self, wait: Duration) -> Result<Option<Vec<u8>>, crate::Fail> {
        match self.incoming.recv_timeout(wait) {
            Ok(part) => {
                self.waiting.fetch_sub(1, Relaxed);
                part.map(Some).map_err(|e| crate::Fail::new("putus", e))
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                Err(crate::Fail::new("putus", "the reader stopped".into()))
            }
        }
    }

    /// Banyaknya potongan yang belum diambil.
    pub fn behind(&self) -> usize {
        self.waiting.load(Relaxed)
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        // Antrean yang penuh menahan utasnya, jadi dikosongkan sampai ia berhenti.
        while self.thread.as_ref().is_some_and(|t| !t.is_finished()) {
            let _ = self.incoming.recv_timeout(Duration::from_millis(5));
        }
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn nomor_seri_tidak_keluar() {
        let (name, id) = super::split_name("Goggles_N3 -CONTOH123");
        assert_eq!(name, "Goggles N3");
        assert!(id.starts_with("dji-") && !id.contains("CONTOH"));
        assert_ne!(id, super::split_name("Goggles_N3 -CONTOH124").1);
        assert_eq!(
            super::split_name("Goggles3"),
            ("Goggles3".into(), String::new())
        );
    }
}
