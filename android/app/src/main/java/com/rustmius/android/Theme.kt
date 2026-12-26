package com.rustmius.android

import android.content.Context
import android.graphics.Color as AndroidColor
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.LocalActivity
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import uniffi.rustmius_mobile.ThemeItem
import uniffi.rustmius_mobile.terminalThemes

enum class AppTheme { SYSTEM, LIGHT, DARK }

/** Appearance choices of this phone. They are not synced. */
class Appearance(context: Context) {
    private val prefs = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)
    val terminalThemes: List<ThemeItem> by lazy { terminalThemes() }

    private var themeState by mutableStateOf(
        AppTheme.entries.find { it.name == prefs.getString("theme", null) } ?: AppTheme.SYSTEM,
    )
    var theme: AppTheme
        get() = themeState
        set(value) {
            themeState = value
            prefs.edit().putString("theme", value.name).apply()
        }

    private var wallpaperState by mutableStateOf(prefs.getBoolean("wallpaper", false))

    /** Takes the colours from the phone's wallpaper instead of the app's own. */
    var wallpaper: Boolean
        get() = wallpaperState
        set(value) {
            wallpaperState = value
            prefs.edit().putBoolean("wallpaper", value).apply()
        }

    private var terminalId by mutableStateOf(prefs.getString("terminal", null))
    var terminal: ThemeItem
        get() = terminalThemes.find { it.id == terminalId } ?: terminalThemes.first()
        set(value) {
            terminalId = value.id
            prefs.edit().putString("terminal", value.id).apply()
        }

    /** Terminal text size in sp, changed by pinching. */
    var textSize: Float
        get() = prefs.getFloat("text_size", 13f)
        set(value) = prefs.edit().putFloat("text_size", value).apply()
}

// The same colours as the desktop app: see `src/ui/theme/palette.rs`.
private val Dark = darkColorScheme(
    primary = Color(0xFF5AB0FA), onPrimary = Color(0xFF06243F),
    primaryContainer = Color(0xFF1875D0), onPrimaryContainer = Color.White,
    secondary = Color(0xFF9CCBF7), onSecondary = Color(0xFF06243F),
    secondaryContainer = Color(0xFF203A56), onSecondaryContainer = Color(0xFFCFE5FC),
    tertiary = Color(0xFF34D399), onTertiary = Color(0xFF05291C),
    background = Color(0xFF171A22), onBackground = Color(0xFFE8EAF0),
    surface = Color(0xFF171A22), onSurface = Color(0xFFE8EAF0),
    surfaceVariant = Color(0xFF282D39), onSurfaceVariant = Color(0xFFA0A7B5),
    surfaceContainerLowest = Color(0xFF12151C), surfaceContainerLow = Color(0xFF1C2029),
    surfaceContainer = Color(0xFF20242E), surfaceContainerHigh = Color(0xFF282D39),
    surfaceContainerHighest = Color(0xFF313746),
    outline = Color(0xFF6B7385), outlineVariant = Color(0xFF313746),
    error = Color(0xFFF98080), onError = Color(0xFF3A0A0D),
    errorContainer = Color(0xFF3A1E23), onErrorContainer = Color(0xFFFCA5A5),
)
private val Light = lightColorScheme(
    primary = Color(0xFF0B62B5), onPrimary = Color.White,
    primaryContainer = Color(0xFF1875D0), onPrimaryContainer = Color.White,
    secondary = Color(0xFF0A4F94), onSecondary = Color.White,
    secondaryContainer = Color(0xFFCFE3F8), onSecondaryContainer = Color(0xFF0A3B6B),
    tertiary = Color(0xFF08734F), onTertiary = Color.White,
    background = Color(0xFFECEEF1), onBackground = Color(0xFF1B2129),
    surface = Color(0xFFECEEF1), onSurface = Color(0xFF1B2129),
    surfaceVariant = Color(0xFFDDE1E6), onSurfaceVariant = Color(0xFF525C66),
    surfaceContainerLowest = Color.White, surfaceContainerLow = Color(0xFFF6F7F9),
    surfaceContainer = Color(0xFFF9FAFB), surfaceContainerHigh = Color(0xFFFCFCFD),
    surfaceContainerHighest = Color(0xFFDDE1E6),
    outline = Color(0xFF7C8789), outlineVariant = Color(0xFFD0D5DB),
    error = Color(0xFFBE2323), onError = Color.White,
    errorContainer = Color(0xFFFCE8E8), onErrorContainer = Color(0xFF7F1D1D),
)

private val Inter = FontFamily(
    Font(R.font.inter_regular), Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
)
private val Type = Typography().run {
    fun TextStyle.inter(weight: FontWeight? = null) = copy(fontFamily = Inter, fontWeight = weight ?: fontWeight)
    copy(
        headlineMedium = headlineMedium.inter(FontWeight.SemiBold), headlineSmall = headlineSmall.inter(FontWeight.SemiBold),
        titleLarge = titleLarge.inter(FontWeight.SemiBold), titleMedium = titleMedium.inter(FontWeight.SemiBold),
        titleSmall = titleSmall.inter(FontWeight.SemiBold),
        bodyLarge = bodyLarge.inter(), bodyMedium = bodyMedium.inter(), bodySmall = bodySmall.inter(),
        labelLarge = labelLarge.inter(FontWeight.Medium), labelMedium = labelMedium.inter(FontWeight.Medium),
        labelSmall = labelSmall.inter(FontWeight.Medium),
    )
}

@Composable
fun RustmiusTheme(appearance: Appearance, content: @Composable () -> Unit) {
    val dark = when (appearance.theme) {
        AppTheme.SYSTEM -> isSystemInDarkTheme()
        AppTheme.LIGHT -> false
        AppTheme.DARK -> true
    }
    SystemBars(dark)
    val context = LocalContext.current
    val colors = when {
        appearance.wallpaper -> if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        else -> if (dark) Dark else Light
    }
    MaterialTheme(colors, typography = Type, content = content)
}

/** Makes the status and navigation bar icons readable over a dark or light screen, and then over the one below it. */
@Composable
fun SystemBars(dark: Boolean, below: Boolean = dark) {
    val activity = LocalActivity.current as? ComponentActivity ?: return
    DisposableEffect(activity, dark, below) {
        fun apply(dark: Boolean) {
            val clear = AndroidColor.TRANSPARENT
            val style = if (dark) SystemBarStyle.dark(clear) else SystemBarStyle.light(clear, clear)
            activity.enableEdgeToEdge(style, style)
        }
        apply(dark)
        onDispose { if (below != dark) apply(below) }
    }
}
