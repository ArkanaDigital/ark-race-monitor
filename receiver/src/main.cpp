// SPDX-License-Identifier: GPL-2.0-only
// ark-rx: satu proses untuk satu dongle. Aplikasi menjalankan satu per sumber, jadi satu dongle yang bermasalah tidak
// ikut menghentikan sumber lain.
//
//   ark-rx jalan --bus N --port 2.2 --gambar FD [--laju 20|40] [--font BTFL.bmp] [--usb3 coba|paksa|jangan]
//   ark-rx pantau     daftar dongle terpasang, satu baris JSON setiap kali berubah
//
// Perintah "jalan" lewat stdin, satu per baris. NOMOR dipilih aplikasi dan ikut di setiap gambar:
//   analog MHZ NOMOR | hdzero MHZ NOMOR | pindai analog NOMOR | pindai rendah NOMOR | pindai hdzero NOMOR | diam NOMOR
// stdin ditutup: selesai. stdout: "f NOMOR_GAMBAR" untuk setiap gambar baru di cincin, dan status JSON lima kali
// sedetik. stderr: catatan.
#include <fcntl.h>
#include <poll.h>
#include <sys/file.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <cerrno>
#include <cmath>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <mutex>
#include <optional>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

#include "adapters.h"
#include "hdz_feed.h"
#include "radio.h"
#include "receiver.h"
#include "ring.h"

using namespace ark;

namespace {

std::atomic<bool> g_stop{false};
// Kanal pemancar HDZero: Raceband, Low Band, lalu E1, F1, F2 dan F4.
constexpr double kHdzero[] = {5658, 5695, 5732, 5769, 5806, 5843, 5880, 5917, 5362, 5399,
                              5436, 5473, 5510, 5547, 5584, 5621, 5705, 5740, 5760, 5800};
constexpr int kSteps = std::size(kHdzero);

enum Exit { kOk = 0, kUsage = 2, kMissing = 3, kBusy = 4, kPermission = 5, kLost = 6, kFailed = 7, kUsb2 = 8 };

void say(const std::string &line) {
  static std::mutex m;
  std::lock_guard<std::mutex> l(m);
  size_t at = 0;
  while (at < line.size()) {
    const ssize_t n = ::write(STDOUT_FILENO, line.data() + at, line.size() - at);
    if (n > 0) at += static_cast<size_t>(n);
    else if (n < 0 && errno == EINTR) continue;
    else {
      g_stop = true;  // aplikasinya sudah tidak ada
      return;
    }
  }
}

std::string quote(const std::string &s) {
  std::string o = "\"";
  for (const char c : s) {
    if (c == '"' || c == '\\') o += '\\', o += c;
    else if (static_cast<unsigned char>(c) < 0x20) o += ' ';
    else o += c;
  }
  return o + "\"";
}

// JSON tidak mengenal nan dan inf, dan satu angka saja membuat seluruh status tidak terbaca aplikasi.
std::string finite(std::string s) {
  for (const std::string bad : {":-nan", ":nan", ":-inf", ":inf"})
    for (size_t at; (at = s.find(bad)) != std::string::npos;) s.replace(at, bad.size(), ":0");
  return s;
}

// Baris lengkap dari stdin, tanpa pernah menahan utas utama.
class Commands {
 public:
  // false: stdin ditutup
  bool wait(int ms, std::vector<std::string> &lines) {
    pollfd p{STDIN_FILENO, POLLIN, 0};
    if (::poll(&p, 1, ms) <= 0) return true;
    char b[512];
    const ssize_t n = ::read(STDIN_FILENO, b, sizeof b);
    if (n == 0) return false;
    if (n < 0) return errno == EINTR || errno == EAGAIN;
    _rest.append(b, static_cast<size_t>(n));
    for (size_t e; (e = _rest.find('\n')) != std::string::npos; _rest.erase(0, e + 1)) lines.push_back(_rest.substr(0, e));
    if (_rest.size() > 4096) _rest.clear();
    return true;
  }

