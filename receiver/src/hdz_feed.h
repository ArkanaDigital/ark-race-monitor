// SPDX-License-Identifier: GPL-2.0-only
// Dekoder HDZero (fpvDROID, native/dsp/hdz) di belakang antarmuka netral. Header Kepyur dan fpvDROID memakai nama
// berkas yang sama, jadi hanya hdz_feed.cpp yang boleh melihat header fpvDROID.
#pragma once
#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <vector>

#include "ring.h"

namespace ark {

class HdzFeed {
 public:
  // Satu gambar selesai: tulis ke cincin. overlay: OSD seukuran gambar (piksel 0 bening), atau null.
  using Sink = std::function<void(const Picture &, const uint8_t *rgbx, const uint8_t *overlay)>;
  struct Bank {
    const std::vector<uint8_t> &words;  // kata 64 bit wifi-sdr, 40 MS/s
    uint64_t seq;
    uint32_t gen;
    double shift_hz, gain_db;  // gain_db -100: tidak diketahui
    double t;                  // saat tiba, detik
    bool stale;
  };
  struct State {
    bool locked = false;       // pewaktuannya terkunci. Belum berarti ada gambar.
    bool picture = false;      // gambar digital yang sah sedang datang
    bool quiet = false;        // tidak ada simbol HDZero di kanal ini
    bool strong = false;       // sudah di gain terendah dan masih terlalu kuat: gambarnya rusak
    uint64_t pictures = 0;     // gambar selesai sejak begin()
    std::string mode;          // "HDZero 720p60"
    std::string unsupported;   // mode VTX yang tidak didukung dekoder
    double fps = 0, snr_db = 0, load = 0, level = 0, gain_db = 0;
    uint64_t lost = 0;  // yang tertinggal di antrean dekodernya
  };

  explicit HdzFeed(Sink sink);
  ~HdzFeed();
  // Font OSD goggles HDZero (BMP 24 bit). Tanpa font, OSD tidak digambar.
  bool load_font(const std::string &bmp);

  void begin();  // kanal baru: dekoder baru mulai dari bank berikutnya
  void end();
  // Utas DSP radio. Hasilnya gain baru (dB), bila harus berubah.
  std::optional<double> bank(const Bank &b);
  double start_gain() const;
  // Pusat dongle yang pas untuk kanal hz (Hz) dan pita yang terlihat. 0: yang terdekat.
  double centre(double hz) const;
  State state() const;

 private:
  struct Impl;
  std::unique_ptr<Impl> _i;
};

}  // namespace ark
