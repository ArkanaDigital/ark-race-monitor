//! Tabel kanal FPV 5,8 GHz.
#[rustfmt::skip]
pub const BANDS: [(char, &str, [u16; 8]); 6] = [
    ('R', "Raceband", [5658, 5695, 5732, 5769, 5806, 5843, 5880, 5917]),
    ('A', "Band A",   [5865, 5845, 5825, 5805, 5785, 5765, 5745, 5725]),
    ('B', "Band B",   [5733, 5752, 5771, 5790, 5809, 5828, 5847, 5866]),
    ('E', "Band E",   [5705, 5685, 5665, 5645, 5885, 5905, 5925, 5945]),
    ('F', "Fatshark", [5740, 5760, 5780, 5800, 5820, 5840, 5860, 5880]),
    ('L', "Low Band", [5362, 5399, 5436, 5473, 5510, 5547, 5584, 5621]),
];

/// "R7" → 5880. None bila kanal itu tidak ada.
pub fn mhz(channel: &str) -> Option<u16> {
    let mut c = channel.chars();
    let (band, n) = (c.next()?, c.next()?.to_digit(10)? as usize);
    let row = BANDS.iter().find(|b| b.0 == band)?;
    (c.next().is_none() && (1..=8).contains(&n)).then(|| row.2[n - 1])
}

/// Semua nama untuk satu frekuensi: 5880 → ["R7", "F8"].
pub fn names(mhz: u16) -> Vec<String> {
    let mut all = Vec::new();
    for (band, _, row) in BANDS {
        for (i, _) in row.iter().enumerate().filter(|(_, m)| **m == mhz) {
            all.push(format!("{band}{}", i + 1));
        }
    }
    all
}

/// Kanal yang ada di pemancar HDZero: Raceband, Low Band, E1, F1, F2 dan F4.
pub fn hdzero(channel: &str) -> bool {
    channel.starts_with(['R', 'L']) || ["E1", "F1", "F2", "F4"].contains(&channel)
}

/// Kanal terdekat dari frekuensi hasil pengukuran, paling jauh 5 MHz.
pub fn nearest(measured: f64) -> Option<u16> {
    let gap = |m: &u16| (f64::from(*m) - measured).abs();
    let all = BANDS.iter().flat_map(|b| b.2);
    let best = all.min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
    (gap(&best) <= 5.).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_frekuensi_digabung_dan_nama_salah_ditolak() {
        assert_eq!(mhz("R7"), Some(5880));
        assert_eq!(names(5880), ["R7", "F8"]);
        assert_eq!(names(5658), ["R1"]);
        assert_eq!(nearest(5737.1), Some(5740));
        assert_eq!(nearest(5361.7), Some(5362));
        assert_eq!(nearest(5630.), None);
        for bad in ["", "R", "R0", "R9", "Z1", "R12", "r1"] {
            assert_eq!(mhz(bad), None, "{bad}");
        }
    }

    #[test]
    fn hdzero_punya_dua_puluh_kanal() {
        let all = BANDS
            .iter()
            .flat_map(|b| (1..=8).map(|n| format!("{}{n}", b.0)));
        assert_eq!(all.filter(|c| hdzero(c)).count(), 20);
        assert!(["R1", "L4", "E1", "F4"].into_iter().all(hdzero));
        assert!(!["A1", "B8", "E2", "F3", "F8"].into_iter().any(hdzero));
    }
}