 private:
  std::string _rest;
};

int fatal(Exit code, const std::string &why, const std::string &detail) {
  say("{\"fatal\":" + quote(why) + ",\"detail\":" + quote(detail) + "}\n");
  std::fprintf(stderr, "ark-rx: %s: %s\n", why.c_str(), detail.c_str());
  return code;
}

std::optional<Adapter> find(int bus, const std::string &port) {
  for (const Adapter &a : list_adapters())
    if (a.at(bus, port)) return a;
  return std::nullopt;
}

// Di direktori milik pengguna ini, supaya pengguna lain di komputer yang sama tidak bisa menahan gilirannya.
std::string turn_file() {
  std::string dir = "/tmp/";
#ifdef __APPLE__
  char own[1024];
  if (::confstr(_CS_DARWIN_USER_TEMP_DIR, own, sizeof own) > 0) dir = own;
#else
  if (const char *own = std::getenv("XDG_RUNTIME_DIR")) dir = std::string(own) + "/";
#endif
  return dir + "ark-rx-usb3.lock";
}

// Dongle yang baru dicolok sering muncul di USB 2. Setelah diminta pindah, ia lepas lalu muncul lagi di jalur USB 3.
// Hanya satu proses yang memindahkan pada satu waktu, supaya dongle yang baru muncul tidak tertukar dengan yang lain.
Adapter raise_usb3(Adapter a, bool force) {
  const int lock = ::open(turn_file().c_str(), O_CREAT | O_RDWR | O_CLOEXEC | O_NOFOLLOW, 0600);
  // Bila banyak dongle dicolok bersamaan, gilirannya bisa lama. Aplikasi tetap diberi kabar supaya tidak mengira macet.
  while (lock >= 0 && ::flock(lock, LOCK_EX | LOCK_NB) != 0 && !g_stop) {
    say("{\"stage\":\"antre\"}\n");
    std::this_thread::sleep_for(std::chrono::milliseconds(500));
  }
  say("{\"stage\":\"usb3\"}\n");
  const std::vector<Adapter> before = list_adapters();
  const std::string refused = request_usb3(a, force);
  if (refused.empty()) {
    const double t0 = steady_s();
    std::optional<Adapter> back;
    while (!back && steady_s() - t0 < 8 && !g_stop) {
      std::this_thread::sleep_for(std::chrono::milliseconds(100));
      if (steady_s() - t0 < 0.5) continue;  // beri waktu untuk lepas dulu
      for (const Adapter &n : list_adapters()) {
        const bool known = std::any_of(before.begin(), before.end(), [&](const Adapter &b) { return b == n; });
        const bool moved = !known && n.mbps >= 5000 && n.vid == a.vid && n.pid == a.pid;
        if (moved || (n.at(a.bus, a.port) && steady_s() - t0 > 5)) back = n;
      }
    }
    if (back) {
      std::fprintf(stderr, "ark-rx: USB %d-%s menjadi %d-%s (%d Mbps)\n", a.bus, a.port.c_str(), back->bus,
                   back->port.c_str(), back->mbps);
      a = *back;
    }
  } else {
    std::fprintf(stderr, "ark-rx: tetap di USB 2: %s\n", refused.c_str());
  }
  if (lock >= 0) ::close(lock);
  return a;
}

struct Found {
  double mhz;
  HdzFeed::State state;
};

class Station {
 public:
  Station(int fd, int rate_sel, const std::string &font)
      : _ring(fd), _hdz([this](const Picture &p, const uint8_t *px, const uint8_t *over) { hdz_picture(p, px, over); }),
        _radio([this](const kp::Frame &f) { analog_picture(f); }) {
    if (!font.empty() && !_hdz.load_font(font)) std::fprintf(stderr, "ark-rx: font OSD tidak terbaca: %s\n", font.c_str());
    _radio.set_diversity(kp::Diversity::One);
    _radio.set_gain(kp::Radio::kGainAuto);
    _radio.set_watch_rate(rate_sel);
    _radio.set_strips(false);
    _radio.set_stabilize(false);
    _radio.set_blind_spot_repair(true);
  }
  ~Station() {
    _radio.close();  // utas radionya berhenti sebelum dekoder HDZero dilepas
    _hdz.end();
  }

  void open(const Adapter &a) {
    _adapter = a;
    _radio.choose(a.bus, a.port);
    _radio.open(-1);
  }

