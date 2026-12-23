// SPDX-License-Identifier: GPL-2.0-only
#include "adapters.h"

#include <libusb.h>

#include "session.h"
#include "usbmode.h"

namespace ark {

namespace {
const char *name_of(uint16_t vid, uint16_t pid) {
  if (vid == 0x2357 && pid == 0x0138) return "TP-Link Archer T3U Plus";
  if (vid == 0x2357 && pid == 0x012d) return "TP-Link Archer T3U";
  if (vid == 0x2357 && pid == 0x0115) return "TP-Link Archer T4U";
  return "RTL8812BU";
}
int mbps_of(int speed) {
  switch (speed) {
    case LIBUSB_SPEED_FULL: return 12;
    case LIBUSB_SPEED_HIGH: return 480;
    case LIBUSB_SPEED_SUPER: return 5000;
    case LIBUSB_SPEED_SUPER_PLUS: return 10000;
  }
  return 0;
}
}  // namespace

std::vector<Adapter> list_adapters() {
  static libusb_context *ctx = [] {
    libusb_context *c = nullptr;
    return libusb_init(&c) == 0 ? c : nullptr;
  }();
  std::vector<Adapter> out;
  if (!ctx) return out;
  libusb_device **list = nullptr;
  const ssize_t n = libusb_get_device_list(ctx, &list);
  for (ssize_t i = 0; i < n; i++) {
    libusb_device_descriptor d{};
    if (libusb_get_device_descriptor(list[i], &d) != 0) continue;
    if (wsdr::realtek_pid(d.idVendor, d.idProduct) != wsdr::kPid8812bu) continue;
    uint8_t ports[8];
    const int np = libusb_get_port_numbers(list[i], ports, sizeof ports);
    if (np <= 0) continue;  // tanpa jalur port, dongle ini tidak bisa ditunjuk dengan pasti
    Adapter a;
    a.bus = libusb_get_bus_number(list[i]);
    for (int k = 0; k < np; k++) a.port += (k ? "." : "") + std::to_string(ports[k]);
    a.vid = d.idVendor, a.pid = d.idProduct, a.name = name_of(a.vid, a.pid);
    a.mbps = mbps_of(libusb_get_device_speed(list[i]));
    // Perangkat USB 3 hanya menyebut dirinya 3.0 selama benar-benar berjalan di SuperSpeed.
    if (a.mbps == 0) a.mbps = d.bcdUSB >= 0x0300 ? 5000 : 480;
    out.push_back(std::move(a));
  }
  if (list) libusb_free_device_list(list, 1);
  return out;
}

std::string request_usb3(const Adapter &a, bool force) {
  std::string detail;
  const wsdr::Usb3Switch r = wsdr::request_usb3(wsdr::kPid8812bu, a.bus, a.port, &detail, force);
  if (r == wsdr::Usb3Switch::Requested) return "";
  return detail.empty() ? wsdr::usb3_switch_name(r) : detail;
}

}  // namespace ark
