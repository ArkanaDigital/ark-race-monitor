// SPDX-License-Identifier: GPL-2.0-only
// Panggung simulasi untuk ark-rx-sim: dongle dan pemancar maya dari berkas teks yang ditunjuk ARK_SIM. Berkas dibaca
// ulang setiap kali berubah, jadi pengujian bisa mencabut dongle atau mematikan pemancar di tengah jalan.
//   dongle BUS PORT MBPS MAC [macet|lambat|pindah:BUS:PORT]
//   vtx MHZ NTSC|PAL|HDZ720|HDZ540|HDZ540S|HDZ1080 NOMOR [REDAMAN_DB]     (S: pita sempit. Negatif: lebih dekat)
#pragma once
#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace sim {

struct Dongle {
  int bus = 0, mbps = 0;
  std::string port, mac, fault;
};
struct Vtx {
  double mhz = 0, weaker_db = 0;
  std::string kind;
  int id = 0;
  bool operator==(const Vtx &) const = default;
};
struct Scene {
  std::vector<Dongle> dongles;
  std::vector<Vtx> vtx;
  const Dongle *at(int bus, const std::string &port) const {
    for (const Dongle &d : dongles)
      if (d.bus == bus && d.port == port) return &d;
    return nullptr;
  }
};
std::shared_ptr<const Scene> scene();

// Sinyal satu pemancar sebagai I/Q beramplitudo rms 1, terpusat di offset_hz dari tengah sampel.
struct Signal {
  virtual ~Signal() = default;
  virtual void add(float *iq, size_t pairs, float gain) = 0;
};
std::unique_ptr<Signal> analog_signal(bool pal, int id, double fs, double offset_hz);
std::unique_ptr<Signal> hdzero_signal(const std::string &kind, int id, double offset_hz);  // 40 MS/s
// Yang dilihat kamera analog maya pada bidang ke-n: 720 x 484 (NTSC) atau 576 (PAL), RGB 0..1, untuk menilai dekoder.
std::vector<std::array<float, 3>> analog_picture(bool pal, int id, uint64_t n);

// Nomor yang bisa dibaca mesin di gambar: 20 petak dari kiri, putih = 1. Petak 0 selalu putih dan petak 1 selalu
// hitam sebagai pembanding, lalu 4 bit nomor sumber dan 14 bit nomor bidang (analog) atau gambar (HDZero).
constexpr int kMarks = 20;
inline bool mark(int i, int id, uint64_t n) {
  if (i < 2) return i == 0;
  if (i < 6) return (id >> (5 - i)) & 1;
  return (n >> (19 - i)) & 1;
}

// Huruf 5 x 7, satu byte per baris, bit 4 paling kiri.
inline std::array<uint8_t, 7> glyph(char c) {
  switch (c) {
    case '0': return {0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E};
    case '1': return {0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E};
    case '2': return {0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F};
    case '3': return {0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E};
    case '4': return {0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02};
    case '5': return {0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E};
    case '6': return {0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E};
    case '7': return {0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08};
    case '8': return {0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E};
    case '9': return {0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C};
    case 'S': return {0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E};
    case 'U': return {0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E};
    case 'C': return {0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E};
    case 'E': return {0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F};
    case 'R': return {0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11};
    case 'O': return {0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E};
    case 'D': return {0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C};
    case 'V': return {0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04};
    case 'I': return {0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E};
    case '.': return {0, 0, 0, 0, 0, 0x0C, 0x0C};
    case ':': return {0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0};
  }
  return {};
}
// Apakah titik (x, y) kena huruf dari tulisan yang mulai di (0, 0) dengan petak sebesar scale.
inline bool in_text(const std::string &s, int x, int y, int scale) {
  if (x < 0 || y < 0 || y >= 7 * scale) return false;
  const size_t i = static_cast<size_t>(x) / static_cast<size_t>(6 * scale);
  const int col = x / scale % 6;
  return i < s.size() && col < 5 && (glyph(s[i])[static_cast<size_t>(y / scale)] >> (4 - col) & 1);
}

}  // namespace sim
