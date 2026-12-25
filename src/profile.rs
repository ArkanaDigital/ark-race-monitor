//! Susunan sumber video yang disimpan di komputer operator. Alamat MAC dongle hanya ada di berkas ini.
use crate::{
    channels,
    lang::{Lang, Text},
    tr,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

pub const SLOTS: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum System {
    #[default]
    Analog,
    Hdzero,
    /// Gambar dari goggles DJI lewat kabel atau jaringan, dengan OSD-nya.
    Goggles,
    /// Gambar kamera saja, tanpa OSD. Hanya dari goggles yang memakai TWGlass.
    GogglesCamera,
}
impl System {
    pub fn goggles(self) -> bool {
        matches!(self, System::Goggles | System::GogglesCamera)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Aspect {
    #[default]
    #[serde(rename = "otomatis")]
    Auto,
    #[serde(rename = "4:3")]
    Standard,
    #[serde(rename = "16:9")]
    Wide,
}

/// Letak fisik di USB: pengendali dan jalur portnya. Tetap sama selama kabelnya tidak dipindah.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Port {
    pub bus: i32,
    /// "port" adalah namanya di keluaran pembantu penerima.
    #[serde(rename = "jalur", alias = "port")]
    pub path: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Receiver {
    /// Alamat dari chip penerima, baru diketahui setelah dongle pernah dibuka.
    pub mac: Option<String>,
    /// Port yang sama punya jalur berbeda saat dongle berjalan di USB 3 dan di USB 2.
    pub usb3: Option<Port>,
    pub usb2: Option<Port>,
}

impl Receiver {
    pub fn at(port: Port, mbps: u32, mac: Option<String>) -> Self {
        let mut r = Self {
            mac,
            ..Self::default()
        };
        r.moved(port, mbps);
        r
    }
    pub fn moved(&mut self, port: Port, mbps: u32) {
        *(if mbps >= 5000 {
            &mut self.usb3
        } else {
            &mut self.usb2
        }) = Some(port);
    }
    pub fn ports(&self) -> impl Iterator<Item = &Port> {
        self.usb3.iter().chain(&self.usb2)
    }
    /// Dongle yang sama. MAC menentukan bila keduanya diketahui, selain itu jalurnya.
    pub fn same<'a>(
        &self,
        mac: Option<&String>,
        ports: impl IntoIterator<Item = &'a Port>,
    ) -> bool {
        match (&self.mac, mac) {
            (Some(a), Some(b)) => a == b,
            _ => ports.into_iter().any(|q| self.ports().any(|p| p == q)),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Slot {
    #[serde(rename = "nama")]
    pub name: String,
    #[serde(rename = "sistem", default)]
    pub system: System,
    #[serde(rename = "kanal")]
    pub channel: String,
    #[serde(rename = "rasio", default)]
    pub aspect: Aspect,
    #[serde(rename = "penerima", default)]
    pub receiver: Option<Receiver>,
}

impl Slot {
    /// Kanalnya, atau "DJI": goggles mengatur kanalnya sendiri.
    pub fn label(&self) -> &str {
        if self.system.goggles() {
            "DJI"
        } else {
            &self.channel
        }
    }
    pub fn mhz(&self) -> u16 {
        channels::mhz(&self.channel).unwrap_or(channels::BANDS[0].2[0])
    }
    pub fn check(&self) -> Result<(), Text> {
        if self.name.trim().is_empty() {
            Err(tr!("Enter a pilot name first.", "Isi nama pilot dulu."))
        } else if channels::mhz(&self.channel).is_none() {
            Err(tr!("Unknown channel.", "Kanal tidak dikenal."))
        } else if self.system == System::Hdzero && !channels::hdzero(&self.channel) {
            Err(tr!(
                "HDZero has channels R1 to R8, L1 to L8, E1, F1, F2 and F4.",
                "Kanal HDZero hanya R1 sampai R8, L1 sampai L8, E1, F1, F2 dan F4."
            ))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Profile {
    #[serde(rename = "versi")]
    version: u32,
    /// Sisi kisi: 2 atau 3.
    #[serde(rename = "kisi")]
    pub side: u8,
    #[serde(rename = "bahasa", default)]
    pub lang: Lang,
    #[serde(rename = "slot")]
    pub slots: Vec<Slot>,
}

impl Default for Profile {
    fn default() -> Self {
        // Raceband 1, 3, 6 dan 8 berjauhan, jadi dipakai empat slot pertama.
        let channels = ["R1", "R3", "R6", "R8", "R2", "R4", "R5", "R7", "L5"];
        let slot = |(i, c): (usize, &&str)| Slot {
            name: format!("Pilot {}", i + 1),
            system: System::Analog,
            channel: c.to_string(),
            aspect: Aspect::Auto,
            receiver: None,
        };
        let slots = channels.iter().enumerate().map(slot).collect();
        Self {
            version: 1,
            side: 2,
            lang: Lang::default(),
            slots,
        }
    }
}

impl Profile {
    /// Bentuk yang selalu bisa dipakai, walau berkasnya diubah dengan tangan.
    fn checked(mut self) -> Result<Self, String> {
        if self.version != 1 || self.slots.len() != SLOTS {
            return Err("isi profil tidak dikenal".into());
        }
        self.side = self.side.clamp(2, 3);
        for (i, s) in self.slots.iter_mut().enumerate() {
            if s.check().is_err() {
                let safe = &Self::default().slots[i];
                s.channel = safe.channel.clone();
                s.system = System::Analog;
                if s.name.trim().is_empty() {
                    s.name = safe.name.clone();
                }
            }
        }
        // Satu dongle hanya boleh punya satu slot. MAC yang sama di jalur yang berbeda adalah dua dongle kembar.
        for i in 1..SLOTS {
            let (before, rest) = self.slots.split_at_mut(i);
            let taken = |r: &Receiver| {
                before.iter().flat_map(|s| &s.receiver).any(|q| {
                    let known = r.ports().count() > 0 && q.ports().count() > 0;
                    let apart = known && !r.ports().any(|p| q.ports().any(|o| o == p));
                    q.same(r.mac.as_ref(), r.ports()) && !apart
                })
            };
            if rest[0].receiver.as_ref().is_some_and(taken) {
                rest[0].receiver = None;
            }
        }
        Ok(self)
    }

    /// Isi berkas yang sudah sah, dan apakah isinya memang sudah sah sejak awal.
    fn read(path: &Path) -> Result<(Self, bool), String> {
        let text = fs::read(path).map_err(|e| e.to_string())?;
        let written: Self = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
        let p = written.clone().checked()?;
        let sound = p == written;
        Ok((p, sound))
    }

    /// Profil terakhir, dan catatan untuk operator bila yang utama tidak bisa dipakai.
    pub fn load(path: &Path) -> (Self, Option<Text>) {
        if !path.exists() && !backup(path).exists() {
            return (Self::default(), None);
        }
        let broken = path.with_extension("rusak.json");
        let why = match Self::read(path) {
            Ok((p, true)) => return (p, None),
            Ok((p, false)) => {
                // Yang ditulis tangan tidak hilang saat profil disimpan lagi.
                let _ = fs::copy(path, &broken);
                let note = tr!(
                    "Some slots in the profile were not valid and were corrected. The original file is kept beside it.",
                    "Beberapa slot di profil tidak sah dan sudah dibetulkan. Berkas aslinya tetap disimpan di sampingnya."
                );
                return (p, Some(note));
            }
            Err(e) => e,
        };
        eprintln!("profil {}: {why}", path.display());
        let _ = fs::rename(path, &broken);
        match Self::read(&backup(path)) {
            Ok((p, _)) => {
                let note = tr!(
                    "The profile was damaged. The previous save is used.",
                    "Profil rusak. Simpanan sebelumnya dipakai."
                );
                (p, Some(note))
            }
            Err(_) => {
                let note = tr!(
                    "The profile was damaged. Starting from the default setup.",
                    "Profil rusak. Mulai dari susunan awal."
                );
                (Self::default(), Some(note))
            }
        }
    }

    /// Berkas lama atau berkas baru yang utuh, tidak pernah setengahnya, juga saat listrik mati.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        let fresh = path.with_extension("baru.json");
        let mut f = fs::File::create(&fresh)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        if Self::read(path).is_ok() {
            fs::copy(path, backup(path))?;
        }
        fs::rename(&fresh, path)?;
        fs::File::open(dir)?.sync_all()
    }
}

fn backup(path: &Path) -> PathBuf {
    path.with_extension("cadangan.json")
}

/// Bahasa yang terakhir dipilih. Hanya membaca, jadi mode demo pun boleh memakainya.
pub fn language() -> Lang {
    let path = path();
    let last = Profile::read(&path).or_else(|_| Profile::read(&backup(&path)));
    last.map(|(p, _)| p.lang).unwrap_or_default()
}

/// Berkas profil, bisa diganti dengan ARK_PROFIL.
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("ARK_PROFIL") {
        return p.into();
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dir = if cfg!(target_os = "macos") {
        "Library/Application Support/Ark Race Monitor"
    } else {
        ".config/ark-race-monitor"
    };
    home.join(dir).join("profil.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ark-profil-{}-{name}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d.join("profil.json")
    }
    fn port(path: &str) -> Port {
        Port {
            bus: 1,
            path: path.into(),
        }
    }

    #[test]
    fn simpan_lalu_baca_kembali_sama() {
        let path = folder("bolak-balik");
        assert_eq!(Profile::load(&path), (Profile::default(), None));
        let mut p = Profile {
            side: 3,
            lang: Lang::Indonesian,
            ..Profile::default()
        };
        p.slots[2].name = "Nova".into();
        p.slots[2].receiver = Some(Receiver::at(port("2.2"), 5000, Some("02:00".into())));
        p.save(&path).unwrap();
        assert_eq!(Profile::load(&path), (p, None));
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn berkas_terpotong_dipulihkan_dari_cadangan() {
        let path = folder("terpotong");
        let mut p = Profile::default();
        p.slots[0].name = "Vector".into();
        p.save(&path).unwrap();
        p.slots[0].name = "Orbit".into();
        p.save(&path).unwrap();
        let text = fs::read(&path).unwrap();
        fs::write(&path, &text[..text.len() / 2]).unwrap();
        let (back, note) = Profile::load(&path);
        assert_eq!(back.slots[0].name, "Vector");
        assert!(note.is_some());
        assert!(path.with_extension("rusak.json").exists());
        // Keduanya rusak: tetap bisa mulai.
        fs::write(&path, "{").unwrap();
        fs::write(backup(&path), "{").unwrap();
        assert_eq!(Profile::load(&path).0, Profile::default());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn isi_yang_melanggar_aturan_dibetulkan() {
        let mut p = Profile::default();
        p.slots[0].receiver = Some(Receiver::at(port("1"), 5000, Some("a".into())));
        p.slots[1].receiver = Some(Receiver {
            mac: Some("a".into()),
            ..Receiver::default()
        });
        p.slots[2].receiver = Some(Receiver::at(port("1"), 5000, None));
        p.slots[5].receiver = Some(Receiver::at(port("2"), 5000, Some("a".into())));
        p.slots[3].channel = "X9".into();
        p.slots[4] = Slot {
            system: System::Hdzero,
            channel: "A1".into(),
            name: " ".into(),
            ..p.slots[4].clone()
        };
        p.slots[6].system = System::Hdzero;
        p.slots[6].channel = "L4".into();
        // Dibaca dari berkas: operator diberi tahu, dan tulisannya sendiri tidak hilang saat disimpan lagi.
        let path = folder("dibetulkan");
        fs::write(&path, serde_json::to_vec(&p).unwrap()).unwrap();
        let written = fs::read(&path).unwrap();
        let (p, note) = Profile::load(&path);
        assert!(note.is_some());
        p.save(&path).unwrap();
        p.save(&path).unwrap();
        assert_eq!(
            fs::read(path.with_extension("rusak.json")).unwrap(),
            written
        );
        assert_eq!(Profile::load(&path), (p.clone(), None));
        assert!(p.slots[0].receiver.is_some());
        assert!(p.slots[1].receiver.is_none(), "MAC yang sama");
        assert!(p.slots[2].receiver.is_none(), "port yang sama");
        assert!(p.slots[5].receiver.is_some(), "kembar di port lain");
        assert_eq!(p.slots[3].channel, "R8");
        assert_eq!(p.slots[6].channel, "L4", "HDZero punya Low Band");
        assert_eq!(
            (p.slots[4].name.as_str(), p.slots[4].check()),
            ("Pilot 5", Ok(()))
        );
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
