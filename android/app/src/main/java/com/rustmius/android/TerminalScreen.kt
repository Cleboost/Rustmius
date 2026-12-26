package com.rustmius.android

import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay
import uniffi.rustmius_mobile.*

/** A small picture of a terminal, following its cursor. */
@Composable
internal fun TerminalPreview(session: Session, theme: ThemeItem, version: Long, modifier: Modifier) {
    val painter = remember { TerminalPainter() }
    val screen = remember(session, theme, version) { session.screen(theme.id) }
    Canvas(modifier.background(Color(theme.background.toInt())).clipToBounds()) {
        painter.textSize = 7.5.dp.toPx()
        val margin = 10.dp.toPx()
        val rows = ((size.height - 2 * margin) / painter.cellHeight).toInt()
        val skipped = (screen.cursorRow.toInt() - rows + 1).coerceAtLeast(0)
        drawIntoCanvas {
            it.nativeCanvas.translate(margin, margin - skipped * painter.cellHeight)
            painter.draw(it.nativeCanvas, screen, theme)
        }
    }
}

@Composable
internal fun TerminalScreen(app: App, core: Rustmius, tab: TerminalTab, open: (Connection) -> Unit, back: () -> Unit) {
    val context = LocalContext.current
    val keyboard = LocalSoftwareKeyboardController.current
    val version by tab.version.collectAsState()
    val state = remember(version) { tab.session.state() }
    val theme = app.appearance.terminal
    var view by remember { mutableStateOf<TerminalView?>(null) }
    var selected by remember { mutableStateOf(false) }
    var scrolled by remember { mutableStateOf(false) }
    var ctrl by remember { mutableStateOf(false) }
    var alt by remember { mutableStateOf(false) }
    var snippets by remember { mutableStateOf(false) }
    var themes by remember { mutableStateOf(false) }
    var searching by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    if (themes) {
        ThemeGallery(app.appearance) { themes = false }
        return
    }
    val stopSearching = { searching = false; view?.showKeyboard(); Unit }
    BackHandler { if (searching) stopSearching() else back() }
    DisposableEffect(Unit) { onDispose { keyboard?.hide() } }
    // New output over the selected text removes the selection: do not offer to copy nothing.
    LaunchedEffect(version, selected) { if (selected && tab.session.selectedText() == null) view?.clearSelection() }
    // The whole screen takes the terminal's colours, whatever the app's theme.
    val background = Color(theme.background.toInt())
    val foreground = Color(theme.foreground.toInt())
    val raised = foreground.copy(alpha = 0.10f).compositeOver(background)
    SystemBars(background.luminance() < 0.4f, MaterialTheme.colorScheme.background.luminance() < 0.4f)
    CompositionLocalProvider(LocalContentColor provides foreground) {
        Column(Modifier.fillMaxSize().background(background).safeDrawingPadding()) {
            if (searching) FindBar(foreground, stopSearching) { text, older -> view?.find(text, older) ?: false }
            else Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphButton(Glyphs.Back, R.string.back, action = back)
                HostTile(remember(version) { core.hosts().find { it.id == tab.hostId }?.os ?: "" }, 32.dp)
                Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    Text(tab.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        stringResource(
                            when (state) {
                                is SessionState.Connecting -> R.string.connecting
                                is SessionState.Connected -> R.string.connected
                                is SessionState.Closed -> R.string.closed
                            },
                        ),
                        style = MaterialTheme.typography.labelSmall, color = foreground.copy(alpha = 0.72f),
                    )
                }
                GlyphButton(Glyphs.Folder, R.string.files) {
                    runCatching { core.hosts().first { it.id == tab.hostId }.let(app::openFiles) }.onSuccess(open).onFailure { error = reason(it) }
                }
                GlyphButton(Glyphs.Snippet, R.string.snippets) { snippets = true }
                GlyphButton(Glyphs.Disconnect, R.string.disconnect) { app.close(tab) }
                Menu(
                    Triple(Glyphs.Search, R.string.find) { searching = true },
                    Triple(Glyphs.Palette, R.string.terminal_theme) { keyboard?.hide(); themes = true },
                    tint = foreground,
                )
            }
            if (state is SessionState.Connecting) LinearProgressIndicator(Modifier.fillMaxWidth(), trackColor = raised) else HorizontalDivider(color = raised)
            (state as? SessionState.Closed)?.error?.let { Problem(it, Modifier.padding(8.dp)) }
            key(tab) {
                Box(Modifier.weight(1f).fillMaxWidth()) {
                AndroidView(
                    {
                        TerminalView(it, tab.session, app.appearance).apply {
                            onSelection = { on -> selected = on }
                            onScrolled = { on -> scrolled = on }
                            view = this
                            post { showKeyboard() }
                        }
                    },
                    Modifier.fillMaxSize().padding(start = 6.dp, end = 6.dp, top = 4.dp),
                    update = {
                        it.theme = theme
                        it.takeModifiers = { (ctrl to alt).also { ctrl = false; alt = false } }
                        if (version >= 0) it.invalidate()
                    },
                )
                if (scrolled) Box(Modifier.align(Alignment.BottomEnd).padding(12.dp).clip(CircleShape).background(raised)) {
                    GlyphButton(Glyphs.Down, R.string.to_bottom) { view?.scrollToBottom() }
                }
                }
            }
            if (selected) Row(Modifier.fillMaxWidth().padding(8.dp), Arrangement.spacedBy(8.dp)) {
                Button({
                    tab.session.selectedText()?.let {
                        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Rustmius", it))
                    }
                    view?.clearSelection()
                }) {
                    Glyph(Glyphs.Copy, 18.dp)
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.copy))
                }
                TextButton({ view?.clearSelection() }) { Text(stringResource(R.string.cancel), color = foreground) }
            } else if (state is SessionState.Closed) {
                val host = remember { core.hosts().find { it.id == tab.hostId } }
                if (host != null) Button({
                    runCatching { app.openTerminal(host) }.onSuccess { open(it); app.close(tab) }.onFailure { error = reason(it) }
                }, Modifier.fillMaxWidth().padding(12.dp)) {
                    Glyph(Glyphs.Refresh, 20.dp)
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.reconnect))
                }
            } else KeyBar(raised, foreground, tab.session, ctrl, alt, { ctrl = !ctrl }, { alt = !alt }) {
                val clip = context.getSystemService(ClipboardManager::class.java).primaryClip
                clip?.getItemAt(0)?.coerceToText(context)?.let { tab.session.paste(it.toString()) }
            }
        }
    }
    ConnectionPrompt(tab)
    val multiline = stringResource(R.string.multiline)
    if (snippets) Snippets(core.snippets(), { snippets = false }) { command, run ->
        snippets = false
        if (!tab.session.insertCommand(command, run)) error = multiline
    }
    error?.let { Message(it) { error = null } }
}

