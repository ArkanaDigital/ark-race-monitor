// SPDX-License-Identifier: GPL-2.0-only
// Dibangun dengan -Dkp=kp_hdz: nama dekoder HDZero dipisah dari namespace kp milik Kepyur.
#include "hdz_feed.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <complex>
#include <cstdio>
#include <cstring>

#include "band.h"
#include "hdz_gain.h"
#include "hdz_watch.h"
#include "receiver.h"
#include "stream88xx.h"

namespace ark {

namespace {
uint32_t aspect_code(const char *a) { return !a ? 0 : std::strcmp(a, "16:9") == 0 ? 169 : 43; }
constexpr int kLooks = 4;            // potongan 3,3 ms tanpa simbol HDZero sebelum kanalnya disebut kosong
constexpr int kMoves = 8;            // penggantian gain paling banyak sebelum itu: letupan Wi-Fi tidak boleh menahan
constexpr double kTooStrong = 600;   // rms. Bersih pada 411 dan rusak pada 810 (fpvDROID, dsp/hdz/README.md "Gain")

// Gain yang lebih pas bila tingkatnya di luar rentang. Aturan fpvDROID (hdz_gain.h), tetapi boleh turun sampai gain
// terendah dongle. down dan up: perubahan terbesar, dB.
std::optional<double> better_gain(double level, double gain, double down, double up) {
  using G = kp::HdzGain;
  if (level >= G::kLow && level <= G::kHigh) return {};
  const double want = std::clamp(20 * std::log10(G::kTarget / std::max(level, 1e-3)), -down, up);
  const double next = std::clamp(gain + want, wsdr::Receiver::gain_min(false), G::kTop);
  if (std::fabs(next - gain) < 0.5) return {};
  return next;
}
}  // namespace

struct HdzFeed::Impl {
  Sink sink;
  kp::HdzWatch::Settings settings;
  std::atomic<uint64_t> pictures{0};
  std::atomic<uint32_t> aspect{0};
  std::vector<uint8_t> overlay;
  uint64_t overlay_seen = 0;
  std::shared_ptr<const kp::PictureLayer> overlay_of;  // dipegang, supaya alamatnya tidak dipakai ulang oleh OSD kanal lain

  mutable std::mutex m;  // watch, gain dan hitungan di bawah ini
  bool on = false;
  std::shared_ptr<kp::HdzWatch> watch;
  ::hdz::Band band = ::hdz::Band::Wide;
  double gain = 0;  // dB, yang tertulis di bank terakhir
  kp::HdzLevel level;
  double last_level = 0;
  uint64_t seq = 0;
  uint32_t gen = 0;
  bool any = false;
  std::vector<std::complex<float>> look;  // sampel kanal baru, sampai simbolnya terlihat
  int looks = 0, moves = 0;
  bool symbols = false;

  // Kanal baru, per 3,3 ms sampel: gain-nya dipasang dulu, lalu simbol HDZero dicari pada gain itu. Dekodernya jadi mulai
  // dengan pita dan gain yang benar, pemancar yang jauh tidak dikira kosong, dan pemindaian tidak menunggu di kanal kosong.
  // Hasilnya gain baru, bila harus berubah.
  std::optional<double> find_symbols(const Bank &b) {
    const bool changing = b.gain_db <= -100;
    if (changing || b.gain_db != gain) look.clear();
    if (changing) return {};
    gain = b.gain_db;
    for (size_t at = 0; at + 8 <= b.words.size(); at += 8) {
      uint64_t w;
      std::memcpy(&w, &b.words[at], 8);
      look.emplace_back(wsdr::la_i(w), wsdr::la_q(w));
    }
    if (look.size() < ::hdz::BandProbe::kPairs) return {};
    double power = 0;
    for (const auto &x : look) power += std::norm(x);
    last_level = std::sqrt(power / double(look.size()));
    // Belum ada gambar yang bisa terganggu, jadi langsung ke gain yang dituju
    const auto next = moves < kMoves ? better_gain(last_level, gain, 100, 100) : std::nullopt;
    if (next) {
      moves++;
    } else {
      const auto shown = ::hdz::band_shown(::hdz::BandProbe::kPairs, [&](size_t i) { return look[i]; });
      if (shown && !watch) band = *shown;
      symbols = shown.has_value(), looks++;
    }
    look.clear();
    return next;
  }

