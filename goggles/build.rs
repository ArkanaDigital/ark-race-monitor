//! Menautkan dekoder H.264 dari FFmpeg yang dibangun bangun.sh.
fn main() {
    let here = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let ffmpeg = std::env::var("ARK_FFMPEG").unwrap_or(format!("{here}/ffmpeg"));
    println!("cargo:rerun-if-env-changed=ARK_FFMPEG");
    println!("cargo:rerun-if-changed=src/dekoder.c");
    assert!(
        std::path::Path::new(&ffmpeg).join("lib/libavcodec.a").is_file(),
        "dekoder belum dibangun. Jalankan goggles/bangun.sh"
    );
    cc::Build::new()
        .file("src/dekoder.c")
        .include(format!("{ffmpeg}/include"))
        .opt_level(3)
        .warnings(true)
        .compile("dekoder");
    println!("cargo:rustc-link-search=native={ffmpeg}/lib");
    println!("cargo:rustc-link-lib=static=avcodec");
    println!("cargo:rustc-link-lib=static=avutil");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-lib=m");
    }
}
