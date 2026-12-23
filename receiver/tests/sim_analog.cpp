// SPDX-License-Identifier: GPL-2.0-only
// Kamera dan pemancar analog maya: gambar uji bergerak menjadi komposit NTSC atau PAL selang-seling, lalu FM.
// Angka pewaktuannya mengikuti pembuat sinyal uji PlayRX (tools/gen_testsignal.cpp, GPL-2.0).
#include <cmath>
#include <cstdio>
#include <cstring>

#include "ring.h"
#include "sim.h"

namespace sim {
namespace {

constexpr int kW = 720;

struct Timing {
  double line_us, front_us, active_us, fsc, setup;
  int half_lines, pulses;  // paruh garis per gambar, dan per kelompok pulsa vertikal
  int first, rows;         // paruh garis pertama yang bergambar dalam bidang, dan baris gambar utuh
};
constexpr Timing kNtsc{1001 / 15.75, 9.4, 52.6, 315e6 / 88, 7.5, 1050, 6, 40, 484};
constexpr Timing kPal{64, 10.5, 52.0, 4433618.75, 0, 1250, 5, 44, 576};

struct Rgb {
  float r, g, b;
};

struct Wave {
  static constexpr int kN = 4096;
  float s[kN];
  Wave() {
    for (int i = 0; i < kN; i++) s[i] = static_cast<float>(std::sin(2 * M_PI * (i + 0.5) / kN));
  }
  float sin(uint32_t turn) const { return s[turn >> 20]; }
  float cos(uint32_t turn) const { return s[(turn + 0x40000000u) >> 20]; }
};
const Wave kWave;

float edge(float t) {  // naik mulus selama 0,2 us di sekitar t = 0
  if (t <= -0.1f) return 0;
  if (t >= 0.1f) return 1;
  return 0.5f + 0.5f * std::sin(t * float(M_PI) / 0.2f);
}

class Analog final : public Signal {
 public:
  Analog(bool pal, int id, double fs, double offset_hz)
      : _t(pal ? kPal : kNtsc), _pal(pal), _id(id), _fs(fs), _half_n(_t.line_us * 1e-6 / 2 * fs),
        _sc_step(turns(_t.fsc / fs)), _offset(offset_hz) {
    // Nomor bidang mengikuti jam, jadi dua penerima di kanal yang sama melihat nomor yang sama.
    const double field_s = _t.line_us * 1e-6 * _t.half_lines / 4;
    _first_field = static_cast<uint64_t>(ark::steady_s() / field_s / 2) * 2;
    _base.resize(size_t(_t.rows) * kW);
    for (int y = 0; y < _t.rows; y++)
      for (int x = 0; x < kW; x++) _base[size_t(y) * kW + x] = still(x, y);
  }

  std::vector<std::array<float, 3>> picture(uint64_t n) const {
    std::vector<std::array<float, 3>> all(_base.size());
    for (int y = 0; y < _t.rows; y++)
      for (int x = 0; x < kW; x++) {
        const Rgb a = pixel(std::max(x - 1, 0), y, n), b = pixel(x, y, n), c = pixel(std::min(x + 1, kW - 1), y, n);
        all[size_t(y) * kW + x] = {.25f * (a.r + c.r) + .5f * b.r, .25f * (a.g + c.g) + .5f * b.g, .25f * (a.b + c.b) + .5f * b.b};
      }
    return all;
  }

  void add(float *iq, size_t pairs, float gain) override {
    for (size_t i = 0; i < pairs;) {
      if (_at == _comp.size()) half_line();
      const size_t n = std::min(pairs - i, _comp.size() - _at);
      const float per_ire = static_cast<float>(8e6 / 140 / _fs * 4294967296.0);
      const float mid = static_cast<float>((_offset - 4e6 + 40 * 8e6 / 140) / _fs * 4294967296.0);
      for (size_t k = 0; k < n; k++) {
        _fm += static_cast<uint32_t>(static_cast<int64_t>(mid + per_ire * _comp[_at + k]));
        iq[2 * (i + k)] += gain * kWave.cos(_fm);
        iq[2 * (i + k) + 1] += gain * kWave.sin(_fm);
      }
      i += n, _at += n;
    }
  }

