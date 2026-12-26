package com.rustmius.android

import android.app.Application
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.IBinder
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import uniffi.rustmius_mobile.Downloaded
import uniffi.rustmius_mobile.Files
import uniffi.rustmius_mobile.HostItem
import uniffi.rustmius_mobile.Prompt
import uniffi.rustmius_mobile.Rustmius
import uniffi.rustmius_mobile.Session
import uniffi.rustmius_mobile.SessionListener
import uniffi.rustmius_mobile.Tunnel
import uniffi.rustmius_mobile.TunnelItem

/** Something connected to a server. `version` changes whenever there is something new to draw. */
sealed class Connection(val title: String) : SessionListener {
    val version = MutableStateFlow(0L)
    var reader: Job? = null
    override fun changed() = version.update { it + 1 }

    /** Reads what arrived. Must run even when nothing is on screen, or the server would stall. */
    abstract fun poll()
    abstract fun stop()
    abstract fun prompt(): Prompt?
    abstract fun answerHostKey(trust: Boolean)
    abstract fun answerCredential(secret: String?)
}

class TerminalTab(title: String, val hostId: String) : Connection(title) {
    lateinit var session: Session
    override fun poll() { session.state() }
    override fun stop() = session.disconnect()
    override fun prompt() = session.prompt()
    override fun answerHostKey(trust: Boolean) = session.answerHostKey(trust)
    override fun answerCredential(secret: String?) = session.answerCredential(secret)
}

class TunnelRun(title: String, val tunnelId: String) : Connection(title) {
    lateinit var tunnel: Tunnel
    override fun poll() { tunnel.state() }
    override fun stop() = tunnel.stop()
    override fun prompt() = tunnel.prompt()
    override fun answerHostKey(trust: Boolean) = tunnel.answerHostKey(trust)
    override fun answerCredential(secret: String?) = tunnel.answerCredential(secret)
}

class FilesTab(title: String, private val app: App) : Connection(title) {
    lateinit var files: Files
    /** A message for the user: an error, or that a download was saved. */
    val notice = MutableStateFlow<String?>(null)
    /** Where the download in progress goes once it is complete. */
    private var destination: Uri? = null

    @Synchronized
    override fun poll() {
        // The view is read first: once it is not busy, a finished download is already available.
        val busy = files.view().busy
        files.takeDownload()?.let(::save)
        if (!busy) destination?.let(::discard)
        files.takeError()?.let { notice.value = it }
    }

    override fun stop() {
        files.disconnect()
        poll()
    }
    override fun prompt() = files.prompt()
    override fun answerHostKey(trust: Boolean) = files.answerHostKey(trust)
    override fun answerCredential(secret: String?) = files.answerCredential(secret)

    @Synchronized
    fun download(name: String, to: Uri) {
        destination = to
        files.download(name, app.newTransferFile().path)
    }

    fun upload(from: Uri) = app.background {
        val temp = app.newTransferFile()
        runCatching {
            val name = app.contentResolver.query(from, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { if (it.moveToFirst()) it.getString(0) else null }
            val input = checkNotNull(app.contentResolver.openInputStream(from)) { "Cannot read the file" }
            input.use { source -> temp.outputStream().use { source.copyTo(it) } }
            files.upload(temp.path, name ?: "file")
        }.onFailure {
            temp.delete()
            notice.value = reason(it)
        }
        changed()
    }

    private fun save(download: Downloaded) {
        val temp = File(download.tempPath)
        val to = destination
        destination = null
        runCatching {
            val output = checkNotNull(to?.let { app.contentResolver.openOutputStream(it, "wt") }) { "Cannot write the file" }
            output.use { target -> temp.inputStream().use { it.copyTo(target) } }
        }.onSuccess { notice.value = app.getString(R.string.saved, download.name) }
            .onFailure {
                to?.let(::discard)
                notice.value = reason(it)
            }
        temp.delete()
    }

    /** Removes the empty document Android created for a download that did not finish. */
    private fun discard(uri: Uri) {
        destination = null
        runCatching { DocumentsContract.deleteDocument(app.contentResolver, uri) }
    }
}

class App : Application() {
    val core: Rustmius by lazy { Rustmius.open(filesDir.path, Secrets(this)) }
    val appearance by lazy { Appearance(this) }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val transfers by lazy { File(cacheDir, "transfers") }
    val connections = mutableStateListOf<Connection>()

    /** The connection on screen. Kept here so locking the app does not leave it. */
    var current by mutableStateOf<Connection?>(null)

    override fun onCreate() {
        super.onCreate()
        // Left behind if Android stopped the app during a transfer.
        transfers.deleteRecursively()
    }

    fun newTransferFile(): File {
        transfers.mkdirs()
        return File.createTempFile("transfer", null, transfers)
    }

    fun background(block: () -> Unit) {
        scope.launch { block() }
    }

    /** Call from the main thread while the app is visible, as Android requires. */
    fun openTerminal(host: HostItem): Connection = start(TerminalTab(host.label, host.id)) {
        it.session = core.connect(host.id, 80u, 24u, it)
    }

    fun openFiles(host: HostItem): Connection = start(FilesTab(host.label, this)) {
        it.files = core.openFiles(host.id, it)
    }

    fun startTunnel(item: TunnelItem): Connection {
        tunnel(item.id)?.let(::close)
        return start(TunnelRun(item.label, item.id)) { it.tunnel = core.startTunnel(item.id, it) }
    }

    fun tunnel(id: String) = connections.filterIsInstance<TunnelRun>().find { it.tunnelId == id }

    private fun <T : Connection> start(connection: T, connect: (T) -> Unit): T {
        connect(connection)
        connection.reader = scope.launch { connection.version.collect { connection.poll() } }
        connections.add(connection)
        startForegroundService(Intent(this, SessionService::class.java))
        return connection
    }

    fun close(connection: Connection) {
        connection.reader?.cancel()
        connection.stop()
        connections.remove(connection)
        if (current == connection) current = null
        val service = Intent(this, SessionService::class.java)
        if (connections.isEmpty()) stopService(service) else startService(service)
    }
}

/** Keeps the process, and so its connections, alive while the app is in the background. */
class SessionService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = application as App
        if (intent?.action == CLOSE_ALL) app.connections.toList().forEach(app::close)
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
            .setContentTitle(getString(R.string.sessions_open, app.connections.size))
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, getString(R.string.close_all), close).build())
            .setOngoing(true)
            .build()
        startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        if (app.connections.isEmpty()) stopSelf()
        return START_NOT_STICKY
    }

    private companion object {
        const val CHANNEL = "sessions"
        const val CLOSE_ALL = "close_all"
    }
}
