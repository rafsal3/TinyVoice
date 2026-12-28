package dev.shadCT.tinyvoice

import java.nio.ByteBuffer

object NativeEngine {
    init {
        System.loadLibrary("tinyvoice_jni")
    }

    external fun apiVersion(): Int

    external fun workerNew(
        idleTimeoutSecs: Long,
        threads: Int,
        lowCpu: Boolean,
        pinBigCores: Boolean
    ): Long

    external fun workerFree(handle: Long)

    external fun workerStartInstalled(
        handle: Long,
        modelsDir: String,
        packId: String,
        lang: String
    ): Long

    external fun workerFeedDirect(
        handle: Long,
        generation: Long,
        buffer: ByteBuffer,
        sampleCount: Int,
        sampleRate: Int,
        channels: Int
    )

    external fun workerStop(handle: Long, generation: Long)

    external fun workerCancel(handle: Long, generation: Long)

    external fun workerUnloadIfIdle(handle: Long)

    external fun workerPollEventJson(handle: Long): String?

    external fun catalogJson(): String

    external fun installEntry(id: String, srcGzPath: String, destDir: String)

    external fun installedPacksJson(modelsDir: String): String

    external fun installedLanguagesJson(modelsDir: String): String

    external fun detectInstalledLanguage(
        modelsDir: String,
        buffer: ByteBuffer,
        sampleCount: Int,
        sampleRate: Int,
        minProbability: Float
    ): String?

    external fun transcribeWavFile(
        modelsDir: String,
        packId: String,
        lang: String,
        wavPath: String
    ): String
}