  // false: perintah tidak dikenal
  bool command(const std::string &line) {
    std::istringstream in(line);
    std::string verb, what;
    double mhz = 0;
    uint32_t tag = 0;
    in >> verb;
    if (verb == "analog" || verb == "hdzero") in >> mhz;
    else if (verb == "pindai") in >> what;
    else if (verb != "diam") return false;
    in >> tag;
    if (!in || (verb != "pindai" && verb != "diam" && !(mhz >= 5000 && mhz <= 6000))) return false;
    if (verb == "pindai" && what != "analog" && what != "rendah" && what != "hdzero") return false;

    const bool hdz = verb == "hdzero" || what == "hdzero";
    {
      std::lock_guard<std::mutex> l(_m);
      _job = verb == "pindai" ? "pindai-" + what : verb;
      _tag = tag, _since = steady_s(), _show = verb == "analog" || verb == "hdzero";
      _mhz = mhz;
    }
    _scan_step = -1;
    if (!hdz) _hdz.end();
    if (verb == "analog") _radio.watch(mhz * 1e6);
    else if (verb == "hdzero") tune_hdz(mhz);
    else if (what == "hdzero") _found.clear(), next_hdz_step();
    else if (verb == "pindai") _radio.idle(), _radio.survey(what == "rendah");  // idle: putaran dihitung dari nol lagi
    else _radio.idle();
    return true;
  }

  // Pindai HDZero: hasil hanya diterima setelah gambar digital yang sah benar-benar terdekode.
  void step() {
    if (!stepping()) return;
    const double now = steady_s(), first = _first_bank;
    if (first == 0) {
      if (now - _step_since > 3) next_hdz_step();
      return;
    }
    const HdzFeed::State s = _hdz.state();
    if (s.pictures >= 3 && !s.mode.empty()) {
      _found.push_back({kHdzero[_scan_step], s});
      next_hdz_step();
    } else if (now - first > (s.quiet ? 0 : s.locked || !s.unsupported.empty() ? 0.7 : 0.3)) {  // gambar yang sah datang dalam 0,2 s
      if (!s.unsupported.empty()) _found.push_back({kHdzero[_scan_step], s});
      next_hdz_step();
    }
  }
  bool stepping() const { return _scan_step >= 0 && _scan_step < kSteps; }
  bool dead() const { return _radio.dead(); }

  std::string status() {
    const std::string radio = _radio.status_json();
    std::ostringstream o;
    {
      std::lock_guard<std::mutex> l(_m);
      o << "{\"job\":" << quote(_job) << ",\"tag\":" << _tag << ",\"mhz\":" << _mhz;
    }
    o << ",\"t\":" << std::fixed << steady_s() << std::defaultfloat;
    o << ",\"bus\":" << _adapter.bus << ",\"port\":" << quote(_adapter.port) << ",\"mbps\":" << _adapter.mbps
      << ",\"mac\":" << quote(_radio.mac()) << ",\"pictures\":" << _pictures.load() << ",\"radio\":" << radio;
    const HdzFeed::State s = _hdz.state();
    o << ",\"hdz\":{\"locked\":" << (s.locked ? "true" : "false") << ",\"picture\":" << (s.picture ? "true" : "false")
      << ",\"mode\":" << quote(s.mode) << ",\"unsupported\":" << quote(s.unsupported) << ",\"fps\":" << s.fps
      << ",\"snr\":" << s.snr_db << ",\"load\":" << s.load << ",\"gain\":" << s.gain_db << ",\"level\":" << s.level
      << ",\"strong\":" << (s.strong ? "true" : "false") << ",\"lost\":" << s.lost << "}";
    if (_scan_step >= 0) {
      o << ",\"hdz_scan\":{\"step\":" << std::min(_scan_step, kSteps) << ",\"steps\":" << kSteps << ",\"done\":" << (stepping() ? "false" : "true")
        << ",\"found\":[";
      for (size_t i = 0; i < _found.size(); i++)
        o << (i ? "," : "") << "{\"mhz\":" << _found[i].mhz << ",\"mode\":" << quote(_found[i].state.mode)
          << ",\"unsupported\":" << quote(_found[i].state.unsupported) << ",\"snr\":" << _found[i].state.snr_db << "}";
      o << "]}";
    }
    o << "}\n";
    return finite(o.str());
  }