/** Takes the place of the title while looking for text. [find] goes to an older or a newer match. */
@Composable
private fun FindBar(color: Color, close: () -> Unit, find: (String, Boolean) -> Boolean) =
    Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = Alignment.CenterVertically) {
        var text by remember { mutableStateOf("") }
        var missing by remember { mutableStateOf(false) }
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        fun go(older: Boolean) { missing = !find(text, older) && text.isNotEmpty() }
        GlyphButton(Glyphs.Close, R.string.close, action = close)
        Box(Modifier.weight(1f).padding(horizontal = 4.dp), Alignment.CenterStart) {
            val label = stringResource(R.string.find)
            if (text.isEmpty()) Text(label, color = color.copy(alpha = 0.72f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                text, { text = it; go(true) }, Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = label },
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = color), cursorBrush = SolidColor(color), singleLine = true,
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Ascii, imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { go(true) }),
            )
        }
        if (missing) Text(
            stringResource(R.string.find_none), Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            color = color.copy(alpha = 0.72f), style = MaterialTheme.typography.labelMedium,
        )
        GlyphButton(Glyphs.Up, R.string.find_older, enabled = text.isNotEmpty()) { go(true) }
        GlyphButton(Glyphs.Down, R.string.find_newer, enabled = text.isNotEmpty()) { go(false) }
    }

