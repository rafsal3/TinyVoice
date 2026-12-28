package dev.shadCT.tinyvoice

import android.Manifest
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.inputmethodservice.InputMethodService
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONObject
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

class TinyVoiceImeService : InputMethodService() {
    private lateinit var prefs: TinyVoicePrefs
    private val mainHandler = Handler(Looper.getMainLooper())
    private val bgExecutor = Executors.newSingleThreadExecutor()

    @Volatile private var workerHandle: Long = 0L
    @Volatile private var workerIdleSecs: Long = 30L
    @Volatile private var activeGeneration: Long = 0L
    @Volatile private var activeEditorGen: Long = 0L
    @Volatile private var sessionEditorGen: Long = 0L
    @Volatile private var sessionLang: String = "en"
    @Volatile private var sessionNoLearning: Boolean = false
    @Volatile private var isSensitiveField: Boolean = false
    @Volatile private var lastFinalText: String = ""

    private val editorCounter = AtomicLong(0L)
    private val recordingFlag = AtomicBoolean(false)
    private val stoppingFlag = AtomicBoolean(false)
    private val canceledFlag = AtomicBoolean(false)
    private val destroyedFlag = AtomicBoolean(false)

    @Volatile private var recordThread: Thread? = null
    @Volatile private var pollRunnable: Runnable? = null

    private var statusView: TextView? = null
    private var transcriptView: TextView? = null
    private var transcriptScroll: ScrollView? = null
    private var langBtn: Button? = null
    private var micBtn: Button? = null
    private var cancelBtn: Button? = null
    private var copyBtn: Button? = null
    private var currentState: UiState = UiState.IDLE

    private enum class UiState {
        IDLE, LOADING, LISTENING, FINALIZING, INSERTED, CANCELED, ERROR, PASSWORD, NO_MODEL, NO_MIC
    }

