// SPDX-License-Identifier: GPL-2.0-only
// Pemancar HDZero maya. Simbolnya dari pemancar uji fpvDROID (native/tools/hdz_tx.h), yang interpolatornya terlalu
// lambat untuk waktu nyata. Perbandingan 27:40, atau 17:40 di pita sempit, berulang tepat setiap 40 sampel, jadi di
// sini cukup 40 set koefisien.
// Dibangun dengan -Dkp=kp_hdz.
#include <cmath>
#include <cstdio>
#include <cstring>

#include "hdz_tx.h"
#include "ring.h"
#include "sim.h"

namespace sim {
namespace {

using cf = std::complex<float>;

class Hdzero final : public Signal {
 public:
  Hdzero(const hdz::Mode &mode, int id, double offset_hz)
      : _tx(options(mode, id)), _step(hdz::msps(mode.band)), _shift(static_cast<uint32_t>(static_cast<int64_t>(std::llround(offset_hz / 40e6 * 4294967296.0)))) {
    const double beta = 5.65, half = kTaps / 2.0;
    const auto bessel0 = [](double x) {
      double s = 1, t = 1;
      for (int k = 1; k < 30; k++) t *= (x / (2 * k)) * (x / (2 * k)), s += t;
      return s;
    };
    for (int p = 0; p < 40; p++) {
      double sum = 0;
      for (int t = 0; t < kTaps; t++) {
        const double u = (t - (kTaps / 2 - 1)) - p / 40.0, r = u / half;
        const double sinc = std::fabs(u) < 1e-12 ? 1 : std::sin(M_PI * u) / (M_PI * u);
        const double w = std::fabs(r) >= 1 ? 0 : bessel0(beta * std::sqrt(1 - r * r)) / bessel0(beta);
        sum += _h[p][2 * t] = static_cast<float>(sinc * w);
      }
      for (int t = 0; t < kTaps; t++) _h[p][2 * t + 1] = _h[p][2 * t] /= static_cast<float>(sum);
    }
    for (int i = 0; i < 4096; i++) _osc[i] = std::polar(1.f, static_cast<float>(2 * M_PI * i / 4096));
  }

  void add(float *iq, size_t pairs, float gain) override {
    for (size_t i = 0; i < pairs; i++) {
      while (_in.size() - _from < kTaps) more();
      const float *x = reinterpret_cast<const float *>(&_in[_from]), *h = _h[_phase];
      float re = 0, im = 0;
      for (int t = 0; t < 2 * kTaps; t += 2) re += x[t] * h[t], im += x[t + 1] * h[t + 1];
      const cf o = _osc[_turn >> 20] * gain;
      _turn += _shift;
      iq[2 * i] += re * o.real() - im * o.imag();
      iq[2 * i + 1] += re * o.imag() + im * o.real();
      _phase += _step;
      if (_phase >= 40) _phase -= 40, _from++;
    }
  }

 private:
  static constexpr int kTaps = 32;

  static kp::hdztx::Options options(const hdz::Mode &mode, int id) {
    kp::hdztx::Options o;
    o.mode = &mode;
    o.status = kp::hdztx::vtx_byte(mode);
    o.osd_char = 'A';
    o.level = 1;
    const uint64_t first = static_cast<uint64_t>(ark::steady_s() * mode.fps());
    o.picture = [&mode, id, first](int f) { return picture(mode, id, first + static_cast<uint64_t>(f)); };
    return o;
  }

  // Satu petak 8 x 8 piksel per titik, karena pemancar uji hanya mengirim rata-rata setiap blok.
  static kp::hdztx::Picture picture(const hdz::Mode &m, int id, uint64_t n) {
    kp::hdztx::Picture p;
    char count[16];
    std::snprintf(count, sizeof count, "%06llu", static_cast<unsigned long long>(n % 1000000));
    const std::string name = "SOURCE " + std::to_string(id);
    const int cols = m.w / 8, cell = cols / (kMarks + 2);
    const auto at = [&](int x, int y) -> kp::hdztx::Ycc {
      if (y >= 3 && y < 3 + cell && x >= cell && x < cell * (kMarks + 1)) return {mark(x / cell - 1, id, n) ? 235.f : 16.f, 0, 0};
      if (in_text(name, x - (cols - 47) / 2, y - m.rows / 5, 1)) return {225, 0, 0};
      if (in_text(count, x - (cols - 71) / 2, y - m.rows * 2 / 5, 2)) return kp::hdztx::ycc(255, 215, 60);
      const int box = static_cast<int>(n % static_cast<uint64_t>(cols - 10));
      if (y >= m.rows * 3 / 4 && y < m.rows * 3 / 4 + 8 && x >= box && x < box + 10) return {235, 0, 0};
      if (y >= m.rows - 6) return kp::hdztx::ycc(x / 8 % 2 ? 200.f : 20.f, x / 16 % 2 ? 190.f : 30.f, x / 32 % 2 ? 210.f : 40.f);
      return kp::hdztx::ycc(24, 34 + 20.f * static_cast<float>(y) / static_cast<float>(m.rows), 60);
    };
    for (int y = 0; y < m.rows; y++)
      for (int x = 0; x < cols; x++) {
        const auto c = at(x, y);
        p.y[y][x] = c.y;
        if (x % 2 == 0) p.cb[y][x / 2] = c.cb, p.cr[y][x / 2] = c.cr;
      }
    return p;
  }

  void more() {
    if (_from > 1 << 16) _in.erase(_in.begin(), _in.begin() + static_cast<long>(_from)), _from = 0;
    _tx.symbol(_in);
  }

  kp::hdztx::Transmitter _tx;
  const int _step;
  const uint32_t _shift;
  float _h[40][2 * kTaps];
  cf _osc[4096];
  std::vector<cf> _in = std::vector<cf>(kTaps / 2 - 1);
  size_t _from = 0;
  int _phase = 0;
  uint32_t _turn = 0;
};

}  // namespace

std::unique_ptr<Signal> hdzero_signal(const std::string &kind, int id, double offset_hz) {
  const hdz::Mode &m = kind == "HDZ1080" ? hdz::k1080p30 : kind == "HDZ540" ? hdz::k540p90crop
                       : kind == "HDZ540S" ? hdz::k540p60 : hdz::k720p60;
  return std::make_unique<Hdzero>(m, id, offset_hz);
}

}  // namespace sim