@Composable
private fun KeyBar(
    fill: Color, color: Color, session: Session, ctrl: Boolean, alt: Boolean, onCtrl: () -> Unit, onAlt: () -> Unit, paste: () -> Unit,
) = Row(
    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 6.dp, vertical = 6.dp),
    Arrangement.spacedBy(6.dp),
) {
    @Composable
    fun Cap(active: Boolean = false, label: String? = null, action: () -> Unit, touches: MutableInteractionSource? = null, content: @Composable () -> Unit) = Box(
        Modifier.height(44.dp).widthIn(min = 46.dp).clip(RoundedCornerShape(10.dp))
            .background(if (active) MaterialTheme.colorScheme.primaryContainer else fill)
            .clickable(touches, LocalIndication.current, onClick = action).semantics { label?.let { contentDescription = it } }.padding(horizontal = 12.dp),
        Alignment.Center,
    ) { CompositionLocalProvider(LocalContentColor provides if (active) Color.White else color, content) }

    @Composable
    fun Word(text: String, active: Boolean = false, action: () -> Unit) = Cap(active, null, action) { Text(text, style = MaterialTheme.typography.labelLarge) }

    @Composable
    fun Arrow(glyph: String, label: Int, key: Key) {
        val touches = remember { MutableInteractionSource() }
        val pressed by touches.collectIsPressedAsState()
        var repeated by remember { mutableStateOf(false) }
        // Holding the key repeats it, as on a keyboard.
        LaunchedEffect(pressed) {
            if (!pressed) return@LaunchedEffect
            repeated = false
            delay(400)
            repeated = true
            while (true) {
                session.press(key)
                delay(60)
            }
        }
        Cap(false, stringResource(label), { if (repeated) repeated = false else session.press(key) }, touches) { Glyph(glyph, 20.dp) }
    }

    Word("Esc") { session.press(Key.ESCAPE) }
    Word("Tab") { session.press(Key.TAB) }
    Word("Ctrl", ctrl, onCtrl)
    Word("Alt", alt, onAlt)
    Arrow(Glyphs.Left, R.string.key_left, Key.LEFT)
    Arrow(Glyphs.Down, R.string.key_down, Key.DOWN)
    Arrow(Glyphs.Up, R.string.key_up, Key.UP)
    Arrow(Glyphs.Right, R.string.key_right, Key.RIGHT)
    Cap(false, stringResource(R.string.paste), paste) { Glyph(Glyphs.Paste, 20.dp) }
    listOf("/", "-", "|", "~").forEach { symbol ->
        Cap(false, null, { session.typeText(symbol, ctrl, alt); if (ctrl) onCtrl(); if (alt) onAlt() }) { Text(symbol, fontFamily = FontFamily.Monospace, fontSize = 16.sp) }
    }
    Word("Home") { session.press(Key.HOME) }
    Word("End") { session.press(Key.END) }
    Word("PgUp") { session.press(Key.PAGE_UP) }
    Word("PgDn") { session.press(Key.PAGE_DOWN) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Snippets(items: List<SnippetItem>, dismiss: () -> Unit, insert: (String, Boolean) -> Unit) = ModalBottomSheet(dismiss) {
    Text(stringResource(R.string.snippets), Modifier.padding(horizontal = 20.dp), style = MaterialTheme.typography.titleLarge)
    if (items.isEmpty()) Text(stringResource(R.string.no_snippets), Modifier.padding(20.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
    LazyColumn(contentPadding = PaddingValues(vertical = 12.dp)) {
        items(items) { snippet ->
            Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(snippet.label, style = MaterialTheme.typography.titleSmall)
                    Text(
                        snippet.command, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                        color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 3, overflow = TextOverflow.Ellipsis,
                    )
                }
                GlyphButton(Glyphs.Insert, R.string.insert) { insert(snippet.command, false) }
                GlyphButton(Glyphs.Play, R.string.run, MaterialTheme.colorScheme.primary) { insert(snippet.command, true) }
            }
        }
    }
}

/** Shows the question a connection is waiting on, if any. */
@Composable
internal fun ConnectionPrompt(connection: Connection) {
    val version by connection.version.collectAsState()
    var answered by remember { mutableIntStateOf(0) }
    var error by remember { mutableStateOf<String?>(null) }
    remember(connection, version, answered) { connection.prompt() }?.let {
        PromptDialog(it, { trust ->
            runCatching { connection.answerHostKey(trust) }.onFailure { e -> error = reason(e) }
            answered++
        }, { secret ->
            connection.answerCredential(secret)
            answered++
        })
    }
    error?.let { Message(it) { error = null } }
}

/** With `imePadding`, keeps a dialog's buttons above the keyboard. */
private val AboveKeyboard = DialogProperties(decorFitsSystemWindows = false)

@Composable
private fun PromptDialog(prompt: Prompt, trust: (Boolean) -> Unit, secret: (String?) -> Unit) {
    val colors = MaterialTheme.colorScheme
    if (prompt is Prompt.HostKey) {
        val old = prompt.oldFingerprint
        @Composable
        fun Print(text: String) = Text(
            text, Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(colors.surfaceContainerLowest).padding(12.dp),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace), color = colors.onSurface,
        )
        AlertDialog(
            {},
            {
                Button({ trust(true) }, colors = if (old == null) ButtonDefaults.buttonColors() else ButtonDefaults.buttonColors(colors.error, colors.onError)) {
                    Text(stringResource(R.string.trust))
                }
            },
            dismissButton = { TextButton({ trust(false) }) { Text(stringResource(R.string.cancel)) } },
            icon = { Glyph(if (old == null) Glyphs.Shield else Glyphs.Alert, 28.dp, if (old == null) colors.primary else colors.error) },
            title = { Text(stringResource(if (old == null) R.string.trust_title else R.string.trust_changed)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(if (old == null) R.string.trust_text else R.string.trust_changed_text, "${prompt.host}:${prompt.port}"))
                    old?.let {
                        Text(stringResource(R.string.before), style = MaterialTheme.typography.labelMedium)
                        Print(it)
                        Text(stringResource(R.string.now), style = MaterialTheme.typography.labelMedium)
                    }
                    Print("${prompt.algorithm}\n${prompt.fingerprint}")
                }
            },
        )
        return
    }
    var value by remember(prompt) { mutableStateOf("") }
    val title = when (prompt) {
        is Prompt.Password -> "${prompt.username}@${prompt.host}"
        is Prompt.Passphrase -> prompt.key
    }
    AlertDialog(
        {},
        { Button({ secret(value) }) { Text(stringResource(R.string.connect)) } },
        Modifier.imePadding(),
        properties = AboveKeyboard,
        dismissButton = { TextButton({ secret(null) }) { Text(stringResource(R.string.cancel)) } },
        icon = { Glyph(if (prompt is Prompt.Password) Glyphs.Lock else Glyphs.Key, 28.dp, colors.primary) },
        title = { Text(title) },
        text = {
            Field(if (prompt is Prompt.Password) R.string.password else R.string.passphrase, value, { value = it }, KeyboardType.Password, focus = true)
        },
    )
}
