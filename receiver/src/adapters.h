// SPDX-License-Identifier: GPL-2.0-only
// Dongle penerima yang terpasang, tanpa membukanya.
#pragma once
#include <cstdint>
#include <string>
#include <vector>

namespace ark {

struct Adapter {
  int bus = -1;       // pengendali USB
  std::string port;   // jalur port fisik, "2.2"
  uint16_t vid = 0, pid = 0;
  std::string name;
  int mbps = 0;  // 480, 5000, 10000, 0: sistem tidak memberi tahu
  bool at(int b, const std::string &p) const { return bus == b && port == p; }
  bool operator==(const Adapter &) const = default;
};

std::vector<Adapter> list_adapters();

// Minta dongle yang masih berjalan di USB 2 pindah ke USB 3. Hasilnya "" bila diminta (dongle lepas sebentar lalu
// muncul lagi, di macOS biasanya dengan jalur lain), selain itu alasannya.
std::string request_usb3(const Adapter &a, bool force);

std::string to_json(const std::vector<Adapter> &list);

}  // namespace ark
