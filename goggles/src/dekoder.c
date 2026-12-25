// Dekoder H.264 lewat libavcodec. Siaran langsung Goggles 3 tidak pernah mengirim gambar kunci: gambarnya disegarkan
// sepotong demi sepotong. Dekoder bawaan macOS menolak memulai dari sana, sedangkan yang ini mau lewat SHOW_ALL.
#include <libavcodec/avcodec.h>
#include <libavutil/log.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
  AVCodecParserContext *parser;
  AVCodecContext *c;
  AVPacket *packet;
  AVFrame *frame;
} Dekoder;

void ark_dekoder_tutup(Dekoder *d) {
  if (!d) return;
  if (d->parser) av_parser_close(d->parser);
  avcodec_free_context(&d->c);
  av_packet_free(&d->packet);
  av_frame_free(&d->frame);
  free(d);
}

Dekoder *ark_dekoder_buka(void) {
  av_log_set_level(AV_LOG_QUIET);  // gambar pertama tanpa gambar kunci memang selalu dikeluhkan
  const AVCodec *codec = avcodec_find_decoder(AV_CODEC_ID_H264);
  Dekoder *d = calloc(1, sizeof *d);
  if (!codec || !d) return free(d), NULL;
  d->parser = av_parser_init(AV_CODEC_ID_H264);
  d->c = avcodec_alloc_context3(codec);
  d->packet = av_packet_alloc();
  d->frame = av_frame_alloc();
  if (d->c) {
    d->c->flags |= AV_CODEC_FLAG_LOW_DELAY;
    d->c->flags2 |= AV_CODEC_FLAG2_SHOW_ALL;
    d->c->thread_count = 1;  // utas per gambar menahan gambar, dan satu inti sudah cukup
  }
  if (!d->parser || !d->c || !d->packet || !d->frame || avcodec_open2(d->c, codec, NULL) != 0) {
    ark_dekoder_tutup(d);
    return NULL;
  }
  return d;
}

// Lupakan potongan yang belum lengkap. Gambar acuannya tetap ada.
int ark_dekoder_putus(Dekoder *d) {
  av_parser_close(d->parser);
  d->parser = av_parser_init(AV_CODEC_ID_H264);
  return d->parser ? 0 : -1;
}

// Potong aliran menjadi gambar utuh. data harus diikuti AV_INPUT_BUFFER_PADDING_SIZE bita nol.
// Hasilnya banyaknya bita yang terpakai. *n > 0: satu gambar siap di *out.
int ark_dekoder_potong(Dekoder *d, const uint8_t *data, int size, const uint8_t **out, int *n) {
  return av_parser_parse2(d->parser, d->c, (uint8_t **)out, n, data, size, AV_NOPTS_VALUE, AV_NOPTS_VALUE, -1);
}

// Satu gambar terkompresi. 1: gambarnya siap, 0: belum ada.
int ark_dekoder_gambar(Dekoder *d, const uint8_t *data, int size, int *width, int *height) {
  if (av_new_packet(d->packet, size) != 0) return 0;
  memcpy(d->packet->data, data, (size_t)size);
  const int sent = avcodec_send_packet(d->c, d->packet);
  av_packet_unref(d->packet);
  if (sent != 0) return 0;
  int got = 0;
  while (avcodec_receive_frame(d->c, d->frame) == 0) {  // yang lama dilepas sendiri
    got = d->frame->format == AV_PIX_FMT_YUV420P || d->frame->format == AV_PIX_FMT_YUVJ420P;
    *width = d->frame->width;
    *height = d->frame->height;
    if (got) break;
  }
  return got;
}

static inline uint8_t clip(int v) { return (uint8_t)(v < 0 ? 0 : v > 255 ? 255 : v); }

typedef struct { int y0, y, rv, gu, gv, bu; } Warna;  // dikali 1024

// step 1: bidang U dan V terpisah. step 2: berselang-seling (NV12).
static inline void baris(uint8_t *restrict dst, const uint8_t *restrict y, const uint8_t *restrict u,
                         const uint8_t *restrict v, int width, int step, Warna k) {
  for (int x = 0; x < width; x++) {
    const int c = (y[x] - k.y0) * k.y + 512, a = u[(x >> 1) * step] - 128, b = v[(x >> 1) * step] - 128;
    dst[4 * x] = clip((c + k.rv * b) >> 10);
    dst[4 * x + 1] = clip((c - k.gu * a - k.gv * b) >> 10);
    dst[4 * x + 2] = clip((c + k.bu * a) >> 10);
    dst[4 * x + 3] = 255;
  }
}

static const Warna k709 = {16, 1192, 1836, 218, 546, 2163}, k709_penuh = {0, 1024, 1613, 192, 479, 1900},
                   k601 = {16, 1192, 1634, 401, 832, 2066}, k601_penuh = {0, 1024, 1436, 352, 731, 1815};

void ark_dekoder_rgbx(const Dekoder *d, uint8_t *dst) {
  const AVFrame *f = d->frame;
  const int full = f->color_range == AVCOL_RANGE_JPEG || f->format == AV_PIX_FMT_YUVJ420P;
  const int old = f->colorspace == AVCOL_SPC_BT470BG || f->colorspace == AVCOL_SPC_SMPTE170M;
  const Warna k = old ? (full ? k601_penuh : k601) : (full ? k709_penuh : k709);
  for (int r = 0; r < f->height; r++)
    baris(dst + (size_t)r * f->width * 4, f->data[0] + (ptrdiff_t)r * f->linesize[0],
          f->data[1] + (ptrdiff_t)(r / 2) * f->linesize[1], f->data[2] + (ptrdiff_t)(r / 2) * f->linesize[2], f->width, 1, k);
}

// NV12 tanpa celah antarbaris, rentang video Rec. 709.
void ark_nv12_rgbx(const uint8_t *src, int width, int height, uint8_t *dst) {
  const uint8_t *uv = src + (size_t)width * height;
  for (int r = 0; r < height; r++) {
    const uint8_t *c = uv + (size_t)(r / 2) * width;
    baris(dst + (size_t)r * width * 4, src + (size_t)r * width, c, c + 1, width, 2, k709);
  }
}