    private val screenOffReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == Intent.ACTION_SCREEN_OFF) {
                cancelActiveSession("Stopped (screen off)")
                unloadIdleWorker()
            }
        }
    }

    override fun onCreate() {
        super.onCreate()
        prefs = TinyVoicePrefs(this)
        registerReceiver(screenOffReceiver, IntentFilter(Intent.ACTION_SCREEN_OFF))
        startPollingLoop()
    }

    override fun onDestroy() {
        destroyedFlag.set(true)
        stopPollingLoop()
        cancelActiveSession(null)
        try {
            unregisterReceiver(screenOffReceiver)
        } catch (_: IllegalArgumentException) {
        }
        val handle = workerHandle
        workerHandle = 0L
        bgExecutor.execute {
            if (handle != 0L) {
                NativeEngine.workerFree(handle)
            }
        }
        bgExecutor.shutdown()
        super.onDestroy()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= TRIM_MEMORY_UI_HIDDEN) {
            unloadIdleWorker()
        }
    }

    override fun onCreateInputView(): View {
        val dark = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        val bg = if (dark) Color.parseColor("#111618") else Color.parseColor("#F1F5F4")
        val cardBg = if (dark) Color.parseColor("#1B2326") else Color.parseColor("#FFFFFF")
        val textMain = if (dark) Color.parseColor("#EEF3F4") else Color.parseColor("#152023")
        val textMuted = if (dark) Color.parseColor("#9BAAB0") else Color.parseColor("#4F6269")
        val keyBg = if (dark) Color.parseColor("#263135") else Color.parseColor("#DCE5E4")

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(bg)
            setPadding(dp(10), dp(8), dp(10), dp(10))
        }

        // Top bar: status + language + settings
        val topRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        statusView = TextView(this).apply {
            text = "Ready · tap Mic to speak"
            setTextColor(textMuted)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            typeface = Typeface.DEFAULT_BOLD
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        langBtn = makeButton("EN", keyBg, textMain, 48, 13f).apply {
            contentDescription = "Switch recognition language"
            setPadding(dp(12), 0, dp(12), 0)
            setOnClickListener { cycleLanguage() }
        }
        val settingsBtn = makeButton("⚙", keyBg, textMain, 48, 16f).apply {
            contentDescription = "Open TinyVoice settings"
            setOnClickListener { openSettings() }
        }
        topRow.addView(statusView)
        topRow.addView(langBtn, marginEnd(dp(6)))
        topRow.addView(settingsBtn, LinearLayout.LayoutParams(dp(48), dp(48)))
        root.addView(topRow)

        // Scrollable live transcript preview strip (insert only on stop).
        transcriptScroll = ScrollView(this).apply {
            background = rounded(cardBg, dp(12))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(74)
            ).apply {
                topMargin = dp(6)
                bottomMargin = dp(8)
            }
        }
        transcriptView = TextView(this).apply {
            setTextColor(textMain)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            setPadding(dp(12), dp(8), dp(12), dp(8))
            hint = "Live preview appears here. Text inserts only when you stop."
            setHintTextColor(textMuted)
        }
        transcriptScroll?.addView(transcriptView)
        root.addView(transcriptScroll)

        // Main action row: Cancel | BIG Mic/Stop | Copy
        val actionRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        cancelBtn = makeButton("Cancel", keyBg, Color.parseColor("#DC2626"), 56, 14f).apply {
            contentDescription = "Cancel dictation and discard transcript"
            visibility = View.INVISIBLE
            setOnClickListener { cancelActiveSession("Canceled · nothing inserted") }
        }
        micBtn = makeButton("●  Mic", Color.parseColor("#0F766E"), Color.WHITE, 60, 17f).apply {
            typeface = Typeface.DEFAULT_BOLD
            contentDescription = "Start voice dictation"
            setOnClickListener { onMicPressed() }
        }
        copyBtn = makeButton("Copy", keyBg, textMain, 56, 14f).apply {
            contentDescription = "Copy last dictated text"
            isEnabled = lastFinalText.isNotEmpty()
            alpha = if (isEnabled) 1f else 0.45f
            setOnClickListener { copyLastFinal() }
        }
        actionRow.addView(cancelBtn, LinearLayout.LayoutParams(0, dp(56), 1f).apply { marginEnd = dp(8) })
        actionRow.addView(micBtn, LinearLayout.LayoutParams(0, dp(60), 2f).apply { marginEnd = dp(8) })
        actionRow.addView(copyBtn, LinearLayout.LayoutParams(0, dp(56), 1f))
        root.addView(actionRow)

        // Utility row: Switch keyboard | Space | Backspace | Enter (explicit keys only).
        val keyRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = dp(8)
            }
        }
        val switchImeBtn = makeButton("⌨ Switch", keyBg, textMain, 48, 13f).apply {
            contentDescription = "Switch keyboard"
            setOnClickListener {
                val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
                imm.showInputMethodPicker()
            }
        }
        val spaceBtn = makeButton("Space", keyBg, textMain, 48, 13f).apply {
            contentDescription = "Insert space"
            setOnClickListener {
                if (!isBusy()) currentInputConnection?.commitText(" ", 1)
            }
        }
        val backBtn = makeButton("⌫", keyBg, textMain, 48, 17f).apply {
            contentDescription = "Backspace"
            setOnClickListener {
                currentInputConnection?.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL))
                currentInputConnection?.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DEL))
            }
        }
        val enterBtn = makeButton("↵", keyBg, textMain, 48, 17f).apply {
            contentDescription = "Enter"
            setOnClickListener {
                currentInputConnection?.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER))
                currentInputConnection?.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER))
            }
        }
        keyRow.addView(switchImeBtn, LinearLayout.LayoutParams(0, dp(48), 1.5f).apply { marginEnd = dp(6) })
        keyRow.addView(spaceBtn, LinearLayout.LayoutParams(0, dp(48), 1.8f).apply { marginEnd = dp(6) })
        keyRow.addView(backBtn, LinearLayout.LayoutParams(0, dp(48), 1f).apply { marginEnd = dp(6) })
        keyRow.addView(enterBtn, LinearLayout.LayoutParams(0, dp(48), 1f))
        root.addView(keyRow)

        refreshLanguageButton()
        updateStateUi()
        return root
    }

    override fun onStartInput(attribute: EditorInfo?, restarting: Boolean) {
        super.onStartInput(attribute, restarting)
        if (isBusy()) {
            cancelActiveSession("Stopped (field changed)")
        }
        activeEditorGen = editorCounter.incrementAndGet()
        isSensitiveField = isPasswordEditor(attribute)
        sessionNoLearning = attribute != null &&
            (attribute.imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) != 0
    }

    override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        activeEditorGen = editorCounter.incrementAndGet()
        isSensitiveField = isPasswordEditor(info)
        sessionNoLearning = info != null &&
            (info.imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) != 0
        refreshLanguageButton()
        if (isSensitiveField) {
            setUiState(UiState.PASSWORD, "Password field · dictation disabled")
        } else if (!hasMicPermission()) {
            setUiState(UiState.NO_MIC, "Grant microphone in TinyVoice Settings")
        } else if (!hasSelectedModelReady()) {
            setUiState(UiState.NO_MODEL, "Download a model in TinyVoice Settings")
        } else {
            setUiState(UiState.IDLE, readyLabel())
        }
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        cancelActiveSession(null)
        activeEditorGen = editorCounter.incrementAndGet()
        super.onFinishInputView(finishingInput)
    }

    override fun onFinishInput() {
        cancelActiveSession(null)
        activeEditorGen = editorCounter.incrementAndGet()
        super.onFinishInput()
    }

    private fun isBusy(): Boolean = recordingFlag.get() || stoppingFlag.get() || activeGeneration != 0L

    private fun isPasswordEditor(info: EditorInfo?): Boolean {
        if (info == null) return false
        val typeClass = info.inputType and InputType.TYPE_MASK_CLASS
        val variation = info.inputType and InputType.TYPE_MASK_VARIATION
        return when (typeClass) {
            InputType.TYPE_CLASS_TEXT -> variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
            InputType.TYPE_CLASS_NUMBER -> variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
            else -> false
        }
    }

    private fun hasMicPermission(): Boolean =
        checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    private fun hasSelectedModelReady(): Boolean {
        val installed = ModelRepository.installedLanguages(prefs.modelsDir)
        return installed.isNotEmpty()
    }

    private fun readyLabel(): String {
        val mode = if (prefs.autoLanguage) "AUTO" else prefs.selectedLang.uppercase()
        return "Ready ($mode) · tap Mic"
    }

    private fun refreshLanguageButton() {
        langBtn?.text = if (prefs.autoLanguage) "AUTO" else prefs.selectedLang.uppercase()
    }

    private fun cycleLanguage() {
        if (isBusy()) return
        val catalog = try { ModelRepository.loadCatalog() } catch (_: Exception) { return }
        val installedPacks = ModelRepository.installedPackIds(prefs.modelsDir)
        val installedLangs = ModelRepository.installedLanguages(prefs.modelsDir)
        if (installedLangs.isEmpty()) {
            openSettings()
            return
        }
        val preferred = listOf("en", "ml", "hi").filter { it in installedLangs }
        val choices = (preferred + installedLangs.filterNot { it in preferred })
        val currentIdx = choices.indexOfFirst { it.equals(prefs.selectedLang, ignoreCase = true) }
        val nextLang = choices[(currentIdx + 1) % choices.size]
        val pack = ModelRepository.findPackForLanguage(catalog, installedPacks, nextLang) ?: return
        prefs.autoLanguage = false
        prefs.selectedLang = nextLang
        prefs.selectedPackId = pack.id
        refreshLanguageButton()
        setUiState(UiState.IDLE, readyLabel())
    }

    private fun openSettings() {
        val intent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        startActivity(intent)
    }

    private fun copyLastFinal() {
        if (lastFinalText.isEmpty()) return
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText("TinyVoice", lastFinalText))
        statusView?.text = "Copied to clipboard"
    }

    private fun ensureWorkerHandle(): Long {
        val desiredIdle = prefs.idleUnloadSecs
        val current = workerHandle
        if (current != 0L && workerIdleSecs == desiredIdle) {
            return current
        }
        if (current != 0L && !isBusy()) {
            NativeEngine.workerFree(current)
            workerHandle = 0L
        }
        val created = NativeEngine.workerNew(
            idleTimeoutSecs = desiredIdle,
            threads = 2,
            lowCpu = true,
            pinBigCores = true
        )
        workerHandle = created
        workerIdleSecs = desiredIdle
        return created
    }

    private fun unloadIdleWorker() {
        val handle = workerHandle
        if (handle != 0L && !isBusy()) {
            bgExecutor.execute {
                NativeEngine.workerUnloadIfIdle(handle)
            }
        }
    }

    private fun onMicPressed() {
        if (isSensitiveField) {
            setUiState(UiState.PASSWORD, "Password field · dictation disabled")
            return
        }
        if (!hasMicPermission()) {
            setUiState(UiState.NO_MIC, "Opening settings for microphone permission…")
            openSettings()
            return
        }
        if (recordingFlag.get()) {
            requestStop()
            return
        }
        if (stoppingFlag.get() || activeGeneration != 0L) {
            return
        }
        startDictation()
    }

    private fun startDictation() {
        val editorGen = activeEditorGen
        sessionEditorGen = editorGen
        sessionNoLearning = sessionNoLearning
        canceledFlag.set(false)
        stoppingFlag.set(false)
        transcriptView?.text = ""
        setUiState(UiState.LOADING, "Loading model…")

        val useAuto = prefs.autoLanguage
        val manualPack = prefs.selectedPackId
        val manualLang = prefs.selectedLang
        sessionLang = manualLang
        recordingFlag.set(true)

        val thread = Thread({
            var recorder: AudioRecord? = null
            var startedGen = 0L
            try {
                val sampleRate = chooseSampleRate()
                val minBuf = AudioRecord.getMinBufferSize(
                    sampleRate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT
                ).coerceAtLeast(sampleRate / 5 * 2)
                val chunkSamples = sampleRate / 10 // 100 ms per chunk
                val chunkBytes = chunkSamples * 2
                val rec = AudioRecord(
                    MediaRecorder.AudioSource.VOICE_RECOGNITION,
                    sampleRate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    minBuf.coerceAtLeast(chunkBytes * 4)
                )
                if (rec.state != AudioRecord.STATE_INITIALIZED) {
                    rec.release()
                    throw IllegalStateException("Microphone unavailable")
                }
                recorder = rec
                rec.startRecording()

                val directBuf = ByteBuffer.allocateDirect(chunkBytes).order(ByteOrder.nativeOrder())
                val handle = ensureWorkerHandle()
                if (handle == 0L) throw IllegalStateException("Native engine init failed")

                val catalog = ModelRepository.loadCatalog()
                val installedIds = ModelRepository.installedPackIds(prefs.modelsDir)
                if (installedIds.isEmpty()) {
                    throw IllegalStateException("No model installed")
                }

                var chosenPack = manualPack
                var chosenLang = manualLang
                val pendingReplay = mutableListOf<ByteArray>()

                if (useAuto) {
                    mainHandler.post { setUiState(UiState.LISTENING, "Detecting language…") }
                    val lidTargetSamples = sampleRate * 2
                    val lidShorts = ShortArray(lidTargetSamples)
                    var lidCollected = 0
                    while (recordingFlag.get() && !canceledFlag.get() && lidCollected < lidTargetSamples) {
                        directBuf.clear()
                        val bytesRead = rec.read(directBuf, chunkBytes)
                        if (bytesRead <= 0) break
                        val shortsRead = bytesRead / 2
                        val copyBytes = ByteArray(shortsRead * 2)
                        directBuf.rewind()
                        directBuf.get(copyBytes, 0, shortsRead * 2)
                        pendingReplay.add(copyBytes)
                        directBuf.rewind()
                        val shortView = directBuf.asShortBuffer()
                        val take = minOf(shortsRead, lidTargetSamples - lidCollected)
                        shortView.get(lidShorts, lidCollected, take)
                        lidCollected += take
                    }
                    if (lidCollected > 0 && !canceledFlag.get()) {
                        val lidDirect = ByteBuffer.allocateDirect(lidCollected * 2).order(ByteOrder.nativeOrder())
                        lidDirect.asShortBuffer().put(lidShorts, 0, lidCollected)
                        val detected = NativeEngine.detectInstalledLanguage(
                            prefs.modelsDir.absolutePath,
                            lidDirect,
                            lidCollected,
                            sampleRate,
                            0.6f
                        )
                        if (detected != null) {
                            val matchPack = ModelRepository.findPackForLanguage(catalog, installedIds, detected)
                            if (matchPack != null) {
                                chosenPack = matchPack.id
                                chosenLang = detected
                            }
                        }
                    }
                }

                if (canceledFlag.get() || activeEditorGen != editorGen || destroyedFlag.get()) {
                    return@Thread
                }
                if (chosenPack !in installedIds) {
                    val fallbackPack = ModelRepository.findPackForLanguage(catalog, installedIds, chosenLang)
                        ?: catalog.packs.first { it.id in installedIds }
                    chosenPack = fallbackPack.id
                    if (chosenLang !in fallbackPack.languages) {
                        chosenLang = fallbackPack.languages.first()
                    }
                }
                sessionLang = chosenLang
                startedGen = NativeEngine.workerStartInstalled(
                    handle,
                    prefs.modelsDir.absolutePath,
                    chosenPack,
                    chosenLang
                )
                activeGeneration = startedGen

                // Replay any audio buffered during opt-in TinyLID detection.
                for (saved in pendingReplay) {
                    if (canceledFlag.get()) break
                    val replayBuf = ByteBuffer.allocateDirect(saved.size).order(ByteOrder.nativeOrder())
                    replayBuf.put(saved)
                    replayBuf.rewind()
                    NativeEngine.workerFeedDirect(handle, startedGen, replayBuf, saved.size / 2, sampleRate, 1)
                }
                pendingReplay.clear()

                while (recordingFlag.get() && !canceledFlag.get() && activeEditorGen == editorGen && !destroyedFlag.get()) {
                    directBuf.clear()
                    val bytesRead = rec.read(directBuf, chunkBytes)
                    if (bytesRead < 0) {
                        throw IllegalStateException("AudioRecord error ($bytesRead)")
                    }
                    if (bytesRead == 0) continue
                    val samples = bytesRead / 2
                    NativeEngine.workerFeedDirect(handle, startedGen, directBuf, samples, sampleRate, 1)
                }

                if (canceledFlag.get() || activeEditorGen != editorGen || destroyedFlag.get()) {
                    if (startedGen != 0L) {
                        NativeEngine.workerCancel(handle, startedGen)
                    }
                    return@Thread
                }

                stoppingFlag.set(true)
                mainHandler.post { setUiState(UiState.FINALIZING, "Finalizing…") }
                NativeEngine.workerStop(handle, startedGen)
            } catch (e: Exception) {
                val msg = e.message ?: "Dictation error"
                if (startedGen != 0L && workerHandle != 0L) {
                    NativeEngine.workerCancel(workerHandle, startedGen)
                }
                activeGeneration = 0L
                stoppingFlag.set(false)
                mainHandler.post {
                    setUiState(UiState.ERROR, msg)
                }
            } finally {
                recordingFlag.set(false)
                try { recorder?.stop() } catch (_: Exception) {}
                try { recorder?.release() } catch (_: Exception) {}
            }
        }, "tinyvoice-mic")
        recordThread = thread
        thread.start()
    }

    private fun chooseSampleRate(): Int {
        for (rate in intArrayOf(16_000, 48_000, 44_100)) {
            val min = AudioRecord.getMinBufferSize(
                rate,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT
            )
            if (min > 0) return rate
        }
        return 16_000
    }

    private fun requestStop() {
        recordingFlag.set(false)
        stoppingFlag.set(true)
        setUiState(UiState.FINALIZING, "Finalizing…")
    }

    private fun cancelActiveSession(message: String?) {
        canceledFlag.set(true)
        recordingFlag.set(false)
        stoppingFlag.set(false)
        val gen = activeGeneration
        activeGeneration = 0L
        val handle = workerHandle
        if (handle != 0L && gen != 0L) {
            bgExecutor.execute {
                NativeEngine.workerCancel(handle, gen)
            }
        }
        transcriptView?.text = ""
        if (message != null) {
            setUiState(UiState.CANCELED, message)
        }
    }

    private fun startPollingLoop() {
        val r = object : Runnable {
            override fun run() {
                if (destroyedFlag.get()) return
                val handle = workerHandle
                if (handle != 0L) {
                    while (true) {
                        val json = NativeEngine.workerPollEventJson(handle) ?: break
                        handleWorkerEvent(json)
                    }
                }
                mainHandler.postDelayed(this, 40L)
            }
        }
        pollRunnable = r
        mainHandler.postDelayed(r, 40L)
    }

    private fun stopPollingLoop() {
        pollRunnable?.let { mainHandler.removeCallbacks(it) }
        pollRunnable = null
    }

    private fun handleWorkerEvent(rawJson: String) {
        val obj = try { JSONObject(rawJson) } catch (_: Exception) { return }
        val type = obj.optString("type")
        val gen = obj.optLong("generation", -1L)
        if (type == "unloaded") {
            if (!isBusy() && currentState == UiState.IDLE) {
                statusView?.text = "${readyLabel()} · model unloaded"
            }
            return
        }
        if (gen != activeGeneration || gen == 0L) {
            // Drop stale events from canceled or completed sessions.
            return
        }
        when (type) {
            "loading" -> setUiState(UiState.LOADING, "Loading ${sessionLang.uppercase()} model…")
            "listening" -> {
                if (!stoppingFlag.get() && !canceledFlag.get()) {
                    setUiState(UiState.LISTENING, "■  Listening (${sessionLang.uppercase()})…")
                }
            }
            "text" -> {
                if (!canceledFlag.get()) {
                    val committed = obj.optString("committed")
                    val tentative = obj.optString("tentative")
                    transcriptView?.text = committed + tentative
                    transcriptScroll?.post { transcriptScroll?.fullScroll(View.FOCUS_DOWN) }
                }
            }
            "final" -> {
                val rawText = obj.optString("text")
                activeGeneration = 0L
                stoppingFlag.set(false)
                if (canceledFlag.get() || activeEditorGen != sessionEditorGen || isSensitiveField) {
                    transcriptView?.text = ""
                    setUiState(UiState.CANCELED, "Discarded (field changed or canceled)")
                    return
                }
                if (rawText.isBlank()) {
                    setUiState(UiState.IDLE, "No speech heard · tap Mic")
                    return
                }
                val finalText = if (prefs.trailingSpace) "$rawText " else rawText
                lastFinalText = rawText
                copyBtn?.isEnabled = true
                copyBtn?.alpha = 1f
                transcriptView?.text = rawText
                val ic = currentInputConnection
                if (ic != null) {
                    // Insert only on stop: one commitText call on the verified active connection.
                    ic.commitText(finalText, 1)
                    prefs.appendHistoryIfAllowed(sessionLang, rawText, sessionNoLearning)
                    setUiState(UiState.INSERTED, "✓ Inserted (${sessionLang.uppercase()})")
                } else {
                    setUiState(UiState.ERROR, "Target closed · tap Copy")
                }
            }
            "canceled" -> {
                activeGeneration = 0L
                stoppingFlag.set(false)
                transcriptView?.text = ""
                setUiState(UiState.CANCELED, "Canceled · nothing inserted")
            }
            "error" -> {
                activeGeneration = 0L
                stoppingFlag.set(false)
                recordingFlag.set(false)
                setUiState(UiState.ERROR, obj.optString("message", "Engine error"))
            }
        }
    }

    private fun setUiState(state: UiState, label: String) {
        currentState = state
        statusView?.text = label
        updateStateUi()
    }

    private fun updateStateUi() {
        val mic = micBtn ?: return
        val cancel = cancelBtn ?: return
        when (currentState) {
            UiState.LOADING -> {
                mic.text = "… Loading"
                mic.background = rounded(Color.parseColor("#0E7490"), dp(14))
                mic.isEnabled = false
                cancel.visibility = View.VISIBLE
            }
            UiState.LISTENING -> {
                mic.text = "■  Stop"
                mic.background = rounded(Color.parseColor("#B91C1C"), dp(14))
                mic.isEnabled = true
                mic.contentDescription = "Stop recording and insert text"
                cancel.visibility = View.VISIBLE
            }
            UiState.FINALIZING -> {
                mic.text = "… Finishing"
                mic.background = rounded(Color.parseColor("#0E7490"), dp(14))
                mic.isEnabled = false
                cancel.visibility = View.VISIBLE
            }
            UiState.PASSWORD -> {
                mic.text = "Locked"
                mic.background = rounded(Color.parseColor("#64748B"), dp(14))
                mic.isEnabled = false
                cancel.visibility = View.INVISIBLE
            }
            else -> {
                mic.text = "●  Mic"
                mic.background = rounded(Color.parseColor("#0F766E"), dp(14))
                mic.isEnabled = true
                mic.contentDescription = "Start voice dictation"
                cancel.visibility = View.INVISIBLE
            }
        }
    }

    private fun makeButton(label: String, bgColor: Int, fgColor: Int, heightDp: Int, sp: Float): Button {
        return Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(fgColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
            minHeight = dp(heightDp)
            minimumHeight = dp(heightDp)
            minWidth = dp(48)
            minimumWidth = dp(48)
            background = rounded(bgColor, dp(12))
            setPadding(dp(8), 0, dp(8), 0)
        }
    }

    private fun rounded(color: Int, radiusPx: Int): GradientDrawable {
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = radiusPx.toFloat()
            setColor(color)
        }
    }

    private fun marginEnd(px: Int): LinearLayout.LayoutParams {
        return LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            dp(48)
        ).apply { marginEnd = px }
    }

    private fun dp(value: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            resources.displayMetrics
        ).toInt()
    }
}
