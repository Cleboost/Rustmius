package com.rustmius.android

import android.Manifest
import androidx.compose.animation.Crossfade
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.rustmius_mobile.*

internal fun reason(e: Throwable) = (e as? MobileException.Failed)?.reason ?: e.toString()

@Composable
fun Main(app: App) {
    var attempt by remember { mutableIntStateOf(0) }
    val core by produceState<Result<Rustmius>?>(null, attempt) {
        value = withContext(Dispatchers.IO) { runCatching { app.core } }
    }
    core?.onSuccess { ready ->
        when (val open = app.current) {
            is TerminalTab -> TerminalScreen(app, ready, open, { app.current = it }) { app.current = null }
            is FilesTab -> FilesScreen(app, open) { app.current = null }
            else -> Home(app, ready) { app.current = it }
        }
    }?.onFailure {
        Column(Modifier.safeDrawingPadding().padding(24.dp), Arrangement.spacedBy(16.dp)) {
            Problem(reason(it))
            Button({ attempt++ }) { Text(stringResource(R.string.retry)) }
        }
    }
}

private class Page(val title: Int, val glyph: String)

private val Pages = listOf(
    Page(R.string.hosts, Glyphs.Server), Page(R.string.tunnels, Glyphs.Tunnel),
    Page(R.string.keys, Glyphs.Key), Page(R.string.settings, Glyphs.Settings),
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Home(app: App, core: Rustmius, open: (Connection) -> Unit) {
    var page by rememberSaveable { mutableIntStateOf(0) }
    var version by remember { mutableIntStateOf(0) }
    var editing by remember { mutableStateOf<HostItem?>(null) }
    var editingTunnel by remember { mutableStateOf<TunnelItem?>(null) }
    var importing by remember { mutableStateOf(false) }
    var themes by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<Pair<String, () -> Unit>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val hosts = remember(version, app.connections.size) { core.hosts() }
    val keys = remember(version) { core.keys() }
    val tunnels = remember(version) { core.tunnels() }
    val notifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    fun attempt(block: () -> Unit) {
        runCatching(block).onFailure { error = reason(it) }
        version++
    }
    fun connect(block: () -> Unit) {
        notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
        attempt(block)
    }
    val newHost = { editing = HostItem("", "", "", 22u, "", HostAuth.Password, false, "", "") }

    editing?.let { host ->
        HostEditor(host, keys, hosts.map { it.group }.filter { it.isNotEmpty() }.distinctBy { it.lowercase() }, { editing = null }) { item, password ->
            core.saveHost(item, password)
            editing = null
            version++
        }
        return
    }
    editingTunnel?.let { tunnel ->
        TunnelEditor(tunnel, hosts, { editingTunnel = null }) {
            core.saveTunnel(it)
            app.tunnel(it.id)?.let(app::close)
            editingTunnel = null
            version++
        }
        return
    }
    if (importing) {
        KeyEditor({ importing = false }) { label, pem, passphrase ->
            core.importKey(label, pem, passphrase)
            importing = false
            version++
        }
        return
    }
    if (themes) {
        ThemeGallery(app.appearance) { themes = false }
        return
    }
    // A bar at the bottom on phones, and a rail at the side where width is plentiful and height is not.
    val wide = LocalConfiguration.current.screenWidthDp >= 600
    val scroll = List(Pages.size) { TopAppBarDefaults.pinnedScrollBehavior() }[page]
    Row(Modifier.background(MaterialTheme.colorScheme.background)) {
        if (wide) NavigationRail(containerColor = MaterialTheme.colorScheme.surfaceContainer) {
            Pages.forEachIndexed { i, item ->
                NavigationRailItem(page == i, { page = i }, { Glyph(item.glyph) }, label = { Text(stringResource(item.title), maxLines = 1) })
            }
        }
        Scaffold(
            // The rail already keeps clear of a camera cutout on its side.
            Modifier.weight(1f).consumeWindowInsets(if (wide) WindowInsets.safeDrawing.only(WindowInsetsSides.Start) else WindowInsets(0))
                .nestedScroll(scroll.nestedScrollConnection),
            topBar = {
                TopAppBar(
                    { Text(stringResource(Pages[page].title), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall) },
                    scrollBehavior = scroll,
                )
            },
            bottomBar = {
                if (!wide) NavigationBar(containerColor = MaterialTheme.colorScheme.surfaceContainer) {
                    Pages.forEachIndexed { i, item ->
                        NavigationBarItem(page == i, { page = i }, { Glyph(item.glyph) }, label = { Text(stringResource(item.title), maxLines = 1) })
                    }
                }
            },
            floatingActionButton = {
                when (page) {
                    0 -> if (hosts.isNotEmpty()) ActionButton(Glyphs.Plus, R.string.add_host, newHost)
                    1 -> if (tunnels.isNotEmpty() && hosts.isNotEmpty()) ActionButton(Glyphs.Plus, R.string.add_tunnel) { editingTunnel = newTunnel(hosts) }
                    2 -> if (keys.isNotEmpty()) ActionButton(Glyphs.Plus, R.string.add_key) { importing = true }
                }
            },
        ) { padding ->
            val modifier = Modifier.widthIn(max = 840.dp).fillMaxSize()
            val space = PaddingValues(bottom = 96.dp)
            Crossfade(page, Modifier.padding(padding).consumeWindowInsets(padding)) { shown ->
                Box(Modifier.fillMaxSize(), Alignment.TopCenter) {
                    when (shown) {
                        0 -> HostsPage(app, hosts, modifier, open, newHost, { connect { open(app.openTerminal(it)) } }, { connect { open(app.openFiles(it)) } }, { editing = it }) { host ->
                            deleting = host.label to { attempt { core.deleteHost(host.id) } }
                        }
                        1 -> LazyColumn(modifier, contentPadding = space) {
                            if (tunnels.isEmpty()) item {
                                Empty(Glyphs.Tunnel, R.string.no_tunnels, if (hosts.isEmpty()) R.string.no_tunnels_hosts else R.string.no_tunnels_text) {
                                    if (hosts.isNotEmpty()) Button({ editingTunnel = newTunnel(hosts) }) { Text(stringResource(R.string.add_tunnel)) }
                                }
                            }
                            items(tunnels, { it.id }) { tunnel ->
                                TunnelRow(
                                    tunnel, hosts.find { it.id == tunnel.hostId }?.label, app.tunnel(tunnel.id), { editingTunnel = tunnel },
                                    {
                                        deleting = tunnel.label to {
                                            app.tunnel(tunnel.id)?.let(app::close)
                                            attempt { core.deleteTunnel(tunnel.id) }
                                        }
                                    },
                                    { app.close(it) },
                                ) { connect { app.startTunnel(tunnel) } }
                            }
                        }
                        2 -> LazyColumn(modifier, contentPadding = space) {
                            if (keys.isEmpty()) item {
                                Empty(Glyphs.Key, R.string.no_keys, R.string.no_keys_text) { Button({ importing = true }) { Text(stringResource(R.string.add_key)) } }
                            }
                            items(keys, { it.id }) { key ->
                                Entry(
                                    key.label, key.fingerprint, { Tile(Glyphs.Key) },
                                    trailing = { Menu(Triple(Glyphs.Trash, R.string.delete) { deleting = key.label to { attempt { core.deleteKey(key.id) } } }) },
                                )
                            }
                        }
                        else -> SettingsPage(app.appearance, core, modifier, { themes = true }) { version++ }
                    }
                }
            }
        }
    }
    app.connections.filterIsInstance<TunnelRun>().firstOrNull {
        it.version.collectAsState().value >= 0 && it.prompt() != null
    }?.let { ConnectionPrompt(it) }
    deleting?.let { (name, action) -> ConfirmDelete(stringResource(R.string.confirm_delete, name), { deleting = null }, action) }
    error?.let { Message(it) { error = null } }
}

private fun newTunnel(hosts: List<HostItem>) = TunnelItem("", "", hosts.first().id, TunnelKind.LOCAL, 8080u, "localhost", 80u, "")

@Composable
private fun HostsPage(
    app: App, hosts: List<HostItem>, modifier: Modifier, open: (Connection) -> Unit, create: () -> Unit,
    connect: (HostItem) -> Unit, files: (HostItem) -> Unit, edit: (HostItem) -> Unit, delete: (HostItem) -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    val shown = hosts.filter { host -> listOf(host.label, host.hostname, host.username, host.group).any { it.contains(query.trim(), true) } }
    val tabs = app.connections.filter { it !is TunnelRun }
    LazyColumn(modifier.imePadding(), contentPadding = PaddingValues(bottom = 96.dp)) {
        if (tabs.isNotEmpty()) item("open") {
            Column {
                LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(tabs) { tab -> OpenCard(app, tab, { open(tab) }) { app.close(tab) } }
                }
                Spacer(Modifier.height(16.dp))
            }
        }
        if (hosts.isEmpty()) item("empty") {
            Empty(Glyphs.Server, R.string.no_hosts, R.string.no_hosts_text) { Button(create) { Text(stringResource(R.string.add_host)) } }
        }
        if (hosts.size > 5) item("search") {
            Search(query) { query = it }
        }
        if (hosts.isNotEmpty() && shown.isEmpty()) item("none") {
            Text(stringResource(R.string.no_results, query), Modifier.padding(24.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        // Hosts come sorted by group, with those without one first.
        shown.groupBy { it.group.lowercase() }.forEach { (group, members) ->
        if (group.isNotEmpty()) item("group $group") {
            Text(
                members.first().group, Modifier.animateItem().padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 4.dp).semantics { heading() },
                style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        items(members, { it.id }) { host ->
            Entry(
                host.label, "${host.username}@${host.hostname}" + if (host.port == 22u.toUShort()) "" else ":${host.port}",
                { HostTile(host.os) }, Modifier.animateItem().clickable { connect(host) },
            ) {
                GlyphButton(Glyphs.Folder, R.string.files, MaterialTheme.colorScheme.onSurfaceVariant) { files(host) }
                Menu(Triple(Glyphs.Pencil, R.string.edit) { edit(host) }, Triple(Glyphs.Trash, R.string.delete) { delete(host) })
            }
        }
        }
    }
}

@Composable
private fun Search(query: String, change: (String) -> Unit) = TextField(
    query, change, Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 8.dp),
    placeholder = { Text(stringResource(R.string.search_hosts)) },
    leadingIcon = { Glyph(Glyphs.Search, 20.dp) },
    trailingIcon = if (query.isEmpty()) null else { { GlyphButton(Glyphs.Close, R.string.clear) { change("") } } },
    singleLine = true, shape = CircleShape,
    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri),
    colors = TextFieldDefaults.colors(
        focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh, unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
        focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent,
    ),
)

/** An open connection. Terminals show what is on their screen right now. */
@Composable
private fun OpenCard(app: App, tab: Connection, open: () -> Unit, close: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(16.dp)
    val version by tab.version.collectAsState()
    val state = remember(tab, version) { if (tab is FilesTab) tab.files.view().state else (tab as TerminalTab).session.state() }
    Column(Modifier.width(236.dp).clip(shape).background(colors.surfaceContainerHigh).border(1.dp, colors.outlineVariant, shape).clickable(onClick = open)) {
        when (tab) {
            is TerminalTab -> TerminalPreview(tab.session, app.appearance.terminal, version, Modifier.fillMaxWidth().height(112.dp))
            is FilesTab -> {
                val view = remember(version) { tab.files.view() }
                Column(Modifier.fillMaxWidth().height(112.dp).padding(16.dp), Arrangement.SpaceBetween) {
                    Glyph(Glyphs.Folder, 32.dp, colors.primary)
                    Text(
                        view.transfer?.name ?: view.path, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                        color = colors.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.StartEllipsis,
                    )
                }
            }
            is TunnelRun -> {}
        }
        Row(Modifier.padding(start = 16.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Dot(stateColor(state))
            Text(tab.title, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            GlyphButton(Glyphs.Close, R.string.close, colors.onSurfaceVariant, action = close)
        }
    }
}

@Composable
internal fun stateColor(state: SessionState) = when (state) {
    is SessionState.Connected -> MaterialTheme.colorScheme.tertiary
    is SessionState.Connecting -> MaterialTheme.colorScheme.outline
    is SessionState.Closed -> MaterialTheme.colorScheme.error
}

@Composable
private fun HostEditor(host: HostItem, keys: List<KeyItem>, groups: List<String>, dismiss: () -> Unit, save: (HostItem, String?) -> Unit) {
    var label by remember { mutableStateOf(host.label) }
    var address by remember { mutableStateOf(host.hostname) }
    var port by remember { mutableStateOf(host.port.toString()) }
    var user by remember { mutableStateOf(host.username) }
    var password by remember { mutableStateOf("") }
    var auth by remember { mutableStateOf(host.auth) }
    var group by remember { mutableStateOf(host.group) }
    Editor(if (host.id.isEmpty()) R.string.add_host else R.string.edit_host, dismiss, {
        save(
            host.copy(label = label, hostname = address, port = port.toUShortOrNull() ?: 0u, username = user, auth = auth, group = group),
            password.ifEmpty { null },
        )
    }) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Field(R.string.address, address, { address = it }, KeyboardType.Uri, modifier = Modifier.weight(1f), glyph = Glyphs.World)
            Field(R.string.port, port, { port = it }, KeyboardType.Number, modifier = Modifier.width(96.dp))
        }
        Field(R.string.user, user, { user = it })
        Field(R.string.name_optional, label, { label = it }, KeyboardType.Text)
        Field(R.string.group_optional, group, { group = it }, KeyboardType.Text, glyph = Glyphs.Folder)
        val others = groups.filter { !it.equals(group.trim(), true) }
        if (others.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            others.forEach { name -> SuggestionChip({ group = name }, { Text(name, maxLines = 1, overflow = TextOverflow.Ellipsis) }) }
        }
        Text(stringResource(R.string.auth), Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleMedium)
        if (host.auth == HostAuth.Unavailable) {
            Choice(auth == HostAuth.Unavailable, stringResource(R.string.unavailable), { Glyph(Glyphs.Alert) }) { auth = HostAuth.Unavailable }
        }
        Choice(auth == HostAuth.Password, stringResource(R.string.password), { Glyph(Glyphs.Lock) }) { auth = HostAuth.Password }
        if (auth == HostAuth.Password) {
            Field(if (host.hasPassword) R.string.password_keep else R.string.password_ask, password, { password = it }, KeyboardType.Password)
        }
        keys.forEach { key ->
            val option = HostAuth.Key(key.id)
            Choice(auth == option, key.label, { Glyph(Glyphs.Key) }) { auth = option }
        }
        if (keys.isEmpty()) Text(stringResource(R.string.keys_hint), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun KeyEditor(dismiss: () -> Unit, save: (String, String, String) -> Unit) {
    var label by remember { mutableStateOf("") }
    var pem by remember { mutableStateOf("") }
    var passphrase by remember { mutableStateOf("") }
    Editor(R.string.add_key, dismiss, { save(label, pem, passphrase) }) {
        Text(stringResource(R.string.key_help), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Field(R.string.name, label, { label = it }, KeyboardType.Text)
        Field(R.string.private_key, pem, { pem = it }, KeyboardType.Password, 8)
        Field(R.string.passphrase, passphrase, { passphrase = it }, KeyboardType.Password)
    }
}
