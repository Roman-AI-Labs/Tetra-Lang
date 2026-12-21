package io.tetrakernel

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.text.SpannableStringBuilder
import android.text.style.ForegroundColorSpan
import android.view.View
import android.widget.*
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.Locale

class MainActivity : AppCompatActivity() {
    companion object {
        const val TAG = "TetraKernelUI"
        private const val POLL_MS = 2000L
    }
    private lateinit var terminalView: TextView
    private lateinit var statusIndicator: View
    private lateinit var statusText: TextView
    private lateinit var btnToggle: Button
    private lateinit var btnBenchmark: Button
    private lateinit var btnDaemonToggle: Button
    private lateinit var btnRunBenchmarks: Button
    private var daemonBound = false
    private var daemonRunning = false
    private val executor = Executors.newSingleThreadScheduledExecutor()
    private var pollTask: java.util.concurrent.ScheduledFuture<*>? = null
    private var enabled = true
    private var startTime = System.currentTimeMillis()
    private var benchmarkRunning = false
    private val GREEN = ForegroundColorSpan(0xFF00d266.toInt())
    private val GRAY = ForegroundColorSpan(0xFF666666.toInt())
    private val RED = ForegroundColorSpan(0xFFdd3333.toInt())
    private val CYAN = ForegroundColorSpan(0xFF00bbdd.toInt())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        terminalView = findViewById(R.id.terminal_view)
        statusIndicator = findViewById(R.id.status_indicator)
        statusText = findViewById(R.id.status_text)
        btnToggle = findViewById(R.id.btn_toggle)
        btnBenchmark = findViewById(R.id.btn_benchmark)
        btnDaemonToggle = findViewById(R.id.btn_daemon_toggle)
        btnRunBenchmarks = findViewById(R.id.btn_run_benchmarks)
        terminalView.typeface = Typeface.MONOSPACE
        btnToggle.setOnClickListener { enabled = !enabled; updateButtonStates(); appendTerminal(if (enabled) "> ENABLED" else "> DISABLED", GREEN) }
        btnBenchmark.setOnClickListener { runSingleBenchmark() }
        btnDaemonToggle.setOnClickListener { toggleDaemon() }
        btnRunBenchmarks.setOnClickListener { runFullBenchmarkSuite() }
        updateButtonStates()
        appendTerminal("TetraKernel v${NativeBridge.version} — ARM64", CYAN)
        appendTerminal("System: ${Build.MODEL} (${Build.DEVICE})", GRAY)
        appendTerminal("Android: ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})", GRAY)
        appendTerminal("NEON: ${if (hasNeon()) "AVAILABLE" else "N/A"}", if (hasNeon()) GREEN else RED)
        appendTerminal("Kill-switch: ${if (NativeBridge.tkKillSwitch()) "ACTIVE" else "INACTIVE"}", if (NativeBridge.tkKillSwitch()) RED else GREEN)
        appendTerminal("---", GRAY)
        val initResult = NativeBridge.tkInit()
        appendTerminal("tkInit() -> code $initResult", if (initResult == 0) GREEN else RED)
        pollTask = executor.scheduleWithFixedDelay({ runOnUiThread { pollTelemetry() } }, POLL_MS, POLL_MS, TimeUnit.MILLISECONDS)
    }

    override fun onDestroy() {
        pollTask?.cancel(false)
        executor.shutdown()
        if (daemonBound) unbindService(daemonConnection)
        super.onDestroy()
    }

    private fun pollTelemetry() {
        val uptimeSec = (System.currentTimeMillis() - startTime) / 1000
        val h = uptimeSec / 3600; val m = (uptimeSec % 3600) / 60; val s = uptimeSec % 60
        val uptimeStr = if (h > 0) "%dh %02dm %02ds".format(h, m, s) else "%02d:%02d".format(m, s)
        val killSwitched = NativeBridge.tkKillSwitch()
        val effectiveEnabled = enabled && !killSwitched
        statusIndicator.setBackgroundColor(ContextCompat.getColor(this, if (effectiveEnabled) android.R.color.holo_green_dark else android.R.color.darker_gray))
        statusText.text = if (effectiveEnabled) "ENABLED" else if (killSwitched) "KILL-SWITCH" else "DISABLED"
        statusText.setTextColor(ContextCompat.getColor(this, if (effectiveEnabled) android.R.color.holo_green_light else android.R.color.darker_gray))
    }

    private fun runSingleBenchmark() {
        appendTerminal("\n> Running arena benchmark (10K ops)...", CYAN)
        btnBenchmark.isEnabled = false
        executor.submit {
            val result = NativeBridge.benchmarkString(10000)
            runOnUiThread { appendTerminal("  $result", GREEN); btnBenchmark.isEnabled = true }
        }
    }

    private fun runFullBenchmarkSuite() {
        if (benchmarkRunning) { appendTerminal("> Benchmark already running", RED); return }
        benchmarkRunning = true; btnRunBenchmarks.isEnabled = false
        appendTerminal("\n+-- TetraKernel Android Benchmark Suite --+", CYAN)
        executor.submit {
            try {
                runOnUiThread { appendTerminal("| Arena (10K alloc/free)...", GRAY) }
                val arenaNs = NativeBridge.tkBenchmarkArena(10000)
                runOnUiThread { appendTerminal("|   %.0f ms (%.1f ns/op)".format(arenaNs / 1_000_000.0, arenaNs / 10000.0), GREEN) }
                runOnUiThread { appendTerminal("| Ring (1K push/pop)...", GRAY) }
                val ringPtr = NativeBridge.tkRingCreate("bench_ring", 65536)
                if (ringPtr != 0L) {
                    val beforeRing = System.nanoTime()
                    for (i in 0 until 1000) { val data = "msg_$i".toByteArray(); NativeBridge.tkRingPush(ringPtr, data, data.size); NativeBridge.tkRingPop(ringPtr, data.size) }
                    val ringNs = System.nanoTime() - beforeRing
                    runOnUiThread { appendTerminal("|   %.0f ms (%.1f ns/op)".format(ringNs / 1_000_000.0, ringNs / 1000.0), GREEN) }
                } else { runOnUiThread { appendTerminal("|   RING CREATE FAILED", RED) } }
                runOnUiThread { appendTerminal("+---------------------------------------+", CYAN); appendTerminal("> Benchmark complete", GREEN) }
            } catch (e: Exception) { runOnUiThread { appendTerminal("|   ERROR: ${e.message}", RED); appendTerminal("+---------------------------------------+", RED) } }
            finally { benchmarkRunning = false; runOnUiThread { btnRunBenchmarks.isEnabled = true } }
        }
    }

    private val daemonConnection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, service: IBinder?) { daemonBound = true }
        override fun onServiceDisconnected(name: ComponentName?) { daemonBound = false }
    }

    private fun toggleDaemon() {
        if (DaemonService.isDaemonRunning()) {
            stopService(Intent(this, DaemonService::class.java)); daemonRunning = false
            appendTerminal("> Daemon stopped", RED)
        } else {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) startForegroundService(Intent(this, DaemonService::class.java))
            else startService(Intent(this, DaemonService::class.java))
            daemonRunning = true; appendTerminal("> Daemon started (foreground service)", GREEN)
        }
        updateButtonStates()
    }

    private fun appendTerminal(text: String, color: ForegroundColorSpan) {
        val ssb = SpannableStringBuilder(text + "\n"); ssb.setSpan(color, 0, text.length, 0)
        terminalView.append(ssb)
        val scroll = terminalView.parent as? ScrollView; scroll?.post { scroll?.fullScroll(View.FOCUS_DOWN) }
    }

    private fun updateButtonStates() {
        btnToggle.text = if (enabled) "Disable" else "Enable"
        btnToggle.setBackgroundColor(ContextCompat.getColor(this, if (enabled) android.R.color.holo_green_dark else android.R.color.darker_gray))
        btnDaemonToggle.text = if (DaemonService.isDaemonRunning()) "Stop Daemon" else "Start Daemon"
    }

    private fun hasNeon(): Boolean = try { File("/proc/cpuinfo").readText().let { it.contains("neon", true) || it.contains("asimd", true) } } catch (e: Exception) { false }
}
