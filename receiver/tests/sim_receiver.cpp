// SPDX-License-Identifier: GPL-2.0-only
// Pengganti wsdr::Receiver dan daftar dongle untuk ark-rx-sim. Semua yang di atasnya (radio, dekoder, cincin gambar)
// sama dengan ark-rx. Bank dikirim sesuai waktu nyata.
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <map>
#include <random>
#include <sstream>
#include <thread>

#include <sys/stat.h>

#include "adapters.h"
#include "receiver.h"
#include "ring.h"
#include "sim.h"
#include "stream88xx.h"

namespace sim {

std::shared_ptr<const Scene> scene() {
  static std::mutex m;
  static std::shared_ptr<const Scene> last = std::make_shared<Scene>();
  static std::string last_text;
  static double next = 0;
  std::lock_guard<std::mutex> l(m);
  if (ark::steady_s() < next) return last;
  next = ark::steady_s() + 0.03;
  const char *path = std::getenv("ARK_SIM");
  std::ifstream f(path ? path : "");
  std::stringstream text;
  text << f.rdbuf();
  if (!f || text.str() == last_text) return last;
  last_text = text.str();
  auto s = std::make_shared<Scene>();
  for (std::string line; std::getline(text, line);) {
    std::istringstream in(line);
    std::string what;
    in >> what;
    if (what == "dongle") {
      Dongle d;
      in >> d.bus >> d.port >> d.mbps >> d.mac >> d.fault;
      s->dongles.push_back(d);
    } else if (what == "vtx") {
      Vtx v;
      in >> v.mhz >> v.kind >> v.id >> v.weaker_db;
      s->vtx.push_back(v);
    }
  }
  return last = s;
}

}  // namespace sim

namespace ark {

std::vector<Adapter> list_adapters() {
  std::vector<Adapter> out;
  for (const sim::Dongle &d : sim::scene()->dongles) out.push_back({d.bus, d.port, 0x2357, 0x0138, "Sim dongle", d.mbps});
  return out;
}
// "pindah:BUS:PORT": dongle lepas sebentar lalu muncul di sana sebagai USB 3, seperti dongle sungguhan di macOS.
std::string request_usb3(const Adapter &a, bool) {
  const auto scene = sim::scene();
  const sim::Dongle *d = scene->at(a.bus, a.port);
  int bus = 0;
  char port[16];
  if (!d || std::sscanf(d->fault.c_str(), "pindah:%d:%15s", &bus, port) != 2) return "simulasi";
  const std::string path = std::getenv("ARK_SIM");
  const auto rewrite = [&](const std::string &instead) {
    {
      std::ifstream in(path);
      std::ofstream out(path + ".pindah");
      for (std::string line; std::getline(in, line);)
        if (line.find(d->mac) == std::string::npos) out << line << '\n';
      out << instead;
    }
    std::rename((path + ".pindah").c_str(), path.c_str());
  };
  rewrite("");
  std::this_thread::sleep_for(std::chrono::milliseconds(700));
  rewrite("dongle " + std::to_string(bus) + " " + port + " 5000 " + d->mac + "\n");
  return "";
}

}  // namespace ark

