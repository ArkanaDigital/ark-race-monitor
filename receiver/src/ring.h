// SPDX-License-Identifier: GPL-2.0-only
// Cincin gambar di memori bersama. Pembantu menulis gambar yang baru selesai didekode, aplikasi membaca yang terbaru
// dan mengunggahnya langsung ke GPU. Penulis tidak pernah menunggu pembaca: gambar yang tidak sempat dibaca tertimpa.
// Tata letak ini dibaca oleh src/shm.rs, ubah keduanya bersamaan.
#pragma once
#include <sys/mman.h>
#include <sys/stat.h>

#include <atomic>
#include <cerrno>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <stdexcept>
#include <string>

namespace ark {

inline double steady_s() {
  return std::chrono::duration<double>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

struct RingHeader {
  uint32_t magic, version, slots, slot_bytes;  // diisi aplikasi
  std::atomic<uint64_t> latest;                // nomor gambar terakhir yang utuh, 0: belum ada
  uint8_t pad[40];
};
static_assert(sizeof(RingHeader) == 64);

struct Picture {
  uint32_t width, height;  // baris yang benar-benar ada di sini: untuk video selang-seling hanya milik satu bidang
  int32_t field;           // 0 bidang bawah, 1 bidang atas, -1 gambar utuh
  uint32_t aspect;         // 43, 169, 0: belum diketahui
  uint32_t tag, unused;    // nomor perintah kanal yang menghasilkan gambar ini
  double t_first, t_last;  // saat baris pertama dan terakhirnya tiba dari USB (jam steady, detik)
  double t_ready;          // saat selesai didekode
};
static_assert(sizeof(Picture) == 48);

struct RingSlot {
  std::atomic<uint64_t> seq;  // ganjil: sedang ditulis. genap: 2 x nomor gambarnya
  Picture picture;
  uint8_t pad[8];
};
static_assert(sizeof(RingSlot) == 64);
static_assert(std::atomic<uint64_t>::is_always_lock_free, "");

class Ring {
 public:
  static constexpr uint32_t kMagic = 0x474b5241, kVersion = 1;  // "ARKG"

  // Memori yang sudah dibuat dan diberi ukuran oleh aplikasi, lewat deskriptor berkas warisan.
  explicit Ring(int fd) {
    struct stat st {};
    if (fstat(fd, &st) != 0) throw std::runtime_error(std::string("memori gambar: ") + std::strerror(errno));
    _bytes = static_cast<size_t>(st.st_size);
    if (_bytes < sizeof(RingHeader)) throw std::runtime_error("memori gambar terlalu kecil");
    _map = mmap(nullptr, _bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (_map == MAP_FAILED) throw std::runtime_error(std::string("memori gambar: ") + std::strerror(errno));
    _h = static_cast<RingHeader *>(_map);
    if (_h->magic != kMagic || _h->version != kVersion || _h->slots < 2 ||
        _bytes < sizeof(RingHeader) + size_t(_h->slots) * (sizeof(RingSlot) + _h->slot_bytes)) {
      munmap(_map, _bytes);
      throw std::runtime_error("memori gambar tidak cocok dengan versi aplikasi");
    }
  }
  ~Ring() { munmap(_map, _bytes); }
  Ring(const Ring &) = delete;
  Ring &operator=(const Ring &) = delete;

  // Satu gambar RGBX. fill(piksel) mengisi width x height x 4 byte. Hasilnya nomor gambar, 0 bila tidak muat.
  template <class Fill>
  uint64_t write(Picture p, Fill &&fill) {
    if (size_t(p.width) * p.height * 4 > _h->slot_bytes) return 0;
    const uint64_t n = ++_n;
    RingSlot *s = slot(n);
    s->seq.store(2 * n - 1, std::memory_order_relaxed);
    std::atomic_thread_fence(std::memory_order_release);
    fill(reinterpret_cast<uint8_t *>(s + 1));
    p.t_ready = steady_s();
    s->picture = p;
    s->seq.store(2 * n, std::memory_order_release);
    _h->latest.store(n, std::memory_order_release);
    return n;
  }

 private:
  RingSlot *slot(uint64_t n) const {
    return reinterpret_cast<RingSlot *>(static_cast<uint8_t *>(_map) + sizeof(RingHeader) +
                                        (n % _h->slots) * (sizeof(RingSlot) + size_t(_h->slot_bytes)));
  }
  void *_map = nullptr;
  size_t _bytes = 0;
  RingHeader *_h = nullptr;
  uint64_t _n = 0;
};

}  // namespace ark
