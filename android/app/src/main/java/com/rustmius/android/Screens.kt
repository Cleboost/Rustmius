package com.rustmius.android

import android.Manifest
import android.content.ClipboardManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.rustmius_mobile.*

private fun reason(e: Throwable) = (e as? MobileException.Failed)?.reason ?: e.toString()

@Composable
fun Main(app: App) {
    var attempt by remember { mutableIntStateOf(0) }
    val core by produceState<Result<Rustmius>?>(null, attempt) {
        value = withContext(Dispatchers.IO) { runCatching { app.core } }
    }
    var current by remember { mutableStateOf<Tab?>(null) }
    if (current !in app.tabs) current = null
    core?.onSuccess { ready ->
        current?.let { TerminalScreen(app, ready, it) { current = null } }
            ?: Home(app, ready) { current = it }
    }?.onFailure {
        Column(Modifier.safeDrawingPadding().padding(24.dp), Arrangement.spacedBy(16.dp)) {
            Text(reason(it))
            Button({ attempt++ }) { Text(stringResource(R.string.retry)) }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Home(app: App, core: Rustmius, open: (Tab) -> Unit) {
    var page by remember { mutableIntStateOf(0) }
    var version by remember { mutableIntStateOf(0) }
    var editing by remember { mutableStateOf<HostItem?>(null) }
    var importing by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<Pair<String, () -> Unit>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val hosts = remember(version) { core.hosts() }
    val keys = remember(version) { core.keys() }
    val notifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    fun attempt(block: () -> Unit) {
        runCatching(block).onFailure { error = reason(it) }
        version++
    }
    val titles = listOf(R.string.hosts, R.string.keys, R.string.sync)
    Scaffold(
        topBar = {
            Column(Modifier.statusBarsPadding()) {
                PrimaryTabRow(page) {
                    titles.forEachIndexed { i, title ->
                        Tab(page == i, { page = i }, text = { Text(stringResource(title)) })
                    }
                }
            }
        },
        floatingActionButton = {
            when (page) {
                0 -> ExtendedFloatingActionButton({
                    editing = HostItem("", "", "", 22u, "", HostAuth.Password, false)
                }) { Text(stringResource(R.string.add_host)) }
                1 -> ExtendedFloatingActionButton({ importing = true }) { Text(stringResource(R.string.add_key)) }
            }
        },
    ) { padding ->
        when (page) {
            0 -> LazyColumn(Modifier.padding(padding).fillMaxSize(), contentPadding = PaddingValues(bottom = 96.dp)) {
                items(app.tabs.toList()) { tab ->
                    ListItem(
                        { Text(tab.title) },
                        Modifier.clickable { open(tab) },
                        leadingContent = { Text(">_", color = MaterialTheme.colorScheme.primary) },
                        trailingContent = { TextButton({ app.close(tab) }) { Text(stringResource(R.string.close)) } },
                    )
                }
                if (app.tabs.isNotEmpty()) item { HorizontalDivider() }
                if (hosts.isEmpty()) item { Text(stringResource(R.string.no_hosts), Modifier.padding(24.dp)) }
                items(hosts, { it.id }) { host ->
                    ListItem(
                        { Text(host.label) },
                        Modifier.clickable {
                            notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
                            attempt { open(app.open(host)) }
                        },
                        supportingContent = { Text("${host.username}@${host.hostname}:${host.port}") },
                        trailingContent = { TextButton({ editing = host }) { Text(stringResource(R.string.edit)) } },
                    )
                }
            }
            1 -> LazyColumn(Modifier.padding(padding).fillMaxSize(), contentPadding = PaddingValues(bottom = 96.dp)) {
                if (keys.isEmpty()) item { Text(stringResource(R.string.no_keys), Modifier.padding(24.dp)) }
                items(keys, { it.id }) { key ->
                    ListItem(
                        { Text(key.label) },
                        supportingContent = { Text(key.fingerprint) },
                        trailingContent = {
                            TextButton({ deleting = key.label to { attempt { core.deleteKey(key.id) } } }) {
                                Text(stringResource(R.string.delete))
                            }
                        },
                    )
                }
            }
            else -> SyncPage(core, Modifier.padding(padding)) { version++ }
        }
    }
    editing?.let { host ->
        HostDialog(host, keys, { editing = null }, {
            editing = null
            deleting = host.label to { attempt { core.deleteHost(host.id) } }
        }) { item, password ->
            core.saveHost(item, password)
            editing = null
            version++
        }
    }
    if (importing) KeyDialog({ importing = false }) { label, pem, passphrase ->
        core.importKey(label, pem, passphrase)
        importing = false
        version++
    }
    deleting?.let { (name, action) ->
        AlertDialog(
            { deleting = null },
            { TextButton({ deleting = null; action() }) { Text(stringResource(R.string.delete)) } },
            dismissButton = { TextButton({ deleting = null }) { Text(stringResource(R.string.cancel)) } },
            text = { Text(stringResource(R.string.confirm_delete, name)) },
        )
    }
    error?.let { Message(it) { error = null } }
}

@Composable
private fun Message(text: String, dismiss: () -> Unit) = AlertDialog(
    dismiss, { TextButton(dismiss) { Text(stringResource(R.string.close)) } }, text = { Text(text) },
)

@Composable
private fun Field(
    label: Int, value: String, change: (String) -> Unit,
    type: KeyboardType = KeyboardType.Ascii, lines: Int = 1,
) = OutlinedTextField(
    value, change, Modifier.fillMaxWidth(),
    label = { Text(stringResource(label)) },
    singleLine = lines == 1, maxLines = lines,
    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = type),
    visualTransformation = if (type == KeyboardType.Password && lines == 1) PasswordVisualTransformation() else VisualTransformation.None,
)

/** A form whose save action may fail; the error is shown without losing what was typed. */
@Composable
private fun Form(
    title: Int, dismiss: () -> Unit, save: () -> Unit,
    extra: @Composable () -> Unit = {}, content: @Composable ColumnScope.() -> Unit,
) {
    var error by remember { mutableStateOf<String?>(null) }
    AlertDialog(
        dismiss,
        { TextButton({ runCatching(save).onFailure { error = reason(it) } }) { Text(stringResource(R.string.save)) } },
        dismissButton = {
            extra()
            TextButton(dismiss) { Text(stringResource(R.string.cancel)) }
        },
        title = { Text(stringResource(title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                content()
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
    )
}

@Composable
private fun HostDialog(
    host: HostItem, keys: List<KeyItem>, dismiss: () -> Unit, delete: () -> Unit,
    save: (HostItem, String?) -> Unit,
) {
    var label by remember { mutableStateOf(host.label) }
    var address by remember { mutableStateOf(host.hostname) }
    var port by remember { mutableStateOf(host.port.toString()) }
    var user by remember { mutableStateOf(host.username) }
    var password by remember { mutableStateOf("") }
    var auth by remember { mutableStateOf(host.auth) }
    val new = host.id.isEmpty()
    Form(if (new) R.string.add_host else R.string.edit_host, dismiss, {
        save(
            host.copy(label = label, hostname = address, port = port.toUShortOrNull() ?: 0u, username = user, auth = auth),
            password.ifEmpty { null },
        )
    }, { if (!new) TextButton(delete) { Text(stringResource(R.string.delete)) } }) {
        Field(R.string.name, label, { label = it }, KeyboardType.Text)
        Field(R.string.address, address, { address = it }, KeyboardType.Uri)
        Field(R.string.port, port, { port = it }, KeyboardType.Number)
        Field(R.string.user, user, { user = it })
        Text(stringResource(R.string.auth))
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            if (host.auth == HostAuth.Unavailable) {
                FilterChip(auth == HostAuth.Unavailable, { auth = HostAuth.Unavailable }, { Text(stringResource(R.string.unavailable)) })
            }
            FilterChip(auth == HostAuth.Password, { auth = HostAuth.Password }, { Text(stringResource(R.string.password)) })
            keys.forEach { key ->
                val option = HostAuth.Key(key.id)
                FilterChip(auth == option, { auth = option }, { Text(key.label) })
            }
        }
        if (auth == HostAuth.Password) {
            Field(if (host.hasPassword) R.string.password_keep else R.string.password, password, { password = it }, KeyboardType.Password)
        }
    }
}

@Composable
private fun KeyDialog(dismiss: () -> Unit, save: (String, String, String) -> Unit) {
    var label by remember { mutableStateOf("") }
    var pem by remember { mutableStateOf("") }
    var passphrase by remember { mutableStateOf("") }
    Form(R.string.add_key, dismiss, { save(label, pem, passphrase) }) {
        Field(R.string.name, label, { label = it }, KeyboardType.Text)
        Field(R.string.private_key, pem, { pem = it }, KeyboardType.Password, 6)
        Field(R.string.passphrase, passphrase, { passphrase = it }, KeyboardType.Password)
    }
}

@Composable
private fun SyncPage(core: Rustmius, modifier: Modifier, changed: () -> Unit) {
    var token by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf<String?>(null) }
    var enabled by remember { mutableStateOf(runCatching { core.syncEnabled() }.getOrDefault(false)) }
    val scope = rememberCoroutineScope()
    val done = stringResource(R.string.done)
    fun work(block: () -> Unit) {
        busy = true
        status = null
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching(block) }
            status = result.fold({ done }, ::reason)
            enabled = runCatching { core.syncEnabled() }.getOrDefault(false)
            if (enabled) { token = ""; password = "" }
            busy = false
            changed()
        }
    }
    Column(modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(16.dp), Arrangement.spacedBy(12.dp)) {
        if (enabled) {
            Text(stringResource(R.string.sync_on))
            Button({ work { core.syncNow() } }, enabled = !busy) { Text(stringResource(R.string.sync_now)) }
            OutlinedButton({ work { core.syncDisconnect() } }, enabled = !busy) { Text(stringResource(R.string.sync_off)) }
        } else {
            Text(stringResource(R.string.sync_help))
            Field(R.string.token, token, { token = it }, KeyboardType.Password)
            Field(R.string.master, password, { password = it }, KeyboardType.Password)
            Button({ work { core.syncConnect(token, password) } }, enabled = !busy && token.isNotBlank() && password.isNotEmpty()) {
                Text(stringResource(R.string.connect))
            }
        }
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        status?.let { Text(it) }
    }
}

@Composable
private fun TerminalScreen(app: App, core: Rustmius, tab: Tab, back: () -> Unit) {
    val context = LocalContext.current
    val version by tab.version.collectAsState()
    val state = remember(version) { tab.session.state() }
    var answered by remember { mutableIntStateOf(0) }
    val prompt = remember(version, answered) { tab.session.prompt() }
    var ctrl by remember { mutableStateOf(false) }
    var alt by remember { mutableStateOf(false) }
    var snippets by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val multiline = stringResource(R.string.multiline)
    BackHandler(onBack = back)
    Column(Modifier.fillMaxSize().safeDrawingPadding()) {
        when (state) {
            is SessionState.Connecting -> LinearProgressIndicator(Modifier.fillMaxWidth())
            is SessionState.Closed -> Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), Arrangement.SpaceBetween) {
                Text(state.error ?: stringResource(R.string.closed), Modifier.weight(1f).padding(vertical = 12.dp), color = MaterialTheme.colorScheme.error)
                TextButton({ app.close(tab) }) { Text(stringResource(R.string.close)) }
            }
            else -> {}
        }
        key(tab) {
            AndroidView(
                { TerminalView(it, tab.session).apply { post { showKeyboard() } } },
                Modifier.weight(1f).fillMaxWidth(),
                update = { view ->
                    view.takeModifiers = { (ctrl to alt).also { ctrl = false; alt = false } }
                    if (version >= 0) view.invalidate()
                },
            )
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
            @Composable
            fun Press(label: String, key: Key) = TextButton({ tab.session.press(key) }) { Text(label) }
            Press("Esc", Key.ESCAPE)
            Press("Tab", Key.TAB)
            FilterChip(ctrl, { ctrl = !ctrl }, { Text("Ctrl") })
            Spacer(Modifier.width(4.dp))
            FilterChip(alt, { alt = !alt }, { Text("Alt") })
            Press("←", Key.LEFT)
            Press("↓", Key.DOWN)
            Press("↑", Key.UP)
            Press("→", Key.RIGHT)
            TextButton({
                val clip = context.getSystemService(ClipboardManager::class.java).primaryClip
                clip?.getItemAt(0)?.coerceToText(context)?.let { tab.session.paste(it.toString()) }
            }) { Text(stringResource(R.string.paste)) }
            TextButton({ snippets = true }) { Text(stringResource(R.string.snippets)) }
            Press("Home", Key.HOME)
            Press("End", Key.END)
            Press("PgUp", Key.PAGE_UP)
            Press("PgDn", Key.PAGE_DOWN)
        }
    }
    prompt?.let {
        PromptDialog(it, { trust ->
            runCatching { tab.session.answerHostKey(trust) }.onFailure { e -> error = reason(e) }
            answered++
        }, { secret ->
            tab.session.answerCredential(secret)
            answered++
        })
    }
    if (snippets) AlertDialog(
        { snippets = false },
        { TextButton({ snippets = false }) { Text(stringResource(R.string.close)) } },
        title = { Text(stringResource(R.string.snippets)) },
        text = {
            LazyColumn {
                items(core.snippets()) { snippet ->
                    ListItem({ Text(snippet.label) }, supportingContent = {
                        Column {
                            Text(snippet.command, maxLines = 3)
                            Row {
                                TextButton({
                                    snippets = false
                                    if (!tab.session.insertCommand(snippet.command, false)) error = multiline
                                }) { Text(stringResource(R.string.insert)) }
                                TextButton({
                                    snippets = false
                                    tab.session.insertCommand(snippet.command, true)
                                }) { Text(stringResource(R.string.run)) }
                            }
                        }
                    })
                }
            }
        },
    )
    error?.let { Message(it) { error = null } }
}

