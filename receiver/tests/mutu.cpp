// SPDX-License-Identifier: GPL-2.0-only
// Mutu gambar dan biaya CPU dekoder analog, dibandingkan dengan gambar asli yang dilihat kamera maya. Dibangun dua
// kali: dengan dekoder penerima ini, dan dengan dekoder PlayRX (-DPLAY_RX). Lihat bench/mutu.sh.
//   mutu VARIAN NTSC|PAL LAJU_MSPS CN_DB BIDANG [GAMBAR.ppm]
#include <time.h>

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <random>

#include "ring.h"
#include "sim.h"
#include "video.h"

namespace {

constexpr int kW = 720;
using Rgbx = std::vector<uint8_t>;  // 4 byte per piksel
struct Field {
  int lower;  // 1: garisnya di baris ganjil gambar utuh
  Rgbx px;
};

double cpu_ms() {
  timespec t{};
  clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t);
  return static_cast<double>(t.tv_sec) * 1e3 + static_cast<double>(t.tv_nsec) / 1e6;
}

float luma(const uint8_t *p) { return .299f * p[0] + .587f * p[1] + .114f * p[2]; }

// Penyatuan bidang yang dikerjakan GPU aplikasi, ditulis ulang baris demi baris dari JOIN di src/video.rs.
Rgbx join(const std::deque<Field> &f, int rows) {
  struct V {
    float c[3];
  };
  const int half = rows / 2, lower = f[0].lower;
  const auto at = [&](int k, int x, int y) {
    x = std::min(std::max(x, 0), kW - 1), y = std::min(std::max(y, 0), half - 1);
    const uint8_t *p = &f[size_t(k)].px[size_t(y * kW + x) * 4];
    return V{{p[0] / 255.f, p[1] / 255.f, p[2] / 255.f}};
  };
  const auto apart = [](const V &a, const V &b) {
    return .3f * std::fabs(a.c[0] - b.c[0]) + .6f * std::fabs(a.c[1] - b.c[1]) + .1f * std::fabs(a.c[2] - b.c[2]);
  };
  Rgbx out(size_t(kW * rows) * 4, 255);
  for (int y = 0; y < rows; y++)
    for (int x = 0; x < kW; x++) {
      uint8_t *to = &out[size_t(y * kW + x) * 4];
      const int row = y / 2;
      if ((y & 1) == lower) {
        std::memcpy(to, &f[0].px[size_t(row * kW + x) * 4], 3);
        continue;
      }
      const int a = row - lower, b = a + 1;
      V up[7], down[7];
      for (int i = 0; i < 7; i++) up[i] = at(0, x + i - 3, a), down[i] = at(0, x + i - 3, b);
      int lean = 0;
      float best = apart(up[2], down[2]) + apart(up[3], down[3]) + apart(up[4], down[4]) - .02f;
      for (int s = -1; s <= 1; s += 2) {
        const float one = apart(up[2 + s], down[2 - s]) + apart(up[3 + s], down[3 - s]) + apart(up[4 + s], down[4 - s]);
        if (one < best) best = one, lean = s;
      }
      for (int c = 0; c < 3; c++) {
        float v = .5f * (up[3 + lean].c[c] + down[3 - lean].c[c]);
        if (f.size() == 4) {
          float moved = 0;
          for (int i = -1; i <= 1; i++) {
            const float self = std::fabs(at(1, x + i, row).c[c] - at(3, x + i, row).c[c]);
            const float near = std::max(std::fabs(up[3 + i].c[c] - at(2, x + i, a).c[c]),
                                        std::fabs(down[3 + i].c[c] - at(2, x + i, b).c[c]));
            moved += std::max(self, near) / 3;
          }
          const float old = at(1, x, row).c[c];
          v = std::min(std::max(v, old - moved), old + moved);
        }
        to[c] = static_cast<uint8_t>(std::lround(std::min(std::max(v, 0.f), 1.f) * 255));
      }
    }
  return out;
}

struct Shot {
  uint64_t n;
  int rows;
  Rgbx px;
};