  // Utas dekode milik HdzWatch.
  void on_frame(const kp::Frame &f) {
    if (!f.finished()) return;
    const uint8_t *over = nullptr;
    if (f.layer) {
      const size_t bytes = size_t(f.width) * f.height * 4;
      if (overlay_of != f.layer || overlay.size() != bytes) {
        overlay_of = f.layer, overlay_seen = 0;
        overlay.assign(bytes, 0);
      }
      const size_t row = size_t(f.width) * 4;
      f.layer->changes(overlay_seen, [&](int lo, int hi, const uint8_t *px) {
        std::memcpy(overlay.data() + lo * row, px, (hi - lo) * row);
      });
      over = overlay.data();
    }
    sink(Picture{uint32_t(f.width), uint32_t(f.height), -1, aspect, 0, 0, f.times.t_first, f.times.t_last, 0}, f.data, over);
    pictures++;
  }
  std::shared_ptr<kp::HdzWatch> current() const {
    std::lock_guard<std::mutex> l(m);
    return watch;
  }
  void drop() {  // utasnya berhenti di luar kunci
    std::shared_ptr<kp::HdzWatch> over;
    std::lock_guard<std::mutex> l(m);
    over = std::move(watch);
  }
};

HdzFeed::HdzFeed(Sink sink) : _i(std::make_unique<Impl>()) { _i->sink = std::move(sink); }
HdzFeed::~HdzFeed() { end(); }

bool HdzFeed::load_font(const std::string &bmp) {
  std::FILE *f = std::fopen(bmp.c_str(), "rb");
  if (!f) return false;
  std::vector<uint8_t> b;
  uint8_t chunk[65536];
  for (size_t n; b.size() < (16u << 20) && (n = std::fread(chunk, 1, sizeof chunk, f)) > 0;) b.insert(b.end(), chunk, chunk + n);
  std::fclose(f);
  const auto u32 = [&](size_t at) { return uint32_t(b[at] | b[at + 1] << 8 | b[at + 2] << 16) | uint32_t(b[at + 3]) << 24; };
  if (b.size() < 54 || b[0] != 'B' || b[1] != 'M') return false;
  const size_t at = u32(10);
  const int w = int(u32(18)), h = int(u32(22));
  if (w <= 0 || w > 4096 || h <= 0 || h > 4096 || (b[28] | b[29] << 8) != 24 || u32(30) != 0) return false;
  const size_t stride = (size_t(w) * 3 + 3) / 4 * 4;
  if (at > b.size() || b.size() - at < stride * size_t(h)) return false;
  std::vector<uint32_t> px(size_t(w) * h);
  for (int y = 0; y < h; y++)
    for (int x = 0; x < w; x++) {
      const uint8_t *p = &b[at + stride * size_t(h - 1 - y) + size_t(x) * 3];
      px[size_t(y) * w + x] = 0xff000000u | uint32_t(p[2]) << 16 | uint32_t(p[1]) << 8 | p[0];
    }
  return _i->settings.osd.set_font(px.data(), w, h);
}

double HdzFeed::start_gain() const { return kp::HdzGain::kStart; }

// Dongle hanya bisa ditala pada kelipatan 5 MHz, dan penyaring DC-nya merusak pembawa di sekitar pusatnya sendiri. Pita
// sempit (±7,4 MHz) muat di samping pusat itu, jadi kanal di antara dua kelipatan ditala 8 atau 9 MHz di sampingnya. Pita
// lebar (±11,7 MHz) tidak muat. Di kanal kelipatan 5 MHz pusatnya jatuh di tengah sinyal, yang memang kosong.
double HdzFeed::centre(double hz) const {
  std::lock_guard<std::mutex> l(_i->m);
  const double off = std::remainder(hz, 5e6);
  return _i->band == ::hdz::Band::Narrow && off != 0 ? hz - off + std::copysign(10e6, off) : 0;
}

void HdzFeed::begin() {
  _i->drop();
  std::lock_guard<std::mutex> l(_i->m);
  _i->on = true, _i->any = false;
  _i->band = ::hdz::Band::Wide;
  _i->gain = kp::HdzGain::kStart;
  _i->level.restart();
  _i->last_level = 0;
  _i->look.clear(), _i->looks = _i->moves = 0, _i->symbols = false;
  _i->pictures = 0, _i->aspect = 0;
}

void HdzFeed::end() {
  {
    std::lock_guard<std::mutex> l(_i->m);
    _i->on = false;
  }
  _i->drop();
}

std::optional<double> HdzFeed::bank(const Bank &b) {
  Impl &i = *_i;
  uint64_t missing = 0;
  std::optional<double> first;
  std::shared_ptr<kp::HdzWatch> w, over;
  {
    std::lock_guard<std::mutex> l(i.m);
    if (!i.on) return {};
    if (b.stale) return {};  // sebagian isinya milik bank lama. Bank berikutnya menghitungnya sebagai hilang.
    if (i.any && b.gen == i.gen) missing = b.seq - i.seq - 1;
    i.any = true, i.seq = b.seq, i.gen = b.gen;
    if (missing) i.look.clear();
    if (!i.symbols && i.looks < kLooks) first = i.find_symbols(b);
    if (!i.looks) return first;
    if (!i.watch || i.watch->setup().shift_hz != b.shift_hz || i.watch->setup().band != i.band) {
      over = std::move(i.watch);
      missing = 0;
      i.watch = std::make_shared<kp::HdzWatch>(kp::HdzWatch::Setup{b.shift_hz, kp::Diversity::Off, true, i.band},
                                               i.settings, [&i](const kp::Frame &f) { i.on_frame(f); });
    }
    w = i.watch;
  }
  over.reset();
  const auto looked = w->bank(b.words, b.t, missing, {});
  if (b.seq % 256 == 0)  // rasio jarang berubah dan status() menyalin semuanya
    if (const char *said = w->status().aspect) i.aspect = aspect_code(said);

  std::lock_guard<std::mutex> l(i.m);
  i.band = w->band();
  // Yang dinilai hanya bank dengan gain yang sama. Gain yang didapat bisa beberapa dB dari yang diminta, jadi hitungannya
  // mulai dari yang tertulis di bank.
  const bool changing = b.gain_db <= -100;
  if (changing || b.gain_db != i.gain) i.level.restart();
  if (changing || first) return first;
  i.gain = b.gain_db;
  i.level.add(looked);
  const auto r = i.level.stretch(40e6);
  if (!r) return {};
  i.last_level = r->rms();
  return better_gain(i.last_level, b.gain_db, kp::HdzGain::kDown, kp::HdzGain::kUp);
}

HdzFeed::State HdzFeed::state() const {
  State s;
  {
    std::lock_guard<std::mutex> l(_i->m);
    s.level = _i->last_level, s.gain_db = _i->gain;
    s.quiet = !_i->symbols && _i->looks >= kLooks;
    s.strong = s.gain_db <= wsdr::Receiver::gain_min(false) && s.level > kTooStrong;
  }
  s.pictures = _i->pictures;
  const auto w = _i->current();
  if (!w) return s;
  const auto st = w->status();
  s.locked = st.fe.locked;
  s.picture = st.picture();
  if (st.undecoded) s.unsupported = st.undecoded->name;
  else if (s.locked && s.pictures) s.mode = st.std_name();
  s.fps = st.fps, s.snr_db = st.snr_db[0], s.load = w->load(), s.lost = w->lost();
  return s;
}

}  // namespace ark
