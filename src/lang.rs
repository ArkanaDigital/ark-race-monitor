//! Dua bahasa tampilan, Inggris sebagai bawaan. Kedua tulisannya berdampingan di tempat dipakai, jadi tidak ada berkas
//! terjemahan yang bisa tertinggal.
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

pub const CREDIT: &str = "Powered by Arkana & Throttle Warriors";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "id")]
    Indonesian,
}

static INDONESIAN: AtomicBool = AtomicBool::new(false);

pub fn choose(l: Lang) {
    INDONESIAN.store(l == Lang::Indonesian, Relaxed);
}

pub fn chosen() -> Lang {
    if INDONESIAN.load(Relaxed) {
        Lang::Indonesian
    } else {
        Lang::English
    }
}

/// Tulisan tetap dalam bahasa yang sedang dipakai.
pub fn t<'a>(en: &'a str, id: &'a str) -> &'a str {
    match chosen() {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Tulisan berisi nilai dalam kedua bahasa. Pesan yang disimpan, misalnya sebab kegagalan, ikut berganti saat bahasanya
/// diganti. Dibuat dengan `tr!("{n} of {all} locked", "{n} dari {all} terkunci")`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Text {
    pub en: String,
    pub id: String,
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(t(&self.en, &self.id))
    }
}

#[macro_export]
macro_rules! tr {
    ($en:literal, $id:literal $(,)?) => {
        $crate::lang::Text {
            en: format!($en),
            id: format!($id),
        }
    };
}

#[test]
fn inggris_bawaan_dan_isi_pesan_ada_di_kedua_bahasa() {
    let (n, name) = (3, "Vector");
    let text = tr!("{name} lost {n}", "{name} kehilangan {n}");
    assert_eq!(text.en, "Vector lost 3");
    assert_eq!(text.id, "Vector kehilangan 3");
    assert_eq!(Lang::default(), Lang::English);
    assert_eq!(serde_json::to_string(&Lang::Indonesian).unwrap(), r#""id""#);
}
