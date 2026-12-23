//! Angka per sumber: waktu setiap tahap dari USB sampai gambarnya diserahkan ke layar.
use std::collections::VecDeque;

/// Sampel terakhir satu tahap, dalam milidetik.
#[derive(Default)]
pub struct Window(VecDeque<f32>);

impl Window {
    const MOST: usize = 600;

    pub fn push(&mut self, ms: f64) {
        if self.0.len() == Self::MOST {
            self.0.pop_front();
        }
        self.0.push_back(ms as f32);
    }

    /// p50, p95 dan p99.
    pub fn percentiles(&self) -> Option<[f32; 3]> {
        percentiles(self.0.iter().copied().collect())
    }
}

pub fn percentiles(mut all: Vec<f32>) -> Option<[f32; 3]> {
    if all.is_empty() {
        return None;
    }
    all.sort_by(f32::total_cmp);
    let at = |q: f64| all[((all.len() as f64 * q).ceil() as usize).clamp(1, all.len()) - 1];
    Some([at(0.5), at(0.95), at(0.99)])
}

/// Urutan kolom di `Stats::all`, dan nama tahapnya dalam dua bahasa.
pub const STAGES: [(&str, &str); 5] = [
    ("Decode", "Dekode"),
    ("Queue", "Antrean"),
    ("Upload", "Unggah"),
    ("Draw", "Gambar"),
    ("Total", "Total"),
];

#[derive(Default)]
pub struct Stats {
    /// Sesuai `STAGES`. Total dihitung sejak baris terakhir gambar tiba dari USB.
    pub stages: [Window; 5],
    /// Jarak antara dua gambar baru yang disajikan.
    pub interval: Window,
    pub shown: u64,
    /// Gambar yang selesai didekode tetapi sudah kedaluwarsa sebelum layar siap.
    pub skipped: u64,
    pub since: Option<f64>,
    last: Option<f64>,
    /// Semua sampel, hanya untuk mode ukur.
    pub all: Option<Vec<[f32; 5]>>,
}

impl Stats {
    /// `at`: gambar selesai didekode, mulai diambil, selesai diunggah, selesai digambar.
    pub fn shown(&mut self, t_last: f64, at: [f64; 4], skipped: u64) {
        let [ready, taken, uploaded, drawn] = at;
        let ms = [
            ready - t_last,
            taken - ready,
            uploaded - taken,
            drawn - uploaded,
            drawn - t_last,
        ]
        .map(|s| s * 1e3);
        for (w, v) in self.stages.iter_mut().zip(ms) {
            w.push(v);
        }
        if let Some(last) = self.last.replace(drawn) {
            self.interval.push((drawn - last) * 1e3);
        }
        self.since.get_or_insert(drawn);
        self.shown += 1;
        self.skipped += skipped;
        if let Some(all) = &mut self.all {
            all.push(ms.map(|v| v as f32));
        }
    }

    /// Gambar baru per detik yang benar-benar disajikan, dari jarak antar gambar terakhir.
    pub fn fps(&self, now: f64) -> Option<f32> {
        if now - self.last? > 1. || self.interval.0.len() < 10 {
            return None;
        }
        let recent = self.interval.0.iter().rev().take(120);
        let (sum, n) = recent.fold((0., 0.), |(s, n), v| (s + v, n + 1.));
        Some(1000. * n / sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persentil_dan_laju_dari_sampel_terakhir() {
        assert_eq!(percentiles(vec![]), None);
        assert_eq!(
            percentiles((1..=100).rev().map(|v| v as f32).collect()),
            Some([50., 95., 99.])
        );
        assert_eq!(percentiles(vec![7.]), Some([7.; 3]));
        let mut s = Stats::default();
        for i in 0..100 {
            let t = f64::from(i) * 0.02;
            s.shown(
                t,
                [t + 0.001, t + 0.004, t + 0.0045, t + 0.005],
                u64::from(i % 50 == 1),
            );
        }
        assert_eq!((s.shown, s.skipped), (100, 2));
        assert!((s.fps(2.).unwrap() - 50.).abs() < 0.1);
        assert_eq!(s.fps(9.), None, "tidak ada gambar baru lagi");
        let total = s.stages[4].percentiles().unwrap();
        assert!((total[0] - 5.).abs() < 0.01, "{total:?}");
    }
}