namespace wsdr {

// Penguatan di bawah 0 dB seperti yang terukur di Archer T3U Plus pada 5765 MHz, untuk setiap dua kode chip mulai 0x50.
// Sengaja ditulis lagi di sini, supaya tabel di penerimanya ikut teruji.
constexpr double kMeasured[] = {0, -3.6, -5.6, -7.4, -9.3, -16.1, -18.9, -20.8, -22.7, -24.8, -26.8, -28.7};

const char *rx_state_name(RxState s) {
  static const char *const names[] = {"closed", "opening", "starting", "streaming", "lost", "error"};
  return names[static_cast<int>(s)];
}
const char *rx_gave_up_name(RxGaveUp g) { return g == RxGaveUp::AdapterLost ? "adapter lost" : "none"; }

Receiver::Receiver(Logger_t log) : _log(std::move(log)) {}
Receiver::~Receiver() { close(); }

void Receiver::set_state(RxState s, const std::string &err, RxGaveUp g) {
  std::lock_guard<std::mutex> l(_m);
  _st.state = s, _st.error = err, _st.gave_up = g;
  if (!err.empty()) _st.last_fault = err;
}

void Receiver::open(uint16_t pid, const RxSettings &initial, int bus, const std::string &port, int) {
  close();
  {
    std::lock_guard<std::mutex> l(_m);
    _st = {};
  }
  const auto scene = sim::scene();
  const sim::Dongle *d = scene->at(bus, port);
  if (!d) throw OpenError(OpenError::NotFound, "adapter not found");
  _oo.bus = bus, _oo.port = port;
  _set = initial;
  _caps = {};
  _caps.pid = pid, _caps.superspeed = d->mbps >= 5000, _caps.chip = "SIM", _caps.mac = d->mac;
  _caps.min_rate_sel = _caps.superspeed ? 1 : 4, _caps.paths = 1, _caps.gain_max = 49.4, _caps.gain_step = 0.95;
  _open = true;
  set_state(RxState::Starting);
}

void Receiver::close() {
  stop();
  _open = false;
}

void Receiver::start(BankSink sink) {
  if (_active) return;
  stop();
  _sink = std::move(sink);
  _active = true;
  _worker = std::thread([this] { worker(); });
}

void Receiver::stop() {
  _active = false;
  if (_worker.joinable()) _worker.join();
}

void Receiver::set(const RxSettings &s) {
  std::lock_guard<std::mutex> l(_m);
  if (s.freq != _set.freq || s.rate_sel != _set.rate_sel || s.agc != _set.agc) _restart = true;
  _set = s;
}

RxSettings Receiver::settings() const {
  std::lock_guard<std::mutex> l(_m);
  return _set;
}

RxStatus Receiver::status() const {
  std::lock_guard<std::mutex> l(_m);
  RxStatus s = _st;
  s.running = _active;
  return s;
}

void Receiver::worker() {
  std::vector<float> noise(1 << 17);
  {
    std::mt19937 rng(static_cast<unsigned>(_oo.bus * 1000 + static_cast<int>(_oo.port.size())));
    std::normal_distribution<float> nd(0, 1);
    for (float &v : noise) v = nd(rng);
  }
  struct Live {
    sim::Vtx vtx;
    std::unique_ptr<sim::Signal> signal;
  };
  std::vector<Live> live;
  const size_t n = Stream8822b::kBankSamples;
  std::vector<float> iq(2 * n);
  float dc[2] = {};
  std::vector<uint64_t> words(n);
  std::vector<int32_t> level(2 * n);
  size_t at = 0;
  RxSettings s;
  BankMeta m;
  bool first = true;
  double due = ark::steady_s();
  while (_active) {
    const auto scene = sim::scene();
    const sim::Dongle *d = scene->at(_oo.bus, _oo.port);
    if (!d || d->mac != _caps.mac) {  // dongle lain di port ini berarti yang ini sudah dicabut
      set_state(RxState::Lost, "simulasi: dongle dicabut", RxGaveUp::AdapterLost);
      _active = false;
      return;
    }
    bool restart;
    {
      std::lock_guard<std::mutex> l(_m);
      restart = _restart || first;
      _restart = false, s = _set;
    }
    if (restart) {
      if (!first) std::this_thread::sleep_for(std::chrono::milliseconds(80));
      first = false;
      live.clear();
      m = {};
      m.gen = ++_gen, m.fs = rate_of(s.rate_sel);
      m.centre_hz = std::lround(s.freq / 5e6) * 5e6, m.shift_hz = s.freq - m.centre_hz;
      due = ark::steady_s();
      std::lock_guard<std::mutex> l(_m);
      _st.state = RxState::Streaming, _st.fs = m.fs, _st.centre_hz = m.centre_hz, _st.gen = m.gen;
    }
    const double bank_s = static_cast<double>(n) / m.fs;
    if (d->fault == "macet") {
      std::this_thread::sleep_for(std::chrono::milliseconds(20));
      due = ark::steady_s();
      continue;
    }
    // Pemancar yang sekarang terlihat dari frekuensi ini
    std::vector<Live> now;
    for (const sim::Vtx &v : scene->vtx) {
      const double off = v.mhz * 1e6 - m.centre_hz;
      const bool hdz = v.kind.rfind("HDZ", 0) == 0;
      if (std::fabs(off) > m.fs / 2 - 4.5e6 || (hdz && m.fs != 40e6)) continue;
      auto old = std::find_if(live.begin(), live.end(), [&](const Live &l) { return l.signal && l.vtx == v; });
      if (old != live.end()) now.push_back(std::move(*old));
      else now.push_back({v, hdz ? sim::hdzero_signal(v.kind, v.id, off) : sim::analog_signal(v.kind == "PAL", v.id, m.fs, off)});
    }
    live = std::move(now);

    std::fill(iq.begin(), iq.end(), 0.f);
    const int igi = igi_for(s.gain_db, false);
    const double gain_db = s.agc ? 15 : igi > 0x50 ? kMeasured[std::min<size_t>((igi - 0x50) / 2, std::size(kMeasured) - 1)]
                                                   : gain_of(igi, false);
    const float gain = static_cast<float>(std::pow(10, (gain_db - 30) / 20));
    for (Live &l : live) l.signal->add(iq.data(), n, 700 * gain * static_cast<float>(std::pow(10, -l.vtx.weaker_db / 20)));
    // Penyaring DC RTL8812BU, satu kutub di 28 kHz menurut pengukuran fpvDROID. Dekoder HDZero mengembalikan efeknya,
    // jadi tanpa penyaring ini pembawa di dekat DC justru rusak.
    // DC-nya diikuti per 8 sampel, cukup rapat untuk 28 kHz dan bisa divektorkan.
    const float pull = static_cast<float>(1 - std::exp(-2 * M_PI * 28e3 * 8 / m.fs)) / 8;
    for (size_t i = 0; i < 2 * n; i += 16) {
      float sum[2] = {};
      for (size_t k = 0; k < 16; k += 2) sum[0] += iq[i + k], sum[1] += iq[i + k + 1];
      dc[0] += pull * (sum[0] - 8 * dc[0]), dc[1] += pull * (sum[1] - 8 * dc[1]);
      for (size_t k = 0; k < 16; k += 2) iq[i + k] -= dc[0], iq[i + k + 1] -= dc[1];
    }
    // Geseran ADC sesudah penyaring itu, seperti yang terukur di Archer T3U Plus
    for (size_t i = 0; i < 2 * n; i += 2) iq[i] += 3.4f, iq[i + 1] += 0.9f;
    // Derau ADC tetap, ditambah derau penerima yang ikut gain
    const float sigma = std::sqrt(2.4f * 2.4f / 2 + 6 * 6 * gain * gain / 2);
    // Pembatas di depan ADC dongle: lurus sampai 750 hitungan, lalu melengkung dan mentok di 920 (kepyur analog_gain.h).
    // Dua gelung sederhana supaya bisa divektorkan: simulatornya tidak boleh lebih berat dari dekodernya.
    const float *hiss = &noise[at];
    for (size_t i = 0; i < 2 * n; i++) {
      const float v = iq[i] + sigma * hiss[i], over = std::max(std::fabs(v) - 750.f, 0.f);
      const float held = std::min(std::fabs(v), 750.f) + 170.f * over / (170.f + over);
      level[i] = static_cast<int32_t>(std::copysign(held, v) + 2048.5f) - 2048;
    }
    for (size_t i = 0; i < n; i++)
      words[i] = static_cast<uint64_t>(level[2 * i] & 0xFFF) | static_cast<uint64_t>(level[2 * i + 1] & 0xFFF) << 12;
    at = (at + 7919) % (noise.size() - 2 * n);
    m.gain_db = s.agc ? -100 : gain_of(igi, false);
    _sink(reinterpret_cast<const uint8_t *>(words.data()), 8 * n, m);
    m.seq++, m.gap = 0;
    {
      std::lock_guard<std::mutex> l(_m);
      _st.banks++;
    }
    due += d->fault == "lambat" ? 2 * bank_s : bank_s;
    const double behind = ark::steady_s() - due;
    if (behind < 0) std::this_thread::sleep_for(std::chrono::duration<double>(-behind));
    else if (behind > 0.05) {  // komputernya terlalu sibuk: dongle sungguhan tidak menunggu
      const uint32_t lost = static_cast<uint32_t>(behind / bank_s);
      m.gap = lost, m.seq += lost, due += lost * bank_s;
      std::lock_guard<std::mutex> l(_m);
      _st.drops += lost;
    }
  }
}

}  // namespace wsdr
