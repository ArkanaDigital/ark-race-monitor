// Dua build terpisah untuk jalur analog sinkron dari CS16 ke callback RGB.
#include "video.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <ctime>
#include <thread>
#include <vector>

using Wall = std::chrono::steady_clock;

// Cek pengenal sintetis dari analog/src/lib.rs, tanpa mengubah ukuran NTSC.
int field_id(const kp::Frame &frame) {
    if (frame.width != 720 || frame.height < 43) return -1;
    int id = 0;
    for (int bit = 0; bit < 8; ++bit) {
        int delta = 0;
        // Jendela aktif kedua revisi berbeda. Proyeksikan pusat bit
        // menurut waktu di dalam baris, tanpa menyentuh gambar decoder.
        int center = 48 + 32 * bit;
#ifdef PLAY_RX
        const auto t = 122.0 / 13.5 - 0.49 + center * (720.0 / 13.5 + 0.77) / 720.0;
        center = int((t - 9.4) * 720.0 / 52.6 + 0.5);
#endif
        for (int parity : {0, 1}) {
            int contrast = 0;
            for (int i = -8; i < 8; ++i) {
                const auto *p = frame.data + 4 * (center + i + parity * 720) + 1;
                contrast += p[22 * 720 * 4] - p[42 * 720 * 4];
            }
            if (std::abs(contrast) > std::abs(delta)) delta = contrast;
        }
        if (std::abs(delta) < 1280) return -1;
        if (delta > 0) id |= 1 << bit;
    }
    return id;
}

int main(int argc, char **argv) {
    if (argc != 4) return 2;
    const double rate = 20e6;
    // Muat 200 field sekaligus agar disk dan generator tidak ikut terukur.
    std::vector<int16_t> input(2 * 340000 * 200);
    FILE *file = std::fopen(argv[1], "rb");
    if (!file) return 3;
    const auto n = std::fread(input.data(), sizeof(int16_t), input.size(), file);
    if (std::ferror(file) || !std::feof(file) || !n || n % 2) return 4;
    std::fclose(file);
    struct Result { int id, height; double elapsed, cpu; };
    std::vector<Result> rows;
    rows.reserve(210);
    std::array<kp::cf, 4096> iq;
    std::vector<float> demod;
    demod.reserve(iq.size());
#ifdef PLAY_RX
    kp::set_two_core_decode(false);
    const bool detail = std::atoi(argv[3]) != 0;
    kp::set_smooth_lines(detail);
    kp::set_adaptive_comb(true);
    kp::set_repair(false);
#endif
    auto tick = Wall::now();
    auto cpu = std::clock();
    kp::FrontEnd decoder(rate, 0, [&](const kp::Frame &frame) {
        const auto end = Wall::now();
        const auto used = std::clock() - cpu;
        rows.push_back({field_id(frame), frame.height,
                        std::chrono::duration<double, std::milli>(end - tick).count(),
                        used * 1000.0 / CLOCKS_PER_SEC});
        cpu = std::clock();
        tick = Wall::now();
    });
#ifdef PLAY_RX
    kp::PictureOpts options;
    options.edge_colour = options.still_weave = detail;
    decoder.set_picture(options);
    decoder.set_async_frames(false);
#endif
    const auto start = std::chrono::system_clock::time_point(std::chrono::milliseconds(std::atoll(argv[2])));
    if (std::chrono::system_clock::now() >= start) return 5;
    std::this_thread::sleep_until(start);
    cpu = std::clock();
    tick = Wall::now();
    for (size_t offset = 0; offset < n/2; offset += iq.size()) {
        const size_t count = std::min(iq.size(), n/2 - offset);
        for (size_t j = 0; j < count; ++j) {
            const auto *p = &input[2 * (offset + j)];
            iq[j] = kp::cf(p[0] / 16.f, p[1] / 16.f);
        }
        decoder.demod(iq.data(), count, demod);
#ifdef PLAY_RX
        decoder.decode(demod.data(), demod.size());
#else
        decoder.decode(demod, (offset + count - 1) / rate);
#endif
    }
    for (const auto &r : rows)
        std::printf("%d %d %.6f %.6f\n", r.id, r.height, r.elapsed, r.cpu);
    return rows.empty() ? 6 : 0;
}
