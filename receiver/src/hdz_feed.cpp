// SPDX-License-Identifier: GPL-2.0-only
// Dibangun dengan -Dkp=kp_hdz: nama dekoder HDZero dipisah dari namespace kp milik Kepyur.
#include "hdz_feed.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstring>

#include "hdz_gain.h"
#include "hdz_watch.h"

namespace ark {

namespace {
uint32_t aspect_code(const char *a) { return !a ? 0 : std::strcmp(a, "16:9") == 0 ? 169 : 43; }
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
  kp::HdzGain gain{kp::HdzGain::kTop};
  kp::HdzLevel level;
  double last_level = 0;
  uint64_t seq = 0;
  uint32_t gen = 0;
  bool any = false;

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

void HdzFeed::begin() {
  _i->drop();
  std::lock_guard<std::mutex> l(_i->m);
  _i->on = true, _i->any = false;
  _i->band = ::hdz::Band::Wide;
  _i->gain = kp::HdzGain(kp::HdzGain::kTop);
  _i->level.restart();
  _i->last_level = 0;
  _i->pictures = 0, _i->aspect = 0;
}

void HdzFeed::end() {
  {
    std::lock_guard<std::mutex> l(_i->m);
    _i->on = false;
  }
  _i->drop();
}

double HdzFeed::bank(const Bank &b) {
  Impl &i = *_i;
  uint64_t missing = 0;
  std::shared_ptr<kp::HdzWatch> w, over;
  {
    std::lock_guard<std::mutex> l(i.m);
    if (!i.on) return -1;
    if (b.stale) return -1;  // sebagian isinya milik bank lama. Bank berikutnya menghitungnya sebagai hilang.
    if (i.any && b.gen == i.gen) missing = b.seq - i.seq - 1;
    i.any = true, i.seq = b.seq, i.gen = b.gen;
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
  // Hanya bank yang diambil pada gain yang sedang dipakai yang boleh menggeser gain itu (langkah chip 0,95 dB).
  if (b.gain_db < 0 || std::fabs(b.gain_db - i.gain.gain()) > 0.96) return -1;
  i.level.add(looked);
  const auto r = i.level.stretch(40e6);
  if (!r) return -1;
  i.last_level = r->rms();
  const double before = i.gain.gain(), now = i.gain.update(r->rms());
  if (now == before) return -1;
  i.level.restart();
  return now;
}

HdzFeed::State HdzFeed::state() const {
  State s;
  {
    std::lock_guard<std::mutex> l(_i->m);
    s.level = _i->last_level, s.gain_db = _i->gain.gain();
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
