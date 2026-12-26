package com.rustmius.android

import androidx.compose.foundation.Image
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp

private val Icons = FontFamily(Font(R.font.icons))

/** Decorative: screen readers skip it. */
@Composable
fun Glyph(glyph: String, size: Dp = 24.dp, tint: Color = LocalContentColor.current, modifier: Modifier = Modifier) {
    // Sized in dp, like any icon, so it does not grow with the text size setting.
    val font = with(LocalDensity.current) { size.toSp() }
    Text(
        glyph, modifier.size(size).clearAndSetSemantics {}, tint, fontSize = font, lineHeight = font,
        fontFamily = Icons, textAlign = TextAlign.Center, softWrap = false,
    )
}

@Composable
fun GlyphButton(glyph: String, label: Int, tint: Color = LocalContentColor.current, enabled: Boolean = true, action: () -> Unit) {
    val name = stringResource(label)
    IconButton(action, Modifier.semantics { contentDescription = name }, enabled) {
        Glyph(glyph, 22.dp, if (enabled) tint else tint.copy(alpha = 0.38f))
    }
}

/** The main action of a screen. Material's version with an icon slot hides its text from screen readers. */
@Composable
fun ActionButton(glyph: String, label: Int, action: () -> Unit) = ExtendedFloatingActionButton(action) {
    Glyph(glyph)
    Spacer(Modifier.width(12.dp))
    Text(stringResource(label))
}

/** An icon on a tinted square, leading the rows that have no logo of their own. */
@Composable
fun Tile(glyph: String, size: Dp = 44.dp, tint: Color = MaterialTheme.colorScheme.onSecondaryContainer, fill: Color = MaterialTheme.colorScheme.secondaryContainer) =
    Box(Modifier.size(size).clip(RoundedCornerShape(size / 4)).background(fill), Alignment.Center) { Glyph(glyph, size / 2, tint) }

private val Logos = mapOf(
    "alma" to R.drawable.os_alma, "alpine" to R.drawable.os_alpine, "arch" to R.drawable.os_archlinux,
    "centos" to R.drawable.os_centos, "debian" to R.drawable.os_debian, "fedora" to R.drawable.os_fedora,
    "gentoo" to R.drawable.os_gentoo, "kali" to R.drawable.os_kali, "manjaro" to R.drawable.os_manjaro,
    "mint" to R.drawable.os_mint, "nixos" to R.drawable.os_nixos, "opensuse" to R.drawable.os_opensuse,
    "redhat" to R.drawable.os_redhat, "rocky" to R.drawable.os_rocky, "ubuntu" to R.drawable.os_ubuntu,
)

/** The logo of the system a host runs, or a server until it is known. */
@Composable
fun HostTile(os: String, size: Dp = 44.dp) = Logos[os]?.let {
    Image(painterResource(it), null, Modifier.size(size).clip(RoundedCornerShape(size / 4)))
} ?: Tile(Glyphs.Server, size)

@Composable
fun Dot(color: Color) = Box(Modifier.size(8.dp).clip(CircleShape).background(color))

/** The row used by every list. */
@Composable
fun Entry(
    title: String, subtitle: String?, leading: @Composable () -> Unit, modifier: Modifier = Modifier,
    subtitleColor: Color = MaterialTheme.colorScheme.onSurfaceVariant, titleColor: Color = MaterialTheme.colorScheme.onSurface,
    trailing: @Composable RowScope.() -> Unit = {},
) = Row(
    modifier.fillMaxWidth().heightIn(min = 68.dp).padding(start = 20.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
    Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
) {
    leading()
    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
        Text(title, style = MaterialTheme.typography.titleMedium, color = titleColor, maxLines = 1, overflow = TextOverflow.Ellipsis)
        subtitle?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium, color = subtitleColor, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically, content = trailing)
}

/** Actions of a row, behind a three-dot button. */
@Composable
fun Menu(vararg actions: Triple<String, Int, () -> Unit>, tint: Color = MaterialTheme.colorScheme.onSurfaceVariant) {
    var open by remember { mutableStateOf(false) }
    Box {
        GlyphButton(Glyphs.More, R.string.more, tint) { open = true }
        DropdownMenu(open, { open = false }) {
            actions.forEach { (glyph, label, action) ->
                val color = if (label == R.string.delete) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface
                DropdownMenuItem({ Text(stringResource(label), color = color) }, { open = false; action() }, leadingIcon = { Glyph(glyph, 20.dp, color) })
            }
        }
    }
}