 private:
  void tune_hdz(double mhz) {
    const unsigned mine = ++_tune;  // bank kanal sebelumnya yang masih di jalan tidak ikut
    const bool watching = !stepping();
    _hdz.begin();
    _first_bank = 0, _step_since = steady_s();
    _radio.raw(mhz * 1e6, _hdz.start_gain(), [this, mine, mhz, watching](const kp::Radio::RawBank &b) {
      if (mine != _tune) return;
      const double t = std::chrono::duration<double>(b.t.time_since_epoch()).count();
      if (_first_bank == 0) _first_bank = t;
      if (const auto db = _hdz.bank({b.data, b.seq, b.gen, b.shift_hz, b.gain_db, t, b.stale})) _radio.raw_gain(*db);
      if (watching) _radio.raw_centre(_hdz.centre(mhz * 1e6));
    });
  }
  void next_hdz_step() {
    const auto beside = [&](const Found &f) { return std::fabs(f.mhz - kHdzero[_scan_step]) < 12; };
    do _scan_step++;  // sinyal yang sudah ditemukan juga terlihat dari kanal tetangganya, misalnya R5 dari F4
    while (stepping() && std::any_of(_found.begin(), _found.end(), beside));
    if (stepping()) {
      {
        std::lock_guard<std::mutex> l(_m);
        _mhz = kHdzero[_scan_step];
      }
      tune_hdz(kHdzero[_scan_step]);
    } else {
      _hdz.end();
      _radio.idle();
    }
  }

  // Gambar dari kanal sebelum perintah terakhir tidak boleh tampil sebagai kanal yang baru.
  bool current(Picture &p) {
    std::lock_guard<std::mutex> l(_m);
    p.tag = _tag;
    return _show && p.t_first >= _since;
  }
  void wrote(uint64_t n) {
    if (!n) return;
    _pictures++;
    say("f " + std::to_string(n) + "\n");
  }

  // Kepyur mengisi gambar 484 atau 576 baris dengan setiap baris bidang ditulis dua kali. Yang dikirim hanya baris
  // bidang itu sendiri. Penempatan kedua bidang dikerjakan GPU, di posisi garis yang benar.
  void analog_picture(const kp::Frame &f) {
    const size_t row = static_cast<size_t>(f.width) * 4;
    const int rows = f.field < 0 ? f.height : f.height / 2;
    Picture p{static_cast<uint32_t>(f.width), static_cast<uint32_t>(rows), f.field, 43, 0, 0, f.times.t_first, f.times.t_last, 0};
    // Sampai lima detik setelah pemancarnya mati, dekoder masih menggambar semut dan menyebutnya terkunci.
    if (f.dropout || !current(p)) return;
    wrote(_ring.write(p, [&](uint8_t *to) {
      const size_t from = f.field < 0 ? row : 2 * row;
      for (int y = 0; y < rows; y++) std::memcpy(to + y * row, f.data + y * from, row);
    }));
  }
  void hdz_picture(Picture p, const uint8_t *px, const uint8_t *over) {
    if (!current(p)) return;
    const size_t n = size_t(p.width) * p.height;
    wrote(_ring.write(p, [&](uint8_t *to) {
      if (!over) {
        std::memcpy(to, px, n * 4);
        return;
      }
      const uint32_t *a = reinterpret_cast<const uint32_t *>(px), *b = reinterpret_cast<const uint32_t *>(over);
      uint32_t *t = reinterpret_cast<uint32_t *>(to);
      for (size_t i = 0; i < n; i++) t[i] = b[i] ? b[i] : a[i];
    }));
  }

  Ring _ring;
  Adapter _adapter;
  std::mutex _m;  // sampai baris kosong berikutnya
  std::string _job = "diam";
  uint32_t _tag = 0;
  double _since = 0, _mhz = 0;
  bool _show = false;

