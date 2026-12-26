package com.rustmius.android

import android.app.Application
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import androidx.compose.runtime.mutableStateListOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import uniffi.rustmius_mobile.HostItem
import uniffi.rustmius_mobile.Rustmius
import uniffi.rustmius_mobile.Session
import uniffi.rustmius_mobile.SessionListener

/** An open terminal. `version` changes whenever there is something new to draw. */
class Tab(val title: String, val hostId: String) : SessionListener {
    val version = MutableStateFlow(0L)
    lateinit var session: Session
    var reader: Job? = null
    override fun changed() = version.update { it + 1 }
}

class App : Application() {
    val core: Rustmius by lazy { Rustmius.open(filesDir.path, Secrets(this)) }
    private val scope = CoroutineScope(Dispatchers.Default)
    val tabs = mutableStateListOf<Tab>()

    /** Call from the main thread while the app is visible, as Android requires. */
    fun open(host: HostItem): Tab {
        val tab = Tab(host.label, host.id)
        tab.session = core.connect(host.id, 80u, 24u, tab)
        // Output must be read even when nothing is on screen, or the server would stall.
        tab.reader = scope.launch { tab.version.collect { tab.session.state() } }
        tabs.add(tab)
        startForegroundService(Intent(this, SessionService::class.java))
        return tab
    }

    fun close(tab: Tab) {
        tab.reader?.cancel()
        tab.session.close()
        tabs.remove(tab)
        val service = Intent(this, SessionService::class.java)
        if (tabs.isEmpty()) stopService(service) else startService(service)
    }
}

/** Keeps the process, and so its connections, alive while the app is in the background. */
class SessionService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = application as App
        if (intent?.action == CLOSE_ALL) app.tabs.toList().forEach(app::close)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "SSH", NotificationManager.IMPORTANCE_LOW),
        )
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val close = PendingIntent.getService(
            this, 1, Intent(this, SessionService::class.java).setAction(CLOSE_ALL),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(getString(R.string.sessions_open, app.tabs.size))
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, getString(R.string.close_all), close).build())
            .setOngoing(true)
            .build()
        startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        if (app.tabs.isEmpty()) stopSelf()
        return START_NOT_STICKY
    }

    private companion object {
        const val CHANNEL = "sessions"
        const val CLOSE_ALL = "close_all"
    }
}