 private:
  static uint32_t turns(double t) { return static_cast<uint32_t>(static_cast<int64_t>(std::llround(t * 4294967296.0))); }

  // Bagian gambar yang diam: batang warna, garis miring dan garis tipis untuk menilai penyatuan bidang, tulisan OSD.
  Rgb still(int x, int y) const {
    char osd[48];
    std::snprintf(osd, sizeof osd, "OSD 16.4V 12:34 SOURCE %d", _id);
    if (in_text(osd, x - 60, y - (_t.rows - 48), 2)) return {1, 1, 1};
    if (in_text("SOURCE " + std::to_string(_id), x - 120, y - 76, 10)) return {0.95f, 0.95f, 0.95f};
    if (y >= 262 && y < 306) {
      static constexpr Rgb kBars[8] = {{.75f, .75f, .75f}, {.75f, .75f, 0}, {0, .75f, .75f}, {0, .75f, 0},
                                       {.75f, 0, .75f},    {.75f, 0, 0},    {0, 0, .75f},    {.05f, .05f, .05f}};
      return kBars[x * 8 / kW];
    }
    if (y >= 316 && y < 396 && x >= 500) return (x + 2 * y) % 48 < 6 ? Rgb{.9f, .9f, .9f} : Rgb{.12f, .14f, .18f};
    if (y >= 316 && y < 396 && x >= 380 && x < 480) return y % 8 < 1 ? Rgb{.9f, .9f, .9f} : Rgb{.12f, .14f, .18f};
    const float g = .12f + .10f * static_cast<float>(y) / static_cast<float>(_t.rows);
    return {g * .8f, g, g * 1.5f};
  }

  Rgb pixel(int x, int y, uint64_t n) const {
    if (y >= 24 && y < 56 && x >= 40 && x < 40 + 32 * kMarks) {
      const float v = mark((x - 40) / 32, _id, n) ? 1.f : 0.f;
      return {v, v, v};
    }
    if (y >= 176 && y < 232) {
      char c[16];
      std::snprintf(c, sizeof c, "%06llu", static_cast<unsigned long long>(n % 1000000));
      if (in_text(c, x - 210, y - 176, 8)) return {1.f, .85f, .2f};
    }
    const int box = static_cast<int>(n * 6 % (kW - 60 - 340));
    if (y >= 320 && y < 392 && x >= 40 + box && x < 100 + box) return {1.f, 1.f, 1.f};
    return _base[size_t(y) * kW + x];
  }

  void render(int y, uint64_t n) {
    const bool moving = (y >= 24 && y < 56) || (y >= 176 && y < 232) || (y >= 316 && y < 396);
    for (int x = 0; x < kW; x++) {
      const Rgb c = moving ? pixel(x, y, n) : _base[size_t(y) * kW + x];
      const float l = .299f * c.r + .587f * c.g + .114f * c.b;
      const float s = static_cast<float>(100 - _t.setup);
      _y[x + 1] = static_cast<float>(_t.setup) + s * l;
      _u[x + 1] = s * .492f * (c.b - l), _v[x + 1] = s * .877f * (c.r - l);
    }
    for (float *a : {_y, _u, _v}) {
      a[0] = a[1], a[kW + 1] = a[kW];
      float before = a[0];
      for (int x = 1; x <= kW; x++) {  // pita kamera: pinggir satu piksel dilembutkan
        const float now = a[x];
        a[x] = .25f * before + .5f * now + .25f * a[x + 1];
        before = now;
      }
    }
  }

