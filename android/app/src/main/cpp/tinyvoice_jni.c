#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "tinyvoice_jni.h"

#define ERR_BUF_LEN 512
#define EVENT_BUF_LEN 32768
#define CATALOG_BUF_LEN 65536
#define LIST_BUF_LEN 16384
#define LANG_BUF_LEN 64
#define TEXT_BUF_LEN 262144

static void throw_runtime(JNIEnv *env, const char *message) {
    jclass cls = (*env)->FindClass(env, "java/lang/RuntimeException");
    if (cls != NULL) {
        (*env)->ThrowNew(env, cls, (message && message[0] != '\0') ? message : "TinyVoice native error");
    }
}

JNIEXPORT jint JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_apiVersion(JNIEnv *env, jobject thiz) {
    (void)env;
    (void)thiz;
    return (jint)tv_api_version();
}

JNIEXPORT jlong JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerNew(
    JNIEnv *env,
    jobject thiz,
    jlong idle_timeout_secs,
    jint threads,
    jboolean low_cpu,
    jboolean pin_big_cores
) {
    (void)env;
    (void)thiz;
    if (threads < 1) threads = 1;
    TvWorker *w = tv_worker_new(
        (int64_t)idle_timeout_secs,
        (uint32_t)threads,
        low_cpu ? 1 : 0,
        pin_big_cores ? 1 : 0
    );
    return (jlong)(uintptr_t)w;
}

JNIEXPORT void JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerFree(JNIEnv *env, jobject thiz, jlong handle) {
    (void)env;
    (void)thiz;
    if (handle != 0) {
        tv_worker_free((TvWorker *)(uintptr_t)handle);
    }
}

JNIEXPORT jlong JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerStartInstalled(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jstring j_models_dir,
    jstring j_pack_id,
    jstring j_lang
) {
    (void)thiz;
    if (handle == 0 || !j_models_dir || !j_pack_id || !j_lang) {
        throw_runtime(env, "invalid start arguments");
        return -1;
    }
    const char *models_dir = (*env)->GetStringUTFChars(env, j_models_dir, NULL);
    const char *pack_id = (*env)->GetStringUTFChars(env, j_pack_id, NULL);
    const char *lang = (*env)->GetStringUTFChars(env, j_lang, NULL);
    if (!models_dir || !pack_id || !lang) {
        if (models_dir) (*env)->ReleaseStringUTFChars(env, j_models_dir, models_dir);
        if (pack_id) (*env)->ReleaseStringUTFChars(env, j_pack_id, pack_id);
        if (lang) (*env)->ReleaseStringUTFChars(env, j_lang, lang);
        throw_runtime(env, "out of memory reading strings");
        return -1;
    }

    uint64_t generation = 0;
    char err[ERR_BUF_LEN] = {0};
    int32_t rc = tv_worker_start_installed(
        (TvWorker *)(uintptr_t)handle,
        models_dir,
        pack_id,
        lang,
        &generation,
        err,
        sizeof(err)
    );

    (*env)->ReleaseStringUTFChars(env, j_models_dir, models_dir);
    (*env)->ReleaseStringUTFChars(env, j_pack_id, pack_id);
    (*env)->ReleaseStringUTFChars(env, j_lang, lang);

    if (rc != 0) {
        throw_runtime(env, err);
        return -1;
    }
    return (jlong)generation;
}

JNIEXPORT void JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerFeedDirect(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jlong generation,
    jobject buffer,
    jint sample_count,
    jint sample_rate,
    jint channels
) {
    (void)thiz;
    if (handle == 0 || !buffer || sample_count < 0 || sample_rate <= 0 || channels <= 0) {
        throw_runtime(env, "invalid feed arguments");
        return;
    }
    void *ptr = (*env)->GetDirectBufferAddress(env, buffer);
    jlong cap = (*env)->GetDirectBufferCapacity(env, buffer);
    size_t needed = (size_t)sample_count * sizeof(int16_t);
    if (!ptr || cap < 0 || (size_t)cap < needed) {
        throw_runtime(env, "buffer must be a direct ByteBuffer with enough capacity");
        return;
    }
    char err[ERR_BUF_LEN] = {0};
    int32_t rc = tv_worker_feed_pcm16(
        (TvWorker *)(uintptr_t)handle,
        (uint64_t)generation,
        (const int16_t *)ptr,
        (size_t)sample_count,
        (uint32_t)sample_rate,
        (uint32_t)channels,
        err,
        sizeof(err)
    );
    if (rc != 0) {
        throw_runtime(env, err);
    }
}

