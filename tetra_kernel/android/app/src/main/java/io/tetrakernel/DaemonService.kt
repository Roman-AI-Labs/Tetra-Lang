package io.tetrakernel

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

class DaemonService : Service() {
    companion object {
        const val TAG = "TetraKernelSvc"
        const val CHANNEL_ID = "tetrakernel_daemon"
        const val NOTIFICATION_ID = 9001
        const val ACTION_TOGGLE = "io.tetrakernel.action.TOGGLE"
        const val ACTION_STOP = "io.tetrakernel.action.STOP"
        private var isRunning = false
        fun isDaemonRunning(): Boolean = isRunning
    }
    private val executor = Executors.newSingleThreadScheduledExecutor()
    private var pollTask: ScheduledFuture<*>? = null
    private var startTime: Long = 0L
    private var enabled = true
    private var wakeLock: PowerManager.WakeLock? = null

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
        Log.i(TAG, "DaemonService created")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_TOGGLE -> { enabled = !enabled; Log.i(TAG, "Toggle: enabled=$enabled"); updateNotification(); return START_STICKY }
            ACTION_STOP -> { stopSelf(); return START_NOT_STICKY }
        }
        if (isRunning) return START_STICKY
        isRunning = true
        startTime = System.currentTimeMillis()
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "TetraKernel:Daemon")
        wakeLock?.acquire(4 * 60 * 60 * 1000L)
        updateDaemonState()
        pollTask = executor.scheduleWithFixedDelay({ updateDaemonState() }, 5, 5, TimeUnit.SECONDS)
        startForeground(NOTIFICATION_ID, buildNotification())
        Log.i(TAG, "DaemonService started (foreground)")
        return START_STICKY
    }

    override fun onDestroy() {
        isRunning = false
        pollTask?.cancel(false)
        wakeLock?.release()
        executor.shutdown()
        stopForeground(STOP_FOREGROUND_REMOVE)
        Log.i(TAG, "DaemonService destroyed")
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun updateDaemonState() {
        try {
            if (NativeBridge.tkKillSwitch()) { if (enabled) { enabled = false; Log.w(TAG, "Kill-switch activated") } }
            updateNotification()
        } catch (e: Exception) { Log.e(TAG, "Daemon poll error", e) }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(CHANNEL_ID, "TetraKernel Daemon", NotificationManager.IMPORTANCE_LOW).apply {
                description = "TetraKernel performance layer background service"
                setShowBadge(false)
            }
            (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).createNotificationChannel(channel)
        }
    }

    private fun buildNotification(): Notification {
        val uptimeSec = (System.currentTimeMillis() - startTime) / 1000
        val h = uptimeSec / 3600; val m = (uptimeSec % 3600) / 60; val s = uptimeSec % 60
        val uptimeStr = if (h > 0) "%dh %02dm %02ds".format(h, m, s) else "%02d:%02d".format(m, s)
        val togglePending = PendingIntent.getForegroundService(this, 0, Intent(this, DaemonService::class.java).apply { action = ACTION_TOGGLE }, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val stopPending = PendingIntent.getForegroundService(this, 1, Intent(this, DaemonService::class.java).apply { action = ACTION_STOP }, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val openPending = PendingIntent.getActivity(this, 2, Intent(this, MainActivity::class.java).apply { flags = Intent.FLAG_ACTIVITY_SINGLE_TOP }, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val statusText = if (enabled) "ENABLED" else "DISABLED"
        return Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("TetraKernel $statusText")
            .setContentText("Uptime: $uptimeStr | v${NativeBridge.version}")
            .setSmallIcon(android.R.drawable.ic_menu_compass)
            .setOngoing(true)
            .setContentIntent(openPending)
            .addAction(android.R.drawable.ic_menu_manage, "Toggle", togglePending)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Stop", stopPending)
            .build()
    }

    private fun updateNotification() {
        (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(NOTIFICATION_ID, buildNotification())
    }
}
