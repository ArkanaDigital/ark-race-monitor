# SPDX-License-Identifier: GPL-2.0-only
# ark-rx (dongle sungguhan) dan ark-rx-sim (dongle maya). Sumber terbukanya disiapkan ambil.sh, lihat README.md.
cmake_minimum_required(VERSION 3.22)
set(CMAKE_OSX_DEPLOYMENT_TARGET "13.3" CACHE STRING "macOS tertua yang didukung")
project(ark_rx C CXX)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()
set(SUMBER "" CACHE PATH "Direktori hasil ambil.sh")
if(NOT EXISTS "${SUMBER}/kepyur/native/radio/radio.h")
  message(FATAL_ERROR "Jalankan ambil.sh, lalu beri -DSUMBER=<direktorinya>")
endif()
find_package(Threads REQUIRED)
# Bagian pustaka yang tidak dipakai (mis. dekoder analog milik fpvDROID) dibuang saat menautkan.
add_compile_options(-ffunction-sections -fdata-sections)
add_link_options($<IF:$<PLATFORM_ID:Darwin>,-Wl$<COMMA>-dead_strip,-Wl$<COMMA>--gc-sections>)

# ---- libusb: di macOS dibangun dari sumber dan ditautkan statis, jadi aplikasinya tidak memerlukan Homebrew ----
if(APPLE)
  set(U ${SUMBER}/libusb)
  add_library(usb STATIC src/priority.c ${U}/libusb/core.c ${U}/libusb/descriptor.c ${U}/libusb/hotplug.c ${U}/libusb/io.c
              ${U}/libusb/strerror.c ${U}/libusb/sync.c ${U}/libusb/os/darwin_usb.c ${U}/libusb/os/events_posix.c
              ${U}/libusb/os/threads_posix.c)
  target_include_directories(usb PUBLIC ${U}/libusb PRIVATE ${U}/Xcode)
  target_compile_options(usb PRIVATE -O2 -w)
  target_link_libraries(usb PUBLIC "-framework IOKit" "-framework CoreFoundation" "-framework Security")
  # devourer mencari libusb lewat pkg-config
  file(WRITE ${CMAKE_BINARY_DIR}/pc/libusb-1.0.pc
       "Name: libusb-1.0\nDescription: libusb dari sumber\nVersion: 1.0.30\nCflags: -I${U}/libusb\nLibs:\n")
  set(ENV{PKG_CONFIG_PATH} ${CMAKE_BINARY_DIR}/pc)
else()
  find_package(PkgConfig REQUIRED)
  pkg_check_modules(USB REQUIRED IMPORTED_TARGET libusb-1.0)
  add_library(usb INTERFACE)
  target_link_libraries(usb INTERFACE PkgConfig::USB)
endif()

# ---- devourer: hanya keluarga chip yang dirujuk wifi-sdr ----
foreach(opt JAGUAR1 8814 JAGUAR2_8821C JAGUAR3_8822E 8733B KESTREL_8852B KESTREL_8852C)
  set(DEVOURER_${opt} OFF CACHE BOOL "" FORCE)
endforeach()
add_subdirectory(${SUMBER}/devourer devourer EXCLUDE_FROM_ALL)
if(APPLE)
  add_dependencies(devourer usb)
endif()
get_target_property(DEVOURER_INCLUDES devourer INTERFACE_INCLUDE_DIRECTORIES)

# ---- wifi-sdr: jalur terima saja. Perekam dan pemancar percobaannya tidak ikut. ----
set(W ${SUMBER}/wifi-sdr/src)
add_library(wsdr STATIC ${W}/rtlreg.cpp ${W}/session.cpp ${W}/la88xx.cpp ${W}/cpu88xx.cpp ${W}/c2h88xx.cpp
            ${W}/stream88xx.cpp ${W}/cpu8822c.cpp ${W}/stream_cu.cpp ${W}/receiver.cpp ${W}/usbmode.cpp)
target_include_directories(wsdr PUBLIC ${W} ${SUMBER}/devourer/examples/common PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/chip)
target_link_libraries(wsdr PUBLIC devourer usb)

