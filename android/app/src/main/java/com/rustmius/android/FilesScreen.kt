package com.rustmius.android

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.window.DialogProperties
import uniffi.rustmius_mobile.RemoteFile
import uniffi.rustmius_mobile.SessionState

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FilesScreen(app: App, tab: FilesTab, back: () -> Unit) {
    val version by tab.version.collectAsState()
    var acted by remember { mutableIntStateOf(0) }
    val view = remember(version, acted) { tab.files.view() }
    val notice by tab.notice.collectAsState()
    var menu by remember { mutableStateOf<RemoteFile?>(null) }
    var renaming by remember { mutableStateOf<RemoteFile?>(null) }
    var deleting by remember { mutableStateOf<RemoteFile?>(null) }
    var creating by remember { mutableStateOf(false) }
    // Survives Android recreating the screen while the system file picker is open.
    var downloading by rememberSaveable { mutableStateOf<String?>(null) }
    fun act(block: () -> Unit) {
        block()
        acted++
    }
    val upload = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri?.let(tab::upload)
    }
    val download = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val name = downloading
        downloading = null
        if (uri != null && name != null) act { tab.download(name, uri) }
    }
    val ready = view.state is SessionState.Connected && !view.busy
    BackHandler { if (!ready || !tab.files.up()) back() else acted++ }
    val snackbar = remember { SnackbarHostState() }
    LaunchedEffect(notice) {
        notice?.let {
            tab.notice.value = null
            snackbar.showSnackbar(it, withDismissAction = true, duration = SnackbarDuration.Long)
        }
    }
    val colors = MaterialTheme.colorScheme
    Scaffold(
        topBar = {
            TopAppBar(
                {
                    Column {
                        Text(tab.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            view.path.ifEmpty { stringResource(R.string.connecting) }, style = MaterialTheme.typography.bodySmall,
                            color = colors.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.StartEllipsis,
                        )
                    }
                },
                navigationIcon = { GlyphButton(Glyphs.Back, R.string.back, action = back) },
                actions = {
                    GlyphButton(Glyphs.Refresh, R.string.refresh, enabled = ready) { act { tab.files.refresh() } }
                    GlyphButton(Glyphs.FolderPlus, R.string.new_folder, enabled = ready) { creating = true }
                    GlyphButton(Glyphs.Disconnect, R.string.disconnect) { app.close(tab) }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
        floatingActionButton = {
            if (ready) ActionButton(Glyphs.Upload, R.string.upload) { upload.launch(arrayOf("*/*")) }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            (view.state as? SessionState.Closed)?.let { Problem(it.error ?: stringResource(R.string.closed), Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) }
            val transfer = view.transfer
            if (transfer != null) Row(
                Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp).clip(RoundedCornerShape(16.dp)).background(colors.surfaceContainerHigh).padding(start = 16.dp),
                Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
            ) {
                val part = if (transfer.total > 0u) (transfer.done.toDouble() / transfer.total.toDouble()).toFloat() else null
                Glyph(if (transfer.upload) Glyphs.Upload else Glyphs.Download, 20.dp, colors.primary)
                Column(Modifier.weight(1f).padding(vertical = 12.dp), Arrangement.spacedBy(8.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(transfer.name, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                        part?.let { Text("${(it * 100).toInt()} %", style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant) }
                    }
                    if (part != null) LinearProgressIndicator({ part }, Modifier.fillMaxWidth()) else LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                GlyphButton(Glyphs.Close, R.string.cancel) { tab.files.cancelTransfer() }
            } else if (view.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(bottom = 96.dp)) {
                if (view.path.isNotEmpty() && view.path != "/") item {
                    Entry(stringResource(R.string.parent_folder), null, { Tile(Glyphs.FolderUp, tint = colors.onSurfaceVariant, fill = colors.surfaceContainerHigh) }, Modifier.clickable(ready) { act { tab.files.up() } }, titleColor = colors.onSurfaceVariant)
                }
                if (ready && view.files.isEmpty()) item {
                    Text(stringResource(R.string.empty_folder), Modifier.padding(24.dp), color = colors.onSurfaceVariant)
                }
                items(view.files, { it.name }) { file ->
                    Entry(
                        file.name, file.details,
                        { if (file.isDir) Tile(Glyphs.Folder) else Tile(fileGlyph(file.name), tint = colors.onSurfaceVariant, fill = colors.surfaceContainerHigh) },
                        Modifier.clickable(ready) { if (file.isDir) act { tab.files.enter(file.name) } else menu = file },
                    ) { GlyphButton(Glyphs.More, R.string.more, colors.onSurfaceVariant, ready) { menu = file } }
                }
            }
        }
    }
    menu?.let { file ->
        ModalBottomSheet({ menu = null }) {
            Entry(file.name, file.details, { if (file.isDir) Tile(Glyphs.Folder) else Tile(fileGlyph(file.name)) })
            HorizontalDivider(Modifier.padding(vertical = 8.dp), color = colors.outlineVariant)
            @Composable
            fun Action(glyph: String, label: Int, color: Color = colors.onSurface, action: () -> Unit) = Row(
                Modifier.fillMaxWidth().clickable { menu = null; action() }.padding(horizontal = 24.dp, vertical = 16.dp), Arrangement.spacedBy(20.dp),
            ) {
                Glyph(glyph, 24.dp, color)
                Text(stringResource(label), color = color, style = MaterialTheme.typography.bodyLarge)
            }
            if (!file.isDir) Action(Glyphs.Download, R.string.download) {
                downloading = file.name
                download.launch(file.name)
            }
            Action(Glyphs.Pencil, R.string.rename) { renaming = file }
            Action(Glyphs.Trash, R.string.delete, colors.error) { deleting = file }
            Spacer(Modifier.height(12.dp))
        }
    }
    renaming?.let { file ->
        NameDialog(R.string.rename, file.name, { renaming = null }) {
            tab.files.rename(file.name, it)
            renaming = null
            acted++
        }
    }
    if (creating) NameDialog(R.string.new_folder, "", { creating = false }) {
        tab.files.createFolder(it)
        creating = false
        acted++
    }
    deleting?.let { file ->
        ConfirmDelete(stringResource(if (file.isDir) R.string.confirm_delete_folder else R.string.confirm_delete, file.name), { deleting = null }) {
            act { tab.files.delete(file.name, file.isDir) }
        }
    }
    ConnectionPrompt(tab)
}

private fun fileGlyph(name: String) = when (name.substringAfterLast('.', "").lowercase()) {
    "txt", "md", "log", "pdf", "doc", "docx", "csv" -> Glyphs.FileText
    "zip", "gz", "tgz", "xz", "bz2", "zst", "tar", "7z", "rar", "deb", "rpm" -> Glyphs.FileZip
    "png", "jpg", "jpeg", "gif", "webp", "svg", "heic" -> Glyphs.Photo
    "sh", "py", "js", "ts", "rs", "go", "c", "h", "cpp", "java", "kt", "php", "rb", "html", "css", "json", "yml", "yaml", "toml", "conf", "ini", "env", "sql", "xml" -> Glyphs.FileCode
    else -> Glyphs.File
}

@Composable
private fun NameDialog(title: Int, initial: String, dismiss: () -> Unit, save: (String) -> Unit) {
    var name by remember { mutableStateOf(initial) }
    var error by remember { mutableStateOf<String?>(null) }
    AlertDialog(
        dismiss,
        { Button({ runCatching { save(name) }.onFailure { error = reason(it) } }) { Text(stringResource(R.string.save)) } },
        Modifier.imePadding(), properties = DialogProperties(decorFitsSystemWindows = false),
        dismissButton = { TextButton(dismiss) { Text(stringResource(R.string.cancel)) } },
        title = { Text(stringResource(title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Field(R.string.name, name, { name = it }, KeyboardType.Text)
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
            }
        },
    )
}