JNIEXPORT void JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerStop(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jlong generation
) {
    (void)thiz;
    if (handle == 0) return;
    char err[ERR_BUF_LEN] = {0};
    int32_t rc = tv_worker_stop((TvWorker *)(uintptr_t)handle, (uint64_t)generation, err, sizeof(err));
    if (rc != 0) {
        throw_runtime(env, err);
    }
}

JNIEXPORT void JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerCancel(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jlong generation
) {
    (void)env;
    (void)thiz;
    if (handle == 0) return;
    char err[ERR_BUF_LEN] = {0};
    (void)tv_worker_cancel((TvWorker *)(uintptr_t)handle, (uint64_t)generation, err, sizeof(err));
}

JNIEXPORT void JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerUnloadIfIdle(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    if (handle == 0) return;
    char err[ERR_BUF_LEN] = {0};
    (void)tv_worker_unload_if_idle((TvWorker *)(uintptr_t)handle, err, sizeof(err));
}

JNIEXPORT jstring JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_workerPollEventJson(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)thiz;
    if (handle == 0) return NULL;
    char *buf = (char *)malloc(EVENT_BUF_LEN);
    if (!buf) return NULL;
    int32_t rc = tv_worker_poll_event_json((TvWorker *)(uintptr_t)handle, buf, EVENT_BUF_LEN);
    jstring out = NULL;
    if (rc == 1) {
        out = (*env)->NewStringUTF(env, buf);
    }
    free(buf);
    return out;
}

JNIEXPORT jstring JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_catalogJson(JNIEnv *env, jobject thiz) {
    (void)thiz;
    char *buf = (char *)malloc(CATALOG_BUF_LEN);
    if (!buf) {
        throw_runtime(env, "out of memory");
        return NULL;
    }
    int32_t rc = tv_catalog_json(buf, CATALOG_BUF_LEN);
    jstring out = (rc == 1) ? (*env)->NewStringUTF(env, buf) : NULL;
    free(buf);
    if (!out) {
        throw_runtime(env, "failed to read catalog");
    }
    return out;
}

JNIEXPORT void JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_installEntry(
    JNIEnv *env,
    jobject thiz,
    jstring j_id,
    jstring j_src_gz,
    jstring j_dest_dir
) {
    (void)thiz;
    if (!j_id || !j_src_gz || !j_dest_dir) {
        throw_runtime(env, "invalid install arguments");
        return;
    }
    const char *id = (*env)->GetStringUTFChars(env, j_id, NULL);
    const char *src = (*env)->GetStringUTFChars(env, j_src_gz, NULL);
    const char *dest = (*env)->GetStringUTFChars(env, j_dest_dir, NULL);
    if (!id || !src || !dest) {
        if (id) (*env)->ReleaseStringUTFChars(env, j_id, id);
        if (src) (*env)->ReleaseStringUTFChars(env, j_src_gz, src);
        if (dest) (*env)->ReleaseStringUTFChars(env, j_dest_dir, dest);
        throw_runtime(env, "out of memory");
        return;
    }
    char err[ERR_BUF_LEN] = {0};
    int32_t rc = tv_install_entry(id, src, dest, err, sizeof(err));
    (*env)->ReleaseStringUTFChars(env, j_id, id);
    (*env)->ReleaseStringUTFChars(env, j_src_gz, src);
    (*env)->ReleaseStringUTFChars(env, j_dest_dir, dest);
    if (rc != 0) {
        throw_runtime(env, err);
    }
}

JNIEXPORT jstring JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_installedPacksJson(
    JNIEnv *env,
    jobject thiz,
    jstring j_models_dir
) {
    (void)thiz;
    if (!j_models_dir) return (*env)->NewStringUTF(env, "[]");
    const char *models_dir = (*env)->GetStringUTFChars(env, j_models_dir, NULL);
    if (!models_dir) return (*env)->NewStringUTF(env, "[]");
    char *buf = (char *)malloc(LIST_BUF_LEN);
    jstring out = NULL;
    if (buf) {
        int32_t rc = tv_installed_packs_json(models_dir, buf, LIST_BUF_LEN);
        if (rc == 1) out = (*env)->NewStringUTF(env, buf);
        free(buf);
    }
    (*env)->ReleaseStringUTFChars(env, j_models_dir, models_dir);
    return out ? out : (*env)->NewStringUTF(env, "[]");
}