  void half_line() {
    const uint64_t h = _h++;
    const uint64_t s0 = static_cast<uint64_t>(std::ceil(static_cast<double>(h) * _half_n));
    const uint64_t s1 = static_cast<uint64_t>(std::ceil(static_cast<double>(h + 1) * _half_n));
    _comp.assign(s1 - s0, 0);
    _at = 0;
    const float dt = static_cast<float>(1e6 / _fs);
    const float t0 = static_cast<float>((static_cast<double>(s0) - static_cast<double>(h) * _half_n) * 1e6 / _fs);
    const float half_us = static_cast<float>(_t.line_us / 2);
    const int in_field = static_cast<int>(h % static_cast<uint64_t>(_t.half_lines / 2));
    const uint64_t field = h / static_cast<uint64_t>(_t.half_lines / 2);
    const int in_frame = static_cast<int>(h % static_cast<uint64_t>(_t.half_lines));
    const auto low = [&](float width) {
      for (size_t i = 0; i < _comp.size(); i++) {
        const float t = t0 + dt * static_cast<float>(i);
        _comp[i] += -40 * (edge(t) - edge(t - width));
        if (t > width + 1) break;
      }
    };
    const uint32_t sc = static_cast<uint32_t>(s0 * _sc_step);  // fase subpembawa mengikuti nomor sampel
    if (in_field < 3 * _t.pulses) {  // sinkron vertikal
      const bool broad = in_field >= _t.pulses && in_field < 2 * _t.pulses;
      low(broad ? half_us - 4.7f : 2.35f);
      _active = false;
      return;
    }
    const bool second = in_frame & 1;
    const float into = second ? half_us : 0;  // paruh kedua melanjutkan garis yang sama
    const bool flip = _pal && (in_frame / 2 + (h / static_cast<uint64_t>(_t.half_lines)) * 625) % 2;
    if (!second) {
      low(4.7f);
      for (size_t i = static_cast<size_t>((5.3f - t0) / dt); i < _comp.size(); i++) {
        const float t = t0 + dt * static_cast<float>(i);
        if (t > 7.8f) break;
        const uint32_t p = sc + static_cast<uint32_t>(i) * _sc_step;
        const float s = kWave.sin(p), c = kWave.cos(p);
        _comp[i] += _pal ? 15.1f * (-s + (flip ? -c : c)) : -20 * s;
      }
      // Baris mana yang dilukis ditentukan letak garis di raster, jadi kedua bidang jatuh di antara satu sama lain.
      const int y = in_field - _t.first;
      _active = y >= 0 && y < _t.rows;
      if (_active) render(y, _first_field + field);
    }
    if (!_active) return;
    const float per = static_cast<float>(kW / _t.active_us);
    const float x0 = (t0 + into - static_cast<float>(_t.front_us)) * per;
    for (size_t i = 0; i < _comp.size(); i++) {
      const float x = x0 + per * dt * static_cast<float>(i);
      if (x < 0) continue;
      if (x >= kW) break;
      const int k = static_cast<int>(x);
      const float f = x - static_cast<float>(k);
      const uint32_t p = sc + static_cast<uint32_t>(i) * _sc_step;
      const float u = _u[k] + f * (_u[k + 1] - _u[k]), v = _v[k] + f * (_v[k + 1] - _v[k]);
      _comp[i] += _y[k] + f * (_y[k + 1] - _y[k]) + u * kWave.sin(p) + (flip ? -v : v) * kWave.cos(p);
    }
  }

  const Timing _t;
  const bool _pal;
  const int _id;
  const double _fs, _half_n;
  const uint32_t _sc_step;
  const double _offset;
  uint64_t _first_field, _h = 0;
  std::vector<Rgb> _base;
  float _y[kW + 2], _u[kW + 2], _v[kW + 2];
  bool _active = false;
  std::vector<float> _comp;
  size_t _at = 0;
  uint32_t _fm = 0;
};

}  // namespace

std::unique_ptr<Signal> analog_signal(bool pal, int id, double fs, double offset_hz) {
  return std::make_unique<Analog>(pal, id, fs, offset_hz);
}
std::vector<std::array<float, 3>> analog_picture(bool pal, int id, uint64_t n) {
  static const Analog kinds[2] = {{false, 1, 20e6, 0}, {true, 1, 20e6, 0}};
  if (id != 1) return Analog(pal, id, 20e6, 0).picture(n);
  return kinds[pal].picture(n);
}

}  // namespace sim
