// SPDX-License-Identifier: GPL-2.0-only
// Penempatan utas dekoder HDZero. Versi aslinya memilih inti CPU lewat antarmuka Linux dan Android. macOS tidak
// menerima pilihan inti, hanya prioritas.
#include "thread_placement.h"

#ifdef __APPLE__
#include <pthread.h>
extern "C" void ark_urgent_thread(void);
#endif

namespace kp {

void boost_thread(const char *what) {
#ifdef __APPLE__
  pthread_setname_np(what);
  ark_urgent_thread();
#else
  (void)what;
#endif
}

KeepRule::KeepRule(Cores) {}
CoreKeeper::CoreKeeper(const char *what, bool) : _what(what) {}
bool CoreKeeper::look() { return false; }
CorePin::CorePin(bool fast_cores) : _fast_cores(fast_cores), _core(-1) {}
bool CorePin::keep(int) { return false; }

}  // namespace kp