  std::atomic<uint64_t> _pictures{0};
  std::atomic<unsigned> _tune{0};
  std::atomic<double> _first_bank{0};
  int _scan_step = -1;
  double _step_since = 0;
  std::vector<Found> _found;
  HdzFeed _hdz;
  kp::Radio _radio;  // terakhir: utasnya memakai semua yang di atas
};

int watch_adapters() {
  Commands in;
  std::vector<std::string> ignored;
  std::string last;
  while (!g_stop) {
    const std::string now = to_json(list_adapters());
    if (now != last) say(now + "\n"), last = now;
    if (!in.wait(300, ignored)) break;
  }
  return kOk;
}

int run(int argc, char **argv) {
  int bus = -1, fd = -1, rate_sel = 2;
  std::string port, font, usb3 = "coba";
  for (int i = 2; i + 1 < argc; i += 2) {
    const std::string k = argv[i], v = argv[i + 1];
    if (k == "--bus") bus = std::atoi(v.c_str());
    else if (k == "--port") port = v;
    else if (k == "--gambar") fd = std::atoi(v.c_str());
    else if (k == "--laju") rate_sel = v == "40" ? 1 : 2;
    else if (k == "--font") font = v;
    else if (k == "--usb3") usb3 = v;
    else return kUsage;
  }
  if (bus < 0 || port.empty() || fd < 0) return kUsage;

  std::optional<Adapter> a;
  for (const double t0 = steady_s(); !(a = find(bus, port)) && steady_s() - t0 < 2 && !g_stop;)
    std::this_thread::sleep_for(std::chrono::milliseconds(100));
  if (!a) return fatal(kMissing, "hilang", "no dongle on this USB path");
  if (a->mbps < 5000 && usb3 != "jangan") a = raise_usb3(*a, usb3 == "paksa");
  if (a->mbps < 5000) return fatal(kUsb2, "usb2", "USB 2 is too slow for video");

  std::optional<Station> s;
  try {
    s.emplace(fd, rate_sel, font);
    say("{\"stage\":\"buka\",\"bus\":" + std::to_string(a->bus) + ",\"port\":" + quote(a->port) + "}\n");
    s->open(*a);
  } catch (const wsdr::OpenError &e) {
    switch (e.kind) {
      case wsdr::OpenError::NotFound: return fatal(kMissing, "hilang", e.what());
      case wsdr::OpenError::Permission: return fatal(kPermission, "izin", e.what());
      case wsdr::OpenError::Busy: return fatal(kBusy, "sibuk", e.what());
      default: return fatal(kFailed, "gagal", e.what());
    }
  } catch (const std::exception &e) {
    return fatal(kFailed, "gagal", e.what());
  }

  Commands in;
  std::vector<std::string> lines;
  double next = 0;
  while (!g_stop) {
    lines.clear();
    if (!in.wait(s->stepping() ? 20 : 100, lines)) break;
    for (const std::string &l : lines)
      if (!s->command(l)) std::fprintf(stderr, "ark-rx: perintah tidak dikenal: %s\n", l.c_str());
    s->step();
    if (s->dead()) {
      say(s->status());
      const bool gone = !find(a->bus, a->port);
      return fatal(gone ? kLost : kFailed, gone ? "lepas" : "gagal", "the receiver stopped");
    }
    if (const double now = steady_s(); now >= next || !lines.empty()) say(s->status()), next = now + 0.2;
  }
  return kOk;
}

}  // namespace

std::string ark::to_json(const std::vector<Adapter> &list) {
  std::ostringstream o;
  o << "{\"adapters\":[";
  for (size_t i = 0; i < list.size(); i++) {
    char id[16];
    std::snprintf(id, sizeof id, "%04x:%04x", list[i].vid, list[i].pid);
    o << (i ? "," : "") << "{\"bus\":" << list[i].bus << ",\"port\":" << quote(list[i].port) << ",\"id\":\"" << id
      << "\",\"name\":" << quote(list[i].name) << ",\"mbps\":" << list[i].mbps << "}";
  }
  o << "]}";
  return o.str();
}

int main(int argc, char **argv) {
  std::signal(SIGPIPE, SIG_IGN);
  std::signal(SIGINT, [](int) { g_stop = true; });
  std::signal(SIGTERM, [](int) { g_stop = true; });
  const std::string what = argc > 1 ? argv[1] : "";
  int code = kUsage;
  if (what == "pantau") code = watch_adapters();
  else if (what == "jalan") code = run(argc, argv);
  if (code == kUsage)
    std::fprintf(stderr, "ark-rx pantau\nark-rx jalan --bus N --port 2.2 --gambar FD [--laju 20|40] [--font BMP] "
                         "[--usb3 coba|paksa|jangan]\n");
  return code;
}