@Composable
private fun PromptDialog(prompt: Prompt, trust: (Boolean) -> Unit, secret: (String?) -> Unit) {
    if (prompt is Prompt.HostKey) {
        val old = prompt.oldFingerprint
        AlertDialog(
            {},
            { TextButton({ trust(true) }) { Text(stringResource(R.string.trust)) } },
            dismissButton = { TextButton({ trust(false) }) { Text(stringResource(R.string.cancel)) } },
            title = {
                Text(
                    stringResource(if (old == null) R.string.trust_title else R.string.trust_changed),
                    color = if (old == null) androidx.compose.ui.graphics.Color.Unspecified else MaterialTheme.colorScheme.error,
                )
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    old?.let { Text(stringResource(R.string.trust_changed_text, it)) }
                    Text("${prompt.host}:${prompt.port}\n${prompt.algorithm}\n${prompt.fingerprint}")
                }
            },
        )
        return
    }
    var value by remember(prompt) { mutableStateOf("") }
    val title = when (prompt) {
        is Prompt.Password -> "${prompt.username}@${prompt.host}"
        is Prompt.Passphrase -> prompt.key
        else -> ""
    }
    AlertDialog(
        {},
        { TextButton({ secret(value) }) { Text(stringResource(R.string.connect)) } },
        dismissButton = { TextButton({ secret(null) }) { Text(stringResource(R.string.cancel)) } },
        title = { Text(title) },
        text = {
            Field(if (prompt is Prompt.Password) R.string.password else R.string.passphrase, value, { value = it }, KeyboardType.Password)
        },
    )
}
