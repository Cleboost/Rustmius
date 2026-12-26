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
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.rustmius_mobile.Rustmius
import uniffi.rustmius_mobile.ThemeItem

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SettingsPage(appearance: Appearance, core: Rustmius, modifier: Modifier, themes: () -> Unit, changed: () -> Unit) =
    Column(modifier.imePadding().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
        Section(R.string.appearance)
        val options = listOf(AppTheme.SYSTEM to R.string.theme_system, AppTheme.LIGHT to R.string.theme_light, AppTheme.DARK to R.string.theme_dark)
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
            options.forEachIndexed { i, (theme, label) ->
                SegmentedButton(appearance.theme == theme, { appearance.theme = theme }, SegmentedButtonDefaults.itemShape(i, options.size)) {
                    Text(stringResource(label), maxLines = 1)
                }
            }
        }
        Spacer(Modifier.height(8.dp))
        Entry(stringResource(R.string.terminal_theme), appearance.terminal.name, { Tile(Glyphs.Palette) }, Modifier.clickable(onClick = themes)) {
            Glyph(Glyphs.Next, 20.dp, MaterialTheme.colorScheme.onSurfaceVariant, Modifier.padding(end = 12.dp))
        }
        Entry(
            stringResource(R.string.wallpaper_colors), stringResource(R.string.wallpaper_colors_text), { Tile(Glyphs.Photo) },
            Modifier.toggleable(appearance.wallpaper, role = Role.Switch) { appearance.wallpaper = it },
        ) { Switch(appearance.wallpaper, null, Modifier.padding(end = 12.dp)) }
        Section(R.string.import_title)
        Import(core, changed)
        Section(R.string.sync)
        Sync(core, changed)
        val context = LocalContext.current
        val version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName }
        Text(
            "Rustmius $version", Modifier.padding(20.dp), style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }

@Composable
private fun Import(core: Rustmius, changed: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var message by remember { mutableStateOf<String?>(null) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            message = withContext(Dispatchers.IO) {
                runCatching {
                    val data = checkNotNull(context.contentResolver.openInputStream(uri)).use { it.readBytes() }
                    core.importHosts(data)
                }
            }.fold({ context.getString(R.string.import_result, it.hosts.toInt(), it.keys.toInt(), it.duplicates.toInt(), it.skipped.toInt()) }, ::reason)
            changed()
        }
    }
    Entry(
        stringResource(R.string.import_termius), stringResource(R.string.import_text), { Tile(Glyphs.Import) },
        Modifier.clickable { pick.launch(arrayOf("*/*")) },
    )
    message?.let { Message(it) { message = null } }
}

@Composable
private fun Sync(core: Rustmius, changed: () -> Unit) {
    var token by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var done by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var enabled by remember { mutableStateOf(runCatching { core.syncEnabled() }.getOrDefault(false)) }
    val scope = rememberCoroutineScope()
    fun work(block: () -> Unit) {
        busy = true
        done = false
        error = null
        scope.launch {
            withContext(Dispatchers.IO) { runCatching(block) }.fold({ done = true }) { error = reason(it) }
            enabled = runCatching { core.syncEnabled() }.getOrDefault(false)
            if (enabled) { token = ""; password = "" }
            busy = false
            changed()
        }
    }
    Entry(
        stringResource(if (enabled) R.string.sync_on else R.string.sync_is_off),
        stringResource(if (done) R.string.done else R.string.sync_private), { Tile(if (enabled) Glyphs.Cloud else Glyphs.CloudOff) },
    )
    Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(12.dp)) {
        error?.let { Problem(it) }
        if (enabled) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Button({ work { core.syncNow() } }, enabled = !busy) { Text(stringResource(R.string.sync_now)) }
                OutlinedButton({ work { core.syncDisconnect() } }, enabled = !busy) { Text(stringResource(R.string.sync_off)) }
            }
        } else {
            Text(stringResource(R.string.sync_help), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Field(R.string.token, token, { token = it }, KeyboardType.Password)
            Field(R.string.master, password, { password = it }, KeyboardType.Password)
            Button({ work { core.syncConnect(token, password) } }, enabled = !busy && token.isNotBlank() && password.isNotEmpty()) {
                Text(stringResource(R.string.connect))
            }
        }
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
    }
}

private fun sample(theme: ThemeItem): AnnotatedString = buildAnnotatedString {
    fun put(text: String, color: UInt) = withStyle(SpanStyle(Color(color.toInt()))) { append(text) }
    put("me@server", theme.ansi[2]); put(":", theme.foreground); put("~", theme.ansi[4]); put("$ ls\n", theme.foreground)
    put("src  ", theme.ansi[4]); put("run.sh  ", theme.ansi[2]); put("a.zip\n", theme.ansi[1])
    put("warning: ", theme.ansi[3]); put("2 files\n", theme.foreground)
    put("$ ", theme.foreground); put("█", theme.cursor)
}

@Composable
private fun ThemeTile(theme: ThemeItem, selected: Boolean, choose: () -> Unit) {
    val shape = RoundedCornerShape(16.dp)
    val colors = MaterialTheme.colorScheme
    Column(
        Modifier.clip(shape).background(colors.surfaceContainerHigh)
            .border(if (selected) 2.dp else 1.dp, if (selected) colors.primary else colors.outlineVariant, shape)
            .clickable(role = Role.RadioButton, onClick = choose),
    ) {
        Text(
            sample(theme), Modifier.fillMaxWidth().background(Color(theme.background.toInt())).padding(12.dp),
            fontFamily = FontFamily.Monospace, fontSize = 10.sp, lineHeight = 15.sp, maxLines = 4, softWrap = false,
        )
        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).padding(horizontal = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Text(theme.name, Modifier.weight(1f), style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (selected) Glyph(Glyphs.Check, 18.dp, colors.primary)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ThemeGallery(appearance: Appearance, back: () -> Unit) {
    BackHandler(onBack = back)
    Scaffold(
        topBar = { TopAppBar({ Text(stringResource(R.string.terminal_theme)) }, navigationIcon = { GlyphButton(Glyphs.Back, R.string.back, action = back) }) },
    ) { padding ->
        LazyVerticalGrid(
            GridCells.Adaptive(160.dp), Modifier.padding(padding).fillMaxSize(), contentPadding = PaddingValues(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(appearance.terminalThemes, { it.id }) { theme ->
                ThemeTile(theme, theme.id == appearance.terminal.id) { appearance.terminal = theme }
            }
        }
    }
}
