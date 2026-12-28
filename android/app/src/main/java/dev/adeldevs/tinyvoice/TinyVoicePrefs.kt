package dev.shadCT.tinyvoice

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

data class HistoryItem(
    val timestampMs: Long,
    val lang: String,
    val text: String
)

class TinyVoicePrefs(context: Context) {
    private val prefs = context.getSharedPreferences("dev.shadCT.tinyvoice.prefs", Context.MODE_PRIVATE)
    val modelsDir: File = File(context.filesDir, "models").apply { mkdirs() }
    val downloadDir: File = File(context.cacheDir, "downloads").apply { mkdirs() }

    var selectedPackId: String
        get() = prefs.getString("selected_pack_id", "en-ru-uk") ?: "en-ru-uk"
        set(value) { prefs.edit().putString("selected_pack_id", value).apply() }

    var selectedLang: String
        get() = prefs.getString("selected_lang", "en") ?: "en"
        set(value) { prefs.edit().putString("selected_lang", value).apply() }

    // Manual language selection is the default; auto TinyLID is opt-in.
    var autoLanguage: Boolean
        get() = prefs.getBoolean("auto_language", false)
        set(value) { prefs.edit().putBoolean("auto_language", value).apply() }

    // Mobile default idle model unload timer: 30 seconds (-1 means keep loaded).
    var idleUnloadSecs: Long
        get() = prefs.getLong("idle_unload_secs", 30L)
        set(value) { prefs.edit().putLong("idle_unload_secs", value).apply() }

    var trailingSpace: Boolean
        get() = prefs.getBoolean("trailing_space", false)
        set(value) { prefs.edit().putBoolean("trailing_space", value).apply() }

    // History is OFF by default.
    var historyEnabled: Boolean
        get() = prefs.getBoolean("history_enabled", false)
        set(value) { prefs.edit().putBoolean("history_enabled", value).apply() }

    fun getHistory(): List<HistoryItem> {
        val raw = prefs.getString("history_json", "[]") ?: "[]"
        return try {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val obj = arr.optJSONObject(i) ?: continue
                    add(
                        HistoryItem(
                            timestampMs = obj.optLong("ts"),
                            lang = obj.optString("lang"),
                            text = obj.optString("text")
                        )
                    )
                }
            }
        } catch (_: Exception) {
            emptyList()
        }
    }

    fun appendHistoryIfAllowed(lang: String, text: String, noPersonalizedLearning: Boolean) {
        if (!historyEnabled || noPersonalizedLearning || text.isBlank()) return
        val items = getHistory().toMutableList()
        items.add(0, HistoryItem(System.currentTimeMillis(), lang, text))
        if (items.size > 100) {
            items.subList(100, items.size).clear()
        }
        saveHistory(items)
    }

    fun deleteHistoryAt(index: Int) {
        val items = getHistory().toMutableList()
        if (index in items.indices) {
            items.removeAt(index)
            saveHistory(items)
        }
    }

    fun clearHistory() {
        prefs.edit().putString("history_json", "[]").apply()
    }

    private fun saveHistory(items: List<HistoryItem>) {
        val arr = JSONArray()
        for (item in items) {
            arr.put(
                JSONObject()
                    .put("ts", item.timestampMs)
                    .put("lang", item.lang)
                    .put("text", item.text)
            )
        }
        prefs.edit().putString("history_json", arr.toString()).apply()
    }
}
