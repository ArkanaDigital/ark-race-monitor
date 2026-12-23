// SPDX-License-Identifier: GPL-2.0-only
// Prioritas utas di macOS. ark-rx tidak punya jendela, dan untuk proses seperti itu macOS menurunkan
// QOS_CLASS_USER_INTERACTIVE menjadi prioritas biasa (31). Di Mac yang sibuk satu gambar lalu bisa menunggu 85 ms.
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <mach/thread_policy.h>
#include <pthread.h>

// Dekoder: di atas program biasa, tepat di bawah utas yang menggambar di layar (46). Di atas 46, tampilan sembilan
// sumber ikut melambat.
void ark_urgent_thread(void) {
  struct sched_param p = {.sched_priority = 45};
  pthread_setschedparam(pthread_self(), SCHED_OTHER, &p);
}

// Dua utas yang mengambil sampel dari USB, milik libusb dan wifi-sdr. Pada laju HDZero dongle hanya sanggup menunggu
// 31 ms. Dengan prioritas biasa, 1,5 % sampelnya hilang dan alirannya mulai ulang 20 kali dalam 32 percobaan sepuluh
// detik. Dengan kelas waktu nyata, seperti utas audio, 0,004 % dan tidak pernah mulai ulang.
void ark_realtime_thread(void) {
  mach_timebase_info_data_t b;
  mach_timebase_info(&b);
  const double ms = 1e6 * b.denom / b.numer;
  // Batas 5 ms: utas audio, yang batasnya lebih ketat, tetap didahulukan.
  thread_time_constraint_policy_data_t p = {0, (uint32_t)(0.5 * ms), (uint32_t)(5 * ms), 1};
  thread_policy_set(pthread_mach_thread_np(pthread_self()), THREAD_TIME_CONSTRAINT_POLICY, (thread_policy_t)&p,
                    THREAD_TIME_CONSTRAINT_POLICY_COUNT);
}
