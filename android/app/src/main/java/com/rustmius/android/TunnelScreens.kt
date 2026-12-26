package com.rustmius.android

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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import uniffi.rustmius_mobile.*

@Composable
internal fun TunnelRow(
    tunnel: TunnelItem, host: String?, run: TunnelRun?, edit: () -> Unit, delete: () -> Unit, stop: (TunnelRun) -> Unit, start: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val version = run?.version?.collectAsState()?.value
    val state = remember(run, version) { run?.tunnel?.state() }
    val active = state is TunnelState.Active
    val live = active || state is TunnelState.Starting
    val failed = (state as? TunnelState.Closed)?.let { it.error ?: stringResource(R.string.closed) }
    val route = if (tunnel.label == tunnel.summary) host else tunnel.summary
    Entry(
        tunnel.label,
        when (state) {
            is TunnelState.Starting -> stringResource(R.string.connecting)
            is TunnelState.Closed -> failed
            else -> route
        },
        { if (active) Tile(glyph(tunnel.kind), tint = colors.onPrimaryContainer, fill = colors.primaryContainer) else Tile(glyph(tunnel.kind)) },
        Modifier.clickable(onClick = edit), if (failed != null) colors.error else colors.onSurfaceVariant,
    ) {
        val name = tunnel.label
        Switch(live, { if (it) start() else run?.let(stop) }, Modifier.semantics { contentDescription = name })
        Menu(Triple(Glyphs.Pencil, R.string.edit, edit), Triple(Glyphs.Trash, R.string.delete, delete))
    }
}

private fun glyph(kind: TunnelKind) = when (kind) {
    TunnelKind.LOCAL -> Glyphs.Phone
    TunnelKind.REMOTE -> Glyphs.Server
    TunnelKind.SOCKS -> Glyphs.World
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TunnelEditor(tunnel: TunnelItem, hosts: List<HostItem>, dismiss: () -> Unit, save: (TunnelItem) -> Unit) {
    var label by remember { mutableStateOf(tunnel.label) }
    var host by remember { mutableStateOf(tunnel.hostId) }
    var kind by remember { mutableStateOf(tunnel.kind) }
    var port by remember { mutableStateOf(tunnel.bindPort.toString()) }
    var target by remember { mutableStateOf(tunnel.targetHost) }
    var targetPort by remember { mutableStateOf(tunnel.targetPort.toString()) }
    var choosing by remember { mutableStateOf(false) }
    Editor(if (tunnel.id.isEmpty()) R.string.add_tunnel else R.string.edit_tunnel, dismiss, {
        save(
            tunnel.copy(
                label = label, hostId = host, kind = kind, bindPort = port.toUShortOrNull() ?: 0u,
                targetHost = target, targetPort = targetPort.toUShortOrNull() ?: 0u,
            ),
        )
    }) {
        val kinds = listOf(TunnelKind.LOCAL to R.string.kind_local, TunnelKind.REMOTE to R.string.kind_remote, TunnelKind.SOCKS to R.string.kind_socks)
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
            kinds.forEachIndexed { i, (option, name) ->
                SegmentedButton(kind == option, { kind = option }, SegmentedButtonDefaults.itemShape(i, kinds.size)) { Text(stringResource(name), maxLines = 1) }
            }
        }
        Text(
            stringResource(
                when (kind) {
                    TunnelKind.LOCAL -> R.string.help_local
                    TunnelKind.REMOTE -> R.string.help_remote
                    TunnelKind.SOCKS -> R.string.help_socks
                },
            ),
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        val server = hosts.find { it.id == host }
        Text(stringResource(R.string.through), Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleMedium)
        Box {
            Choice(false, server?.label ?: stringResource(R.string.choose_host), { HostTile(server?.os ?: "", 32.dp) }, server?.hostname) { choosing = true }
            DropdownMenu(choosing, { choosing = false }) {
                hosts.forEach { DropdownMenuItem({ Text(it.label) }, { host = it.id; choosing = false }, leadingIcon = { HostTile(it.os, 24.dp) }) }
            }
        }
        Text(stringResource(R.string.route), Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleMedium)
        Field(if (kind == TunnelKind.REMOTE) R.string.port_server else R.string.port_phone, port, { port = it }, KeyboardType.Number, glyph = glyph(kind))
        if (kind != TunnelKind.SOCKS) Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Field(R.string.target_host, target, { target = it }, KeyboardType.Uri, modifier = Modifier.weight(1f), glyph = Glyphs.Next)
            Field(R.string.port, targetPort, { targetPort = it }, KeyboardType.Number, modifier = Modifier.width(96.dp))
        }
        Field(R.string.name_optional, label, { label = it }, KeyboardType.Text)
    }
}
