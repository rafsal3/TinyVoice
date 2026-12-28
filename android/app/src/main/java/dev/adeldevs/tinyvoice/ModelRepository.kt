package dev.shadCT.tinyvoice

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean

data class CatalogAsset(
    val id: String,
    val filename: String,
    val bytes: Long,
    val sha256: String,
    val url: String,
    val required: Boolean
)

data class CatalogPack(
    val id: String,
    val filename: String,
    val displayName: String,
    val languages: List<String>,
    val bytes: Long,
    val sha256: String,
    val url: String
)

data class TinyCatalog(
    val modelRevision: String,
    val apiVersion: Int,
    val requiredAssets: List<CatalogAsset>,
    val packs: List<CatalogPack>
)

object ModelRepository {
    private const val DISK_MARGIN_BYTES = 16L * 1024L * 1024L
    @Volatile private var cachedStamp: String = ""
    @Volatile private var cachedPackIds: Set<String> = emptySet()
    @Volatile private var cachedLanguages: List<String> = emptyList()

    private fun dirStamp(modelsDir: File): String {
        val entries = modelsDir.listFiles()?.sortedBy { it.name }.orEmpty()
        return entries.joinToString("|") { "${it.name}:${it.length()}:${it.lastModified()}" }
    }

    private fun refreshCacheIfNeeded(modelsDir: File) {
        val stamp = dirStamp(modelsDir)
        if (stamp == cachedStamp) return
        cachedPackIds = buildSet {
            val arr = JSONArray(NativeEngine.installedPacksJson(modelsDir.absolutePath))
            for (i in 0 until arr.length()) add(arr.getString(i))
        }
        cachedLanguages = buildList {
            val arr = JSONArray(NativeEngine.installedLanguagesJson(modelsDir.absolutePath))
            for (i in 0 until arr.length()) add(arr.getString(i))
        }
        cachedStamp = stamp
    }

    fun invalidateCache() {
        cachedStamp = ""
    }

    fun loadCatalog(): TinyCatalog {
        val root = JSONObject(NativeEngine.catalogJson())
        val required = mutableListOf<CatalogAsset>()
        val reqArr = root.getJSONArray("requiredAssets")
        for (i in 0 until reqArr.length()) {
            val o = reqArr.getJSONObject(i)
            required.add(
                CatalogAsset(
                    id = o.getString("id"),
                    filename = o.getString("filename"),
                    bytes = o.getLong("bytes"),
                    sha256 = o.getString("sha256"),
                    url = o.getString("url"),
                    required = true
                )
            )
        }
        val packs = mutableListOf<CatalogPack>()
        val packArr = root.getJSONArray("packs")
        for (i in 0 until packArr.length()) {
            val o = packArr.getJSONObject(i)
            val langsArr = o.getJSONArray("languages")
            val langs = buildList {
                for (j in 0 until langsArr.length()) add(langsArr.getString(j))
            }
            packs.add(
                CatalogPack(
                    id = o.getString("id"),
                    filename = o.getString("filename"),
                    displayName = o.optString("displayName", o.getString("id")),
                    languages = langs,
                    bytes = o.getLong("bytes"),
                    sha256 = o.getString("sha256"),
                    url = o.getString("url")
                )
            )
        }
        return TinyCatalog(
            modelRevision = root.getString("modelRevision"),
            apiVersion = root.getInt("apiVersion"),
            requiredAssets = required,
            packs = packs
        )
    }

    fun installedPackIds(modelsDir: File): Set<String> {
        refreshCacheIfNeeded(modelsDir)
        return cachedPackIds
    }

    fun installedLanguages(modelsDir: File): List<String> {
        refreshCacheIfNeeded(modelsDir)
        return cachedLanguages
    }

    fun findPackForLanguage(catalog: TinyCatalog, installedIds: Set<String>, lang: String): CatalogPack? {
        return catalog.packs.firstOrNull { pack ->
            pack.id in installedIds && pack.languages.any { it.equals(lang, ignoreCase = true) }
        }
    }

    fun isAssetInstalled(modelsDir: File, asset: CatalogAsset): Boolean {
        val unpacked = asset.filename.removeSuffix(".gz")
        val target = File(modelsDir, unpacked)
        return target.isFile && target.length() > 0L
    }

    fun deletePack(modelsDir: File, pack: CatalogPack) {
        val target = File(modelsDir, pack.filename.removeSuffix(".gz"))
        val receipt = File(modelsDir, "${target.name}.receipt.json")
        if (target.exists()) target.delete()
        if (receipt.exists()) receipt.delete()
        invalidateCache()
    }

    fun diskUsageBytes(modelsDir: File): Long {
        return modelsDir.listFiles()?.filter { it.isFile }?.sumOf { it.length() } ?: 0L
    }

    private fun isTrustedHttpsUrl(raw: String): Boolean {
        val url = try { URL(raw) } catch (_: Exception) { return false }
        if (url.protocol != "https") return false
        val host = url.host ?: return false
        return host == "huggingface.co" || host.endsWith(".hf.co")
    }