// Letak gambar dekoder terhadap gambar kamera: x_kamera = ax * x + bx, y_kamera = y + dy.
struct Fit {
  double ax = 1, bx = 0;
  int dy = 0;
};

struct Area {
  const char *name;
  int x0, y0, x1, y1;  // di gambar kamera
};

}  // namespace

int main(int argc, char **argv) {
  if (argc < 6) return 2;
  const std::string variant = argv[1];
  const bool pal = !std::strcmp(argv[2], "PAL");
  const double fs = std::atof(argv[3]) * 1e6, cn = std::atof(argv[4]);
  const int fields = std::atoi(argv[5]);
  const double line_us = pal ? 64 : 1001 / 15.75, front = pal ? 10.5 : 9.4, active = pal ? 52. : 52.6;
  const int height = pal ? 576 : 484;
  const double field_s = line_us * 1e-6 * (pal ? 312.5 : 262.5);
  constexpr double kShift = -2e6;  // R1 dan R3: penala hanya bisa kelipatan 5 MHz

  // Letak jendela gambar tiap dekoder menurut kodenya sendiri. Sisanya dicari di bawah.
#ifdef PLAY_RX
  const double a0 = front, aw = active;
#else
  const double a0 = (pal ? 132. : 122.) / 13.5 - .49, aw = 720 / 13.5 + .77;
#endif
  // x kamera dari x dekoder
  const double ax = aw / active, bx = (a0 - front) / active * kW;
  const auto read_mark = [&](const uint8_t *px, int width) -> long {
    float v[sim::kMarks];
    for (int i = 0; i < sim::kMarks; i++) {
      const int x = static_cast<int>((56 + 32 * i - bx) / ax);
      float sum = 0;
      for (int k = -8; k < 8; k++) sum += luma(px + size_t(40 * width + x + k) * 4);
      v[i] = sum / 16;
    }
    if (v[0] - v[1] < 60) return -1;
    long bits = 0;
    for (int i = 2; i < sim::kMarks; i++) bits = bits << 1 | (v[i] > (v[0] + v[1]) / 2);
    return bits & 0x3FFF;
  };

  const uint64_t about = static_cast<uint64_t>(ark::steady_s() / field_s);
  std::vector<Shot> shots;
  std::deque<Field> last;
  int unread = 0;
  double aside = 0;  // waktu CPU alat ini sendiri di dalam panggilan dekoder
  const auto take = [&](const kp::Frame &f) {
    const long mark = read_mark(f.data, f.width);
    const size_t row = size_t(f.width) * 4;
    Shot s{0, f.height, {}};
#ifdef PLAY_RX
    s.px.assign(f.data, f.data + row * size_t(f.height));
#else
    if (variant == "gpu") {
      Field one{f.field == 0, Rgbx(row * size_t(f.height / 2))};
      for (int y = 0; y < f.height / 2; y++) std::memcpy(&one.px[size_t(y) * row], f.data + size_t(2 * y) * row, row);
      if (!last.empty() && last.front().lower == one.lower) last.clear();
      last.push_front(std::move(one));
      if (last.size() > 4) last.pop_back();
      s.px = join(last, f.height);
    } else {
      s.px.assign(f.data, f.data + row * size_t(f.height));
    }
#endif
    if (mark < 0) {
      unread++;
      return;
    }
    s.n = about - ((about - static_cast<uint64_t>(mark)) & 0x3FFF);  // yang terdekat di bawah, lalu maju bila perlu
    if (about - s.n > 0x2000) s.n += 0x4000;
    shots.push_back(std::move(s));
  };
  const auto sink = [&](const kp::Frame &f) {
    const double t0 = cpu_ms();
    take(f);
    aside += cpu_ms() - t0;
  };
#ifdef PLAY_RX
  kp::set_two_core_decode(false);
  kp::set_repair(false);
  kp::set_adaptive_comb(true);
  const bool all = variant == "playrx";
  kp::set_smooth_lines(all);
  kp::FrontEnd fe(fs, kShift, sink);
  kp::PictureOpts o;
  o.edge_colour = o.still_weave = all;
  fe.set_picture(o);
  fe.set_async_frames(false);
#else
  kp::PictureOpts o;
  o.smooth_lines = variant == "halus";
  kp::FrontEnd fe(fs, kShift, sink, {}, o);
#endif

  const auto signal = sim::analog_signal(pal, 1, fs, kShift);
  std::mt19937 rng(65);
  std::normal_distribution<float> nd(0, 1);
  std::vector<float> hiss(1 << 20);
  for (float &v : hiss) v = nd(rng);
  constexpr float kLevel = 500;
  const float sigma = kLevel / std::sqrt(2.f) * static_cast<float>(std::pow(10, -cn / 20) * std::sqrt(fs / 20e6));
  const float pull = static_cast<float>(1 - std::exp(-2 * M_PI * 28e3 / fs));  // penyaring DC di chip
  float dc[2] = {};
  const size_t n = static_cast<size_t>(field_s * fs);
  std::vector<float> iq(2 * n), demod;
  std::vector<double> cost;
  for (int k = 0; k < fields; k++) {
    std::fill(iq.begin(), iq.end(), 0.f);
    signal->add(iq.data(), n, kLevel);
    size_t at = rng() % (hiss.size() / 2);
    for (size_t i = 0; i < 2 * n; i++) {
      float &d = dc[i & 1];
      d += pull * (iq[i] - d);
      iq[i] = std::round(iq[i] - d + sigma * hiss[at]);
      if (++at == hiss.size()) at = 0;
    }
    aside = 0;
    const double t0 = cpu_ms();
    for (size_t i = 0; i < n; i += 4096) {
      const size_t m = std::min<size_t>(4096, n - i);
      fe.demod(reinterpret_cast<const kp::cf *>(&iq[2 * i]), m, demod);
#ifdef PLAY_RX
      fe.decode(demod.data(), demod.size());
#else
      fe.decode(demod);
#endif
    }
    if (k >= 20) cost.push_back(cpu_ms() - t0 - aside);
  }
  if (shots.size() < 40) {
    std::fprintf(stderr, "hanya %zu gambar terbaca\n", shots.size());
    return 1;
  }
  shots.erase(shots.begin(), shots.begin() + 20);

  // Letak yang tersisa: geser halus terhadap tulisan dan garis yang diam, dinilai pada rata-rata banyak gambar.
  const int rows = shots[0].rows;
  std::vector<float> mean(size_t(kW * rows));
  for (const Shot &s : shots)
    for (size_t i = 0; i < mean.size(); i++) mean[i] += luma(&s.px[4 * i]) / static_cast<float>(shots.size());
  const auto still = sim::analog_picture(pal, 1, 0);
  const auto truth_at = [&](const std::vector<std::array<float, 3>> &p, double x, int y, int c) {
    const int i = static_cast<int>(std::floor(x));
    const float f = static_cast<float>(x - i);
    const auto g = [&](int k) { return p[size_t(y * kW + std::min(std::max(i + k, 0), kW - 1))][size_t(c)]; };
    const float a = g(-1), b = g(0), d = g(1), e = g(2);  // Catmull-Rom
    return 255 * (b + .5f * f * (d - a + f * (2 * a - 5 * b + 4 * d - e + f * (3 * (b - d) + e - a))));
  };
  const auto truth_luma = [&](const std::vector<std::array<float, 3>> &p, double x, int y) {
    return .299f * truth_at(p, x, y, 0) + .587f * truth_at(p, x, y, 1) + .114f * truth_at(p, x, y, 2);
  };
  const Area text{"teks", 60, height - 50, 348, height - 32}, lines{"garis", 384, 318, 476, 394},
      lean{"miring", 504, 318, 700, 394}, box{"gerak", 40, 318, 372, 394}, count{"angka", 200, 174, 500, 234},
      title{"judul", 120, 74, 600, 148};
  const auto each = [&](const Area &a, const Fit &f, auto &&use) {
    for (int y = std::max(a.y0 - f.dy, 0); y < std::min(a.y1 - f.dy, rows); y++)
      for (int x = static_cast<int>(std::ceil((a.x0 - f.bx) / f.ax)); f.ax * x + f.bx < a.x1; x++)
        if (x >= 0 && x < kW) use(x, y);
  };
  Fit fit{ax, bx, 0};
  float gain = 1, black = 0;
  double best = 1e30;
  for (int dy = -4; dy <= 4; dy++)
    for (int step = -40; step <= 40; step++) {
      const Fit f{ax, bx + .1 * step, dy};
      double sa = 0, sb = 0, saa = 0, sab = 0, sbb = 0, m = 0;
      for (const Area &a : {text, title})
        each(a, f, [&](int x, int y) {
          const double d = mean[size_t(y * kW + x)], t = truth_luma(still, f.ax * x + f.bx, y + f.dy);
          sa += d, sb += t, saa += d * d, sab += d * t, sbb += t * t, m++;
        });
      const double g = (m * sab - sa * sb) / (m * saa - sa * sa), o = (sb - g * sa) / m;
      const double e = (sbb + g * g * saa + m * o * o - 2 * g * sab - 2 * o * sb + 2 * g * o * sa) / m;
      if (e < best) best = e, fit = f, gain = static_cast<float>(g), black = static_cast<float>(o);
    }

  // Kesalahan rms terhadap gambar kamera pada bidang yang sama, dalam skala 0..255.
  const Area all_areas[] = {text, title, lines, lean, box, count};
  double wrong[6] = {}, points[6] = {}, flicker = 0, flickers = 0, colour = 0, colours = 0;
  const size_t used = std::min<size_t>(shots.size(), 60);
  const Shot *before = nullptr;
  for (size_t k = 0; k < used; k++) {
    const Shot &s = shots[k];
    const auto truth = sim::analog_picture(pal, 1, s.n);
    for (size_t a = 0; a < 6; a++)
      each(all_areas[a], fit, [&](int x, int y) {
        const float d = gain * luma(&s.px[size_t(y * kW + x) * 4]) + black;
        const float e = d - truth_luma(truth, fit.ax * x + fit.bx, y + fit.dy);
        wrong[a] += e * e, points[a]++;
      });
    if (before)
      for (const Area &a : {text, title, lines, lean})
        each(a, fit, [&](int x, int y) {
          const size_t i = size_t(y * kW + x) * 4;
          flicker += std::fabs(luma(&s.px[i]) - luma(&before->px[i])), flickers++;
        });
    before = &s;
    for (int bar = 0; bar < 7; bar++)
      each({"warna", bar * 90 + 20, 268, bar * 90 + 70, 300}, fit, [&](int x, int y) {
        for (int c = 0; c < 3; c++) {
          const float d = gain * s.px[size_t(y * kW + x) * 4 + size_t(c)] + black;
          const float e = d - truth_at(truth, fit.ax * x + fit.bx, y + fit.dy, c);
          colour += e * e, colours++;
        }
      });
  }
  std::sort(cost.begin(), cost.end());
  double sum = 0;
  for (const double c : cost) sum += c;
  std::printf("%s,%s,%s,%s,%zu,%d,%.3f,%.3f", variant.c_str(), argv[2], argv[3], argv[4], shots.size(), unread,
              sum / static_cast<double>(cost.size()), cost[cost.size() * 95 / 100]);
  for (size_t a = 0; a < 6; a++) std::printf(",%.1f", std::sqrt(wrong[a] / points[a]));
  std::printf(",%.1f,%.1f\n", std::sqrt(colour / colours), flicker / flickers);
  std::fprintf(stderr, "%s: geser %.1f px, %d baris, gain %.3f, hitam %.1f\n", variant.c_str(), fit.bx - bx, fit.dy, gain, black);

  if (argc > 6) {
    const Shot &s = shots[used - 1];
    FILE *f = std::fopen(argv[6], "wb");
    if (!f) return 3;
    std::fprintf(f, "P6 %d %d 255\n", kW, s.rows);
    for (int i = 0; i < kW * s.rows; i++) std::fwrite(&s.px[size_t(i) * 4], 1, 3, f);
    std::fclose(f);
  }
}
