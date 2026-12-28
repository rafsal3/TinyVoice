#ifndef TINYVOICE_JNI_H
#define TINYVOICE_JNI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct TvWorker TvWorker;

uint32_t tv_api_version(void);

TvWorker *tv_worker_new(int64_t idle_timeout_secs, uint32_t threads, int32_t low_cpu, int32_t pin_big_cores);
void tv_worker_free(TvWorker *worker);

int32_t tv_worker_start_installed(
    TvWorker *worker,
    const char *models_dir,
    const char *pack_id,
    const char *lang,
    uint64_t *out_generation,
    char *err_buf,
    size_t err_len
);

int32_t tv_worker_feed_pcm16(
    TvWorker *worker,
    uint64_t generation,
    const int16_t *samples,
    size_t sample_count,
    uint32_t sample_rate,
    uint32_t channels,
    char *err_buf,
    size_t err_len
);

int32_t tv_worker_stop(TvWorker *worker, uint64_t generation, char *err_buf, size_t err_len);
int32_t tv_worker_cancel(TvWorker *worker, uint64_t generation, char *err_buf, size_t err_len);
int32_t tv_worker_unload_if_idle(TvWorker *worker, char *err_buf, size_t err_len);

/* Returns 1 if an event JSON was written, 0 if none pending, -1 on error, -2 if buffer too small. */
int32_t tv_worker_poll_event_json(TvWorker *worker, char *out_buf, size_t out_len);

/* Catalog and verified pack management. */
int32_t tv_catalog_json(char *out_buf, size_t out_len);
int32_t tv_install_entry(
    const char *entry_id,
    const char *src_gz_path,
    const char *dest_dir,
    char *err_buf,
    size_t err_len
);
int32_t tv_installed_packs_json(const char *models_dir, char *out_buf, size_t out_len);
int32_t tv_installed_languages_json(const char *models_dir, char *out_buf, size_t out_len);

/* Opt-in TinyLID restricted to verified installed packs. Returns 1 if detected, 0 if none, -1 on error. */
int32_t tv_detect_installed_language(
    const char *models_dir,
    const int16_t *samples,
    size_t sample_count,
    uint32_t sample_rate,
    float min_probability,
    char *out_buf,
    size_t out_len,
    char *err_buf,
    size_t err_len
);

/* File transcription of PCM16/float32 16/44.1/48 kHz mono/stereo WAV. */
int32_t tv_transcribe_wav_file(
    const char *models_dir,
    const char *pack_id,
    const char *lang,
    const char *wav_path,
    char *out_buf,
    size_t out_len,
    char *err_buf,
    size_t err_len
);

#ifdef __cplusplus
}
#endif

#endif