JNIEXPORT jstring JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_installedLanguagesJson(
    JNIEnv *env,
    jobject thiz,
    jstring j_models_dir
) {
    (void)thiz;
    if (!j_models_dir) return (*env)->NewStringUTF(env, "[]");
    const char *models_dir = (*env)->GetStringUTFChars(env, j_models_dir, NULL);
    if (!models_dir) return (*env)->NewStringUTF(env, "[]");
    char *buf = (char *)malloc(LIST_BUF_LEN);
    jstring out = NULL;
    if (buf) {
        int32_t rc = tv_installed_languages_json(models_dir, buf, LIST_BUF_LEN);
        if (rc == 1) out = (*env)->NewStringUTF(env, buf);
        free(buf);
    }
    (*env)->ReleaseStringUTFChars(env, j_models_dir, models_dir);
    return out ? out : (*env)->NewStringUTF(env, "[]");
}

JNIEXPORT jstring JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_detectInstalledLanguage(
    JNIEnv *env,
    jobject thiz,
    jstring j_models_dir,
    jobject buffer,
    jint sample_count,
    jint sample_rate,
    jfloat min_probability
) {
    (void)thiz;
    if (!j_models_dir || !buffer || sample_count <= 0 || sample_rate <= 0) {
        return NULL;
    }
    void *ptr = (*env)->GetDirectBufferAddress(env, buffer);
    jlong cap = (*env)->GetDirectBufferCapacity(env, buffer);
    size_t needed = (size_t)sample_count * sizeof(int16_t);
    if (!ptr || cap < 0 || (size_t)cap < needed) {
        throw_runtime(env, "invalid direct audio buffer for language detection");
        return NULL;
    }
    const char *models_dir = (*env)->GetStringUTFChars(env, j_models_dir, NULL);
    if (!models_dir) return NULL;
    char lang[LANG_BUF_LEN] = {0};
    char err[ERR_BUF_LEN] = {0};
    int32_t rc = tv_detect_installed_language(
        models_dir,
        (const int16_t *)ptr,
        (size_t)sample_count,
        (uint32_t)sample_rate,
        (float)min_probability,
        lang,
        sizeof(lang),
        err,
        sizeof(err)
    );
    (*env)->ReleaseStringUTFChars(env, j_models_dir, models_dir);
    if (rc == 1) {
        return (*env)->NewStringUTF(env, lang);
    }
    if (rc < 0) {
        throw_runtime(env, err);
    }
    return NULL;
}

JNIEXPORT jstring JNICALL
Java_dev_shadCT_tinyvoice_NativeEngine_transcribeWavFile(
    JNIEnv *env,
    jobject thiz,
    jstring j_models_dir,
    jstring j_pack_id,
    jstring j_lang,
    jstring j_wav_path
) {
    (void)thiz;
    if (!j_models_dir || !j_pack_id || !j_lang || !j_wav_path) {
        throw_runtime(env, "invalid file transcribe arguments");
        return NULL;
    }
    const char *models_dir = (*env)->GetStringUTFChars(env, j_models_dir, NULL);
    const char *pack_id = (*env)->GetStringUTFChars(env, j_pack_id, NULL);
    const char *lang = (*env)->GetStringUTFChars(env, j_lang, NULL);
    const char *wav_path = (*env)->GetStringUTFChars(env, j_wav_path, NULL);
    if (!models_dir || !pack_id || !lang || !wav_path) {
        if (models_dir) (*env)->ReleaseStringUTFChars(env, j_models_dir, models_dir);
        if (pack_id) (*env)->ReleaseStringUTFChars(env, j_pack_id, pack_id);
        if (lang) (*env)->ReleaseStringUTFChars(env, j_lang, lang);
        if (wav_path) (*env)->ReleaseStringUTFChars(env, j_wav_path, wav_path);
        throw_runtime(env, "out of memory");
        return NULL;
    }
    char *buf = (char *)malloc(TEXT_BUF_LEN);
    char err[ERR_BUF_LEN] = {0};
    int32_t rc = -1;
    if (buf) {
        rc = tv_transcribe_wav_file(models_dir, pack_id, lang, wav_path, buf, TEXT_BUF_LEN, err, sizeof(err));
    } else {
        strncpy(err, "out of memory", sizeof(err) - 1);
    }
    (*env)->ReleaseStringUTFChars(env, j_models_dir, models_dir);
    (*env)->ReleaseStringUTFChars(env, j_pack_id, pack_id);
    (*env)->ReleaseStringUTFChars(env, j_lang, lang);
    (*env)->ReleaseStringUTFChars(env, j_wav_path, wav_path);
    jstring out = NULL;
    if (rc == 1 && buf) {
        out = (*env)->NewStringUTF(env, buf);
    } else {
        throw_runtime(env, err);
    }
    free(buf);
    return out;
}
