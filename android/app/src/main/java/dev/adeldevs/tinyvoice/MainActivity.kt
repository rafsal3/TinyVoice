package dev.shadCT.tinyvoice

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.text.Editable
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

class MainActivity : Activity() {
    private lateinit var prefs: TinyVoicePrefs
    private val mainHandler = Handler(Looper.getMainLooper())
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val activeDownloadCancel = AtomicBoolean(false)

    @Volatile private var downloadingId: String? = null
    private var downloadStatusText: String = ""
    private var currentTab: Tab = Tab.HOME
    private var modelQuery: String = ""
    private var fileTranscript: String = ""
    private var fileStatus: String = "Pick a WAV file (16/44.1/48 kHz mono/stereo)."

    private lateinit var contentHost: LinearLayout
    private lateinit var navRow: LinearLayout

    private var dark = false
    private var bg = 0
    private var cardBg = 0
    private var textMain = 0
    private var textMuted = 0
    private var accent = Color.parseColor("#0F766E")

    private enum class Tab(val label: String) {
        HOME("Home"),
        MODELS("Models"),
        FILES("Files"),
        HISTORY("History"),
        SETTINGS("Settings"),
        HELP("Help")
    }

    companion object {
        private const val REQ_MIC = 1001
        private const val REQ_PICK_WAV = 1002
        private const val REQ_SAVE_TXT = 1003
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        prefs = TinyVoicePrefs(this)
        dark = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        bg = if (dark) Color.parseColor("#0E1315") else Color.parseColor("#F3F6F6")
        cardBg = if (dark) Color.parseColor("#182023") else Color.WHITE
        textMain = if (dark) Color.parseColor("#EEF3F4") else Color.parseColor("#132024")
        textMuted = if (dark) Color.parseColor("#9AA9B0") else Color.parseColor("#51646B")

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bg)
            setPadding(dp(12), dp(14), dp(12), dp(12))
        }

        val header = TextView(this).apply {
            text = "TinyVoice"
            setTextColor(textMain)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 22f)
            typeface = Typeface.DEFAULT_BOLD
            setPadding(dp(4), 0, 0, dp(8))
        }
        root.addView(header)

        navRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, 0, 0, dp(8))
        }
        root.addView(navRow)

        val scroll = ScrollView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                0,
                1f
            )
        }
        contentHost = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }
        scroll.addView(contentHost)
        root.addView(scroll)

        setContentView(root)
        render()
    }

    override fun onResume() {
        super.onResume()
        render()
    }

    override fun onDestroy() {
        activeDownloadCancel.set(true)
        ioExecutor.shutdown()
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_MIC) render()
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data?.data == null) return
        val uri = data.data ?: return
        if (requestCode == REQ_PICK_WAV) {
            transcribePickedWav(uri)
        } else if (requestCode == REQ_SAVE_TXT) {
            try {
                contentResolver.openOutputStream(uri)?.use { out ->
                    out.write(fileTranscript.toByteArray(Charsets.UTF_8))
                }
                fileStatus = "Exported transcript."
            } catch (e: Exception) {
                fileStatus = "Export failed: ${e.message}"
            }
            render()
        }
    }

    private fun render() {
        navRow.removeAllViews()
        for (tab in Tab.entries) {
            val selected = tab == currentTab
            val btn = Button(this).apply {
                text = tab.label
                isAllCaps = false
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                setTextColor(if (selected) Color.WHITE else textMain)
                background = rounded(if (selected) accent else cardBg, dp(10))
                minHeight = dp(44)
                minimumHeight = dp(44)
                setPadding(dp(4), 0, dp(4), 0)
                setOnClickListener {
                    currentTab = tab
                    render()
                }
            }
            navRow.addView(btn, LinearLayout.LayoutParams(0, dp(44), 1f).apply { marginEnd = dp(4) })
        }

        contentHost.removeAllViews()
        when (currentTab) {
            Tab.HOME -> renderHome()
            Tab.MODELS -> renderModels()
            Tab.FILES -> renderFiles()
            Tab.HISTORY -> renderHistory()
            Tab.SETTINGS -> renderSettings()
            Tab.HELP -> renderHelp()
        }
    }

    private fun renderHome() {
        val micOk = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        val installedLangs = ModelRepository.installedLanguages(prefs.modelsDir)
        val modelOk = installedLangs.isNotEmpty()
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        val enabled = imm.enabledInputMethodList.any { it.packageName == packageName }
        val activeIme = Settings.Secure.getString(contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD)
            ?.startsWith("$packageName/") == true

        val card = makeCard()
        card.addView(sectionTitle("Voice Keyboard Setup"))
        card.addView(bodyText("TinyVoice runs offline using TinyASR v10. Complete these steps to dictate into any app."))

        card.addView(stepRow(micOk, "1. Microphone permission", if (micOk) "Granted" else "Grant") {
            if (!micOk) requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQ_MIC)
        })
        card.addView(stepRow(modelOk, "2. Language pack installed", if (modelOk) "${installedLangs.size} langs" else "Download") {
            currentTab = Tab.MODELS
            render()
        })
        card.addView(stepRow(enabled, "3. Enable TinyVoice keyboard", if (enabled) "Enabled" else "Open") {
            startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
        })
        card.addView(stepRow(activeIme, "4. Switch to TinyVoice", if (activeIme) "Selected" else "Pick") {
            imm.showInputMethodPicker()
        })
        contentHost.addView(card)

        val testCard = makeCard()
        testCard.addView(sectionTitle("Quick Test Field"))
        testCard.addView(bodyText("Select TinyVoice keyboard, tap inside this box, then press Mic on the keyboard. Text inserts only when you stop."))
        val testEdit = EditText(this).apply {
            hint = "Tap here to test English or Malayalam dictation…"
            setTextColor(textMain)
            setHintTextColor(textMuted)
            minLines = 3
            gravity = Gravity.TOP
            background = rounded(bg, dp(10))
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        testCard.addView(testEdit)
        contentHost.addView(testCard)
    }

    private fun renderModels() {
        val catalog = try {
            ModelRepository.loadCatalog()
        } catch (e: Exception) {
            val c = makeCard()
            c.addView(bodyText("Catalog error: ${e.message}"))
            contentHost.addView(c)
            return
        }
        val installedIds = ModelRepository.installedPackIds(prefs.modelsDir)
        val diskMiB = ModelRepository.diskUsageBytes(prefs.modelsDir) / (1024.0 * 1024.0)

        val summary = makeCard()
        summary.addView(sectionTitle("TinyASR Packs (${catalog.packs.size} total)"))
        summary.addView(bodyText("Disk usage: ${"%.1f".format(diskMiB)} MiB · Active: ${prefs.selectedPackId} (${prefs.selectedLang})"))
        if (downloadingId != null) {
            summary.addView(bodyText("Downloading: $downloadStatusText"))
            summary.addView(actionButton("Cancel download", Color.parseColor("#B91C1C")) {
                activeDownloadCancel.set(true)
            })
        }
        val modelListHost = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val populateList = {
            modelListHost.removeAllViews()
            val q = modelQuery.lowercase()
            val filtered = catalog.packs.filter {
                q.isEmpty() ||
                    it.id.lowercase().contains(q) ||
                    it.displayName.lowercase().contains(q) ||
                    it.languages.any { lang -> lang.lowercase().contains(q) }
            }
            for (pack in filtered) {
                val installed = pack.id in installedIds
                val active = pack.id == prefs.selectedPackId
                val card = makeCard()
                val title = if (active) "${pack.displayName}  [Active]" else pack.displayName
                card.addView(sectionTitle(title))
                card.addView(bodyText("${pack.id} · ${pack.languages.joinToString(", ")} · ${"%.1f".format(pack.bytes / (1024.0 * 1024.0))} MiB"))
                val btns = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    setPadding(0, dp(6), 0, 0)
                }
                if (installed) {
                    val langPick = if (pack.id == "ta-te-kn-ml") "ml" else pack.languages.first()
                    btns.addView(smallButton(if (active) "Active" else "Use ($langPick)") {
                        prefs.selectedPackId = pack.id
                        prefs.selectedLang = langPick
                        prefs.autoLanguage = false
                        render()
                    })
                    if (!active) {
                        btns.addView(smallButton("Delete", Color.parseColor("#B91C1C")) {
                            ModelRepository.deletePack(prefs.modelsDir, pack)
                            render()
                        })
                    }
                } else {
                    btns.addView(smallButton("Download") {
                        startDownload(pack.id, pack.filename, pack.url, pack.bytes, pack.sha256, catalog)
                    })
                }
                card.addView(btns)
                modelListHost.addView(card)
            }
        }
        val search = EditText(this).apply {
            hint = "Search pack or language (en, ml, hi)…"
            setText(modelQuery)
            setSelection(modelQuery.length)
            setTextColor(textMain)
            setHintTextColor(textMuted)
            setSingleLine(true)
            background = rounded(bg, dp(10))
            setPadding(dp(12), dp(8), dp(12), dp(8))
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable?) {
                    modelQuery = s?.toString()?.trim().orEmpty()
                    populateList()
                }
            })
        }
        summary.addView(search)
        contentHost.addView(summary)

        // Required companions
        val compCard = makeCard()
        compCard.addView(sectionTitle("Required Companions"))
        for (asset in catalog.requiredAssets) {
            val installed = ModelRepository.isAssetInstalled(prefs.modelsDir, asset)
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, dp(4), 0, dp(4))
            }
            val label = bodyText("${asset.id} (${"%.1f".format(asset.bytes / (1024.0 * 1024.0))} MiB)").apply {
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
            row.addView(label)
            if (installed) {
                row.addView(bodyText("✓ Installed"))
            } else {
                row.addView(smallButton("Download") {
                    startDownload(asset.id, asset.filename, asset.url, asset.bytes, asset.sha256, null)
                })
            }
            compCard.addView(row)
        }
        contentHost.addView(compCard)
        populateList()
        contentHost.addView(modelListHost)
    }

    private fun startDownload(
        id: String,
        filename: String,
        url: String,
        bytes: Long,
        sha256: String,
        catalog: TinyCatalog?
    ) {
        if (downloadingId != null) return
        activeDownloadCancel.set(false)
        downloadingId = id
        downloadStatusText = "$id 0%"
        render()

        ioExecutor.execute {
            try {
                // Ensure required Silero VAD is installed before a pack download completes.
                if (catalog != null) {
                    val vad = catalog.requiredAssets.firstOrNull { it.id == "silero-vad" }
                    if (vad != null && !ModelRepository.isAssetInstalled(prefs.modelsDir, vad)) {
                        ModelRepository.downloadAndInstall(
                            vad.id, vad.filename, vad.url, vad.bytes, vad.sha256,
                            prefs.downloadDir, prefs.modelsDir, activeDownloadCancel
                        ) { done, total ->
                            val pct = ((done * 100L) / total.coerceAtLeast(1L)).toInt()
                            downloadStatusText = "${vad.id} $pct%"
                            mainHandler.post { if (currentTab == Tab.MODELS) render() }
                        }
                    }
                }
                var lastPct = -1
                ModelRepository.downloadAndInstall(
                    id, filename, url, bytes, sha256,
                    prefs.downloadDir, prefs.modelsDir, activeDownloadCancel
                ) { done, total ->
                    val pct = ((done * 100L) / total.coerceAtLeast(1L)).toInt()
                    if (pct != lastPct) {
                        lastPct = pct
                        downloadStatusText = "$id $pct% (${done / (1024 * 1024)}/${total / (1024 * 1024)} MiB)"
                        mainHandler.post { if (currentTab == Tab.MODELS) render() }
                    }
                }
                downloadStatusText = "$id installed"
            } catch (e: Exception) {
                downloadStatusText = "$id error: ${e.message}"
            } finally {
                downloadingId = null
                mainHandler.post { render() }
            }
        }
    }

    private fun renderFiles() {
        val card = makeCard()
        card.addView(sectionTitle("File Transcription (WAV)"))
        card.addView(bodyText("Uses Storage Access Framework. Source file stays untouched."))
        card.addView(bodyText("Active: ${prefs.selectedPackId} / ${prefs.selectedLang}"))
        card.addView(bodyText(fileStatus))
        card.addView(actionButton("Pick WAV file") {
            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "audio/*"
            }
            @Suppress("DEPRECATION")
            startActivityForResult(intent, REQ_PICK_WAV)
        })
        if (fileTranscript.isNotEmpty()) {
            val out = TextView(this).apply {
                text = fileTranscript
                setTextColor(textMain)
                background = rounded(bg, dp(10))
                setPadding(dp(10), dp(10), dp(10), dp(10))
            }
            card.addView(out)
            val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            row.addView(smallButton("Copy") {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("TinyVoice", fileTranscript))
                fileStatus = "Copied."
                render()
            })
            row.addView(smallButton("Export .txt") {
                val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TITLE, "transcript.txt")
                }
                @Suppress("DEPRECATION")
                startActivityForResult(intent, REQ_SAVE_TXT)
            })
            card.addView(row)
        }
        contentHost.addView(card)
    }

    private fun transcribePickedWav(uri: Uri) {
        fileStatus = "Transcribing…"
        fileTranscript = ""
        render()
        val packId = prefs.selectedPackId
        val lang = prefs.selectedLang
        ioExecutor.execute {
            val temp = File(cacheDir, "picked-audio.wav")
            try {
                contentResolver.openInputStream(uri)?.use { input ->
                    FileOutputStream(temp).use { output -> input.copyTo(output) }
                } ?: throw IllegalStateException("Cannot read selected file")
                val text = NativeEngine.transcribeWavFile(
                    prefs.modelsDir.absolutePath,
                    packId,
                    lang,
                    temp.absolutePath
                )
                fileTranscript = text
                fileStatus = if (text.isBlank()) "No speech heard." else "Done ($lang)."
            } catch (e: Exception) {
                fileStatus = "Error: ${e.message}"
            } finally {
                temp.delete()
                mainHandler.post { render() }
            }
        }
    }

    private fun renderHistory() {
        val card = makeCard()
        card.addView(sectionTitle("Local History"))
        card.addView(bodyText("Off by default. Never records audio. Password and no-learning fields are always excluded."))
        val toggle = Switch(this).apply {
            text = "Save local text history (max 100)"
            setTextColor(textMain)
            isChecked = prefs.historyEnabled
            setOnCheckedChangeListener { _, checked ->
                prefs.historyEnabled = checked
                render()
            }
        }
        card.addView(toggle)
        val items = prefs.getHistory()
        if (items.isNotEmpty()) {
            card.addView(actionButton("Clear all history", Color.parseColor("#B91C1C")) {
                prefs.clearHistory()
                render()
            })
        }
        contentHost.addView(card)

        for ((index, item) in items.withIndex()) {
            val itemCard = makeCard()
            itemCard.addView(bodyText("[${item.lang.uppercase()}] ${item.text}"))
            val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            row.addView(smallButton("Copy") {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("TinyVoice", item.text))
            })
            row.addView(smallButton("Delete", Color.parseColor("#B91C1C")) {
                prefs.deleteHistoryAt(index)
                render()
            })
            itemCard.addView(row)
            contentHost.addView(itemCard)
        }
    }

    private fun renderSettings() {
        val card = makeCard()
        card.addView(sectionTitle("Recognition"))
        val autoSwitch = Switch(this).apply {
            text = "Auto-detect language (opt-in, delays 1st partial)"
            setTextColor(textMain)
            isChecked = prefs.autoLanguage
            setOnCheckedChangeListener { _, checked ->
                prefs.autoLanguage = checked
            }
        }
        val spaceSwitch = Switch(this).apply {
            text = "Append trailing space after insertion"
            setTextColor(textMain)
            isChecked = prefs.trailingSpace
            setOnCheckedChangeListener { _, checked ->
                prefs.trailingSpace = checked
            }
        }
        card.addView(autoSwitch)
        card.addView(spaceSwitch)
        card.addView(bodyText("Idle model unload timer (default: 30s):"))
        val timerRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for ((label, secs) in listOf("0s" to 0L, "15s" to 15L, "30s" to 30L, "60s" to 60L, "5m" to 300L, "Keep" to -1L)) {
            val selected = prefs.idleUnloadSecs == secs
            timerRow.addView(
                Button(this).apply {
                    text = label
                    isAllCaps = false
                    setTextColor(if (selected) Color.WHITE else textMain)
                    background = rounded(if (selected) accent else bg, dp(8))
                    minHeight = dp(44)
                    setOnClickListener {
                        prefs.idleUnloadSecs = secs
                        render()
                    }
                },
                LinearLayout.LayoutParams(0, dp(44), 1f).apply { marginEnd = dp(4) }
            )
        }
        card.addView(timerRow)
        contentHost.addView(card)

        val diag = makeCard()
        diag.addView(sectionTitle("Diagnostics"))
        val api = try { NativeEngine.apiVersion() } catch (_: Throwable) { -1 }
        diag.addView(bodyText("App ID: dev.shadCT.tinyvoice"))
        diag.addView(bodyText("Engine: TinyASR v$api (CPU-only, big-core pinned, low_cpu=true)"))
        diag.addView(bodyText("Cancel mode: insert only on stop (cancel discards everything)"))
        diag.addView(bodyText("History default: off · Language mode default: manual"))
        contentHost.addView(diag)
    }

    private fun renderHelp() {
        val card = makeCard()
        card.addView(sectionTitle("About & Notices"))
        card.addView(bodyText("TinyVoice is an offline voice keyboard powered exclusively by TinyASR v10. Once models are downloaded, no network connection is used."))
        card.addView(bodyText("Known limits: one language per recording (mixed Malayalam + English is not supported on Android yet). Malayalam accuracy is lower than English; check with your voice."))
        card.addView(bodyText("Licenses: TinyVoice GPL-3.0-or-later; TinyASR and models GPL-3.0-or-later (training corpus YODAS v3 CC BY 3.0); Silero VAD MIT."))
        contentHost.addView(card)

        val creator = makeCard()
        creator.addView(sectionTitle("Creator"))
        creator.addView(bodyText("Built by Shad C T"))
        val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        row.addView(smallButton("GitHub") {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/shad-ct/")))
        })
        row.addView(smallButton("LinkedIn") {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://in.linkedin.com/in/shad-c-t")))
        })
        creator.addView(row)
        contentHost.addView(creator)
    }

    private fun makeCard(): LinearLayout {
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = rounded(cardBg, dp(12))
            setPadding(dp(14), dp(12), dp(14), dp(12))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = dp(10) }
        }
    }

    private fun sectionTitle(text: String): TextView = TextView(this).apply {
        this.text = text
        setTextColor(textMain)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        typeface = Typeface.DEFAULT_BOLD
        setPadding(0, 0, 0, dp(4))
    }

    private fun bodyText(text: String): TextView = TextView(this).apply {
        this.text = text
        setTextColor(textMuted)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
        setPadding(0, dp(2), 0, dp(4))
    }

    private fun stepRow(done: Boolean, label: String, buttonText: String, onClick: () -> Unit): View {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(4), 0, dp(4))
        }
        val tv = TextView(this).apply {
            text = "${if (done) "✓" else "○"}  $label"
            setTextColor(if (done) accent else textMain)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        val btn = smallButton(buttonText, if (done) bg else accent, if (done) textMain else Color.WHITE, onClick)
        row.addView(tv)
        row.addView(btn)
        return row
    }

    private fun actionButton(label: String, bgColor: Int = accent, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(Color.WHITE)
            background = rounded(bgColor, dp(10))
            minHeight = dp(48)
            setOnClickListener { onClick() }
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(48)
            ).apply { topMargin = dp(6) }
        }

    private fun smallButton(
        label: String,
        bgColor: Int = accent,
        fgColor: Int = Color.WHITE,
        onClick: () -> Unit
    ): Button = Button(this).apply {
        text = label
        isAllCaps = false
        setTextColor(fgColor)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        background = rounded(bgColor, dp(10))
        minHeight = dp(48)
        setPadding(dp(12), 0, dp(12), 0)
        setOnClickListener { onClick() }
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            dp(48)
        ).apply { marginEnd = dp(8) }
    }

    private fun rounded(color: Int, radiusPx: Int): GradientDrawable = GradientDrawable().apply {
        shape = GradientDrawable.RECTANGLE
        cornerRadius = radiusPx.toFloat()
        setColor(color)
    }

    private fun dp(value: Int): Int = TypedValue.applyDimension(
        TypedValue.COMPLEX_UNIT_DIP,
        value.toFloat(),
        resources.displayMetrics
    ).toInt()
}