    fun downloadAndInstall(
        id: String,
        filename: String,
        urlString: String,
        expectedBytes: Long,
        expectedSha256: String,
        downloadDir: File,
        modelsDir: File,
        cancel: AtomicBoolean,
        onProgress: (Long, Long) -> Unit
    ) {
        if (!isTrustedHttpsUrl(urlString)) {
            throw SecurityException("Untrusted model URL")
        }
        downloadDir.mkdirs()
        modelsDir.mkdirs()
        val requiredSpace = expectedBytes * 3L + DISK_MARGIN_BYTES
        if (modelsDir.usableSpace < requiredSpace) {
            throw IllegalStateException("Not enough free storage (need ~${requiredSpace / (1024 * 1024)} MiB)")
        }

        val part = File(downloadDir, ".tinyvoice-$filename.part")
        val gzFile = File(downloadDir, filename)
        if (gzFile.exists()) gzFile.delete()
        var resumeFrom = if (part.isFile && part.length() in 1 until expectedBytes) part.length() else 0L

        var currentUrl = urlString
        var redirects = 0
        var connection: HttpURLConnection? = null
        try {
            while (true) {
                if (cancel.get()) throw InterruptedException("Canceled")
                if (!isTrustedHttpsUrl(currentUrl)) {
                    throw SecurityException("Untrusted redirect URL")
                }
                val conn = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
                    instanceFollowRedirects = false
                    connectTimeout = 15_000
                    readTimeout = 60_000
                    if (resumeFrom > 0L) {
                        setRequestProperty("Range", "bytes=$resumeFrom-")
                    }
                }
                connection = conn
                val code = conn.responseCode
                if (code in 301..308) {
                    val loc = conn.getHeaderField("Location") ?: throw IllegalStateException("Redirect missing Location")
                    val nextUrl = URL(URL(currentUrl), loc).toString()
                    conn.disconnect()
                    redirects += 1
                    if (redirects > 5) throw IllegalStateException("Too many redirects")
                    currentUrl = nextUrl
                    continue
                }
                if (resumeFrom > 0L && code == HttpURLConnection.HTTP_PARTIAL) {
                    val cr = conn.getHeaderField("Content-Range") ?: ""
                    val expectedPrefix = "bytes $resumeFrom-${expectedBytes - 1}/$expectedBytes"
                    if (!cr.trim().equals(expectedPrefix, ignoreCase = true)) {
                        conn.disconnect()
                        part.delete()
                        resumeFrom = 0L
                        continue
                    }
                    break
                }
                if (resumeFrom > 0L && code == 416) {
                    conn.disconnect()
                    part.delete()
                    resumeFrom = 0L
                    continue
                }
                if (code != HttpURLConnection.HTTP_OK) {
                    throw IllegalStateException("Download failed: HTTP $code")
                }
                if (resumeFrom > 0L) {
                    part.delete()
                    resumeFrom = 0L
                }
                break
            }

            val conn = connection ?: throw IllegalStateException("No connection")
            val digest = MessageDigest.getInstance("SHA-256")
            var written = 0L
            val buf = ByteArray(64 * 1024)
            if (resumeFrom > 0L) {
                FileInputStream(part).use { existing ->
                    while (true) {
                        val n = existing.read(buf)
                        if (n <= 0) break
                        digest.update(buf, 0, n)
                        written += n
                    }
                }
                onProgress(written, expectedBytes)
            }

            conn.inputStream.use { input ->
                FileOutputStream(part, resumeFrom > 0L).use { output ->
                    while (true) {
                        if (cancel.get()) {
                            throw InterruptedException("Canceled")
                        }
                        val n = input.read(buf)
                        if (n <= 0) break
                        written += n
                        if (written > expectedBytes) {
                            throw IllegalStateException("Downloaded size exceeded expected bytes")
                        }
                        output.write(buf, 0, n)
                        digest.update(buf, 0, n)
                        onProgress(written, expectedBytes)
                    }
                    output.fd.sync()
                }
            }
            if (written != expectedBytes) {
                part.delete()
                throw IllegalStateException("Incomplete download ($written/$expectedBytes bytes)")
            }
            val actualSha = digest.digest().joinToString("") { "%02x".format(it) }
            if (!actualSha.equals(expectedSha256, ignoreCase = true)) {
                part.delete()
                throw SecurityException("SHA-256 verification failed")
            }
            if (!part.renameTo(gzFile)) {
                throw IllegalStateException("Failed to stage verified download")
            }
            // Rust core verifies compressed SHA-256, enforces 128 MiB cap, unpacks, and writes receipt.
            NativeEngine.installEntry(id, gzFile.absolutePath, modelsDir.absolutePath)
            invalidateCache()
        } catch (e: InterruptedException) {
            part.delete()
            gzFile.delete()
            throw e
        } catch (e: SecurityException) {
            part.delete()
            gzFile.delete()
            throw e
        } finally {
            connection?.disconnect()
            gzFile.delete()
        }
    }
}