# ---- Kepyur versi Studio: radio, pemindaian dan dekoder analog ----
set(K ${SUMBER}/kepyur/native)
include(${K}/dsp/sources.cmake)
add_library(kepyur_dsp STATIC ${KEPYUR_DSP_SOURCES})
target_include_directories(kepyur_dsp PUBLIC ${K}/dsp)
target_compile_options(kepyur_dsp PRIVATE -O3 -ffast-math)
set(KEPYUR_RADIO ${K}/radio/radio.cpp ${K}/radio/watch_analog.cpp ${K}/radio/rules.cpp ${K}/radio/analog_gain.cpp
    ${K}/radio/blind_spot_repair.cpp)

# ---- HDZero dari fpvDROID. Namespace kp diganti nama supaya tidak bertabrakan dengan Kepyur. ----
set(F ${SUMBER}/fpvdroid/native)
file(GLOB HDZ_DSP ${F}/dsp/hdz/*.cpp)
add_library(hdzero STATIC ${HDZ_DSP} ${F}/dsp/log.cpp ${F}/dsp/spectrum.cpp ${F}/radio/hdz_watch.cpp ${F}/radio/osd_draw.cpp
            src/threads.cpp src/hdz_feed.cpp)
target_include_directories(hdzero PUBLIC src PRIVATE ${F}/dsp ${F}/dsp/hdz ${F}/radio ${W}
                           ${SUMBER}/devourer/examples/common ${DEVOURER_INCLUDES})
target_compile_definitions(hdzero PRIVATE kp=kp_hdz)
target_compile_options(hdzero PRIVATE -O3 -ffast-math)
target_link_libraries(hdzero PUBLIC Threads::Threads PRIVATE usb)

# ---- ark-rx dan ark-rx-sim: sama, kecuali dari mana sampelnya datang ----
foreach(t ark-rx ark-rx-sim)
  add_executable(${t} src/main.cpp ${KEPYUR_RADIO})
  target_include_directories(${t} PRIVATE src ${K}/radio)
  target_link_libraries(${t} PRIVATE kepyur_dsp hdzero wsdr Threads::Threads)
  target_compile_options(${t} PRIVATE -O2 -Wall -Wextra)
endforeach()
target_sources(ark-rx PRIVATE src/adapters.cpp)
target_sources(ark-rx-sim PRIVATE tests/sim_receiver.cpp tests/sim_analog.cpp)
target_include_directories(ark-rx-sim PRIVATE tests)
add_library(sim_hdzero STATIC tests/sim_hdzero.cpp)
target_include_directories(sim_hdzero PRIVATE tests src ${F}/tools ${F}/dsp ${F}/dsp/hdz)
target_compile_definitions(sim_hdzero PRIVATE kp=kp_hdz)
target_compile_options(sim_hdzero PRIVATE -O3 -ffast-math)
target_link_libraries(ark-rx-sim PRIVATE sim_hdzero)
set_source_files_properties(tests/sim_analog.cpp tests/sim_receiver.cpp PROPERTIES COMPILE_OPTIONS "-O3;-ffast-math")

# ---- mutu: menilai dekoder analog terhadap gambar kamera maya. Hanya dibangun oleh bench/mutu.sh. ----
add_executable(mutu EXCLUDE_FROM_ALL tests/mutu.cpp tests/sim_analog.cpp)
target_include_directories(mutu PRIVATE src tests)
target_link_libraries(mutu PRIVATE kepyur_dsp)
target_compile_options(mutu PRIVATE -O3 -Wall -Wextra)
set(PLAYRX_KEPYUR "" CACHE PATH "Kepyur dengan patch PlayRX sebagai pembanding")
if(PLAYRX_KEPYUR)
  file(GLOB P ${PLAYRX_KEPYUR}/native/dsp/*.cpp)
  list(FILTER P EXCLUDE REGEX "/(dc_restore|stabilize)\\.cpp$")
  add_executable(mutu-playrx EXCLUDE_FROM_ALL tests/mutu.cpp tests/sim_analog.cpp ${P})
  target_include_directories(mutu-playrx PRIVATE src tests ${PLAYRX_KEPYUR}/native/dsp)
  target_compile_definitions(mutu-playrx PRIVATE PLAY_RX)
  target_compile_options(mutu-playrx PRIVATE -O3 -ffast-math)
  target_link_libraries(mutu-playrx PRIVATE Threads::Threads)
endif()