@Composable
fun Empty(glyph: String, title: Int, text: Int, action: @Composable () -> Unit = {}) = Column(
    Modifier.fillMaxWidth().padding(horizontal = 40.dp, vertical = 72.dp),
    Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally,
) {
    Tile(glyph, 72.dp)
    Spacer(Modifier.height(8.dp))
    Text(stringResource(title), style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
    Text(stringResource(text), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
    Spacer(Modifier.height(8.dp))
    action()
}

@Composable
fun Section(title: Int) = Text(
    stringResource(title), Modifier.padding(start = 20.dp, end = 20.dp, top = 24.dp, bottom = 8.dp).semantics { heading() },
    style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
)

@Composable
fun Message(text: String, dismiss: () -> Unit) = AlertDialog(
    dismiss, { TextButton(dismiss) { Text(stringResource(R.string.close)) } }, text = { Text(text) },
)

@Composable
fun ConfirmDelete(text: String, dismiss: () -> Unit, delete: () -> Unit) = AlertDialog(
    dismiss,
    { TextButton({ dismiss(); delete() }) { Text(stringResource(R.string.delete), color = MaterialTheme.colorScheme.error) } },
    dismissButton = { TextButton(dismiss) { Text(stringResource(R.string.cancel)) } },
    text = { Text(text) },
)

@Composable
fun Field(
    label: Int, value: String, change: (String) -> Unit, type: KeyboardType = KeyboardType.Ascii,
    lines: Int = 1, modifier: Modifier = Modifier.fillMaxWidth(), glyph: String? = null,
    focus: Boolean = false,
) {
    val requester = remember { FocusRequester() }
    if (focus) LaunchedEffect(Unit) { requester.requestFocus() }
    val secret = type == KeyboardType.Password && lines == 1
    var visible by remember { mutableStateOf(false) }
    OutlinedTextField(
        value, change, modifier.focusRequester(requester),
        label = { Text(stringResource(label)) },
        leadingIcon = glyph?.let { { Glyph(it, 20.dp) } },
        trailingIcon = if (secret) {
            { GlyphButton(if (visible) Glyphs.EyeOff else Glyphs.Eye, if (visible) R.string.hide else R.string.show) { visible = !visible } }
        } else null,
        singleLine = lines == 1, minLines = if (lines > 1) 3 else 1, maxLines = lines,
        shape = RoundedCornerShape(12.dp),
        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = type),
        visualTransformation = if (secret && !visible) PasswordVisualTransformation() else VisualTransformation.None,
    )
}

/** A full-screen form. If saving fails, the error is shown without losing what was typed. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Editor(title: Int, dismiss: () -> Unit, save: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    var error by remember { mutableStateOf<String?>(null) }
    androidx.activity.compose.BackHandler(onBack = dismiss)
    Scaffold(
        topBar = {
            TopAppBar(
                { Text(stringResource(title)) },
                navigationIcon = { GlyphButton(Glyphs.Close, R.string.cancel, action = dismiss) },
                actions = {
                    Button({ runCatching(save).onFailure { error = reason(it) } }, Modifier.padding(end = 12.dp)) {
                        Text(stringResource(R.string.save))
                    }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier.padding(padding).consumeWindowInsets(padding).imePadding().fillMaxSize()
                .verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
            Arrangement.spacedBy(12.dp),
        ) {
            error?.let { Problem(it) }
            content()
            Spacer(Modifier.height(16.dp))
        }
    }
}

@Composable
fun Problem(text: String, modifier: Modifier = Modifier) = Row(
    modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(MaterialTheme.colorScheme.errorContainer).padding(12.dp),
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Glyph(Glyphs.Alert, 20.dp, MaterialTheme.colorScheme.onErrorContainer)
    Text(text, color = MaterialTheme.colorScheme.onErrorContainer, style = MaterialTheme.typography.bodyMedium)
}

/** One option of several, as a full-width row. */
@Composable
fun Choice(selected: Boolean, title: String, leading: @Composable () -> Unit, subtitle: String? = null, choose: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(12.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(if (selected) colors.secondaryContainer else colors.surfaceContainer)
            .border(1.dp, if (selected) colors.primary else colors.outlineVariant, shape)
            .clickable(role = androidx.compose.ui.semantics.Role.RadioButton, onClick = choose).padding(12.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        leading()
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant) }
        }
        if (selected) Glyph(Glyphs.Check, 20.dp, colors.primary)
    }
}
