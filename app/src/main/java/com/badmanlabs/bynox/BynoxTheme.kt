package com.badmanlabs.bynox

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color

@Immutable
data class BynoxPalette(
    val isDark: Boolean,
    val bg: Color,
    val card: Color,
    val pill: Color,
    val border: Color,
    val accent: Color,
    val cyan: Color,
    val lime: Color,
    val error: Color,
    val textMain: Color,
    val textMuted: Color,
    val onAccent: Color
)

fun paletteFor(mode: BynoxThemeMode): BynoxPalette = when (mode) {
    BynoxThemeMode.OLED -> BynoxPalette(
        isDark = true,
        bg = Color(0xFF000000),
        card = Color(0xFF0D0F14),
        pill = Color(0xFF171A23),
        border = Color(0xFF232736),
        accent = Color(0xFFB4A5F8),
        cyan = Color(0xFF2DD4BF),
        lime = Color(0xFFA3E635),
        error = Color(0xFFF87171),
        textMain = Color(0xFFF5F6F8),
        textMuted = Color(0xFF949CAE),
        onAccent = Color(0xFF0A0B0F)
    )
    BynoxThemeMode.DIM -> BynoxPalette(
        isDark = true,
        bg = Color(0xFF0A0B0F),
        card = Color(0xFF14161F),
        pill = Color(0xFF1A1D28),
        border = Color(0xFF262A3A),
        accent = Color(0xFFB4A5F8),
        cyan = Color(0xFF2DD4BF),
        lime = Color(0xFFA3E635),
        error = Color(0xFFF87171),
        textMain = Color(0xFFF3F4F6),
        textMuted = Color(0xFF8E95A5),
        onAccent = Color(0xFF0A0B0F)
    )
    BynoxThemeMode.LIGHT -> BynoxPalette(
        isDark = false,
        bg = Color(0xFFF4F6FB),
        card = Color(0xFFFFFFFF),
        pill = Color(0xFFECEFF6),
        border = Color(0xFFD9DFE9),
        accent = Color(0xFF6B5CE7),
        cyan = Color(0xFF0D9488),
        lime = Color(0xFF4D7C0F),
        error = Color(0xFFDC2626),
        textMain = Color(0xFF111827),
        textMuted = Color(0xFF5B6476),
        onAccent = Color(0xFFFFFFFF)
    )
}

fun BynoxPalette.toMaterialColorScheme(): ColorScheme = if (isDark) {
    darkColorScheme(
        background = bg,
        surface = card,
        surfaceVariant = pill,
        primary = accent,
        onPrimary = onAccent,
        secondary = cyan,
        onBackground = textMain,
        onSurface = textMain,
        onSurfaceVariant = textMuted,
        error = error,
        outline = border
    )
} else {
    lightColorScheme(
        background = bg,
        surface = card,
        surfaceVariant = pill,
        primary = accent,
        onPrimary = onAccent,
        secondary = cyan,
        onBackground = textMain,
        onSurface = textMain,
        onSurfaceVariant = textMuted,
        error = error,
        outline = border
    )
}

val LocalBynoxPalette = compositionLocalOf { paletteFor(BynoxThemeMode.DIM) }
var activeBynoxPalette by mutableStateOf(paletteFor(BynoxThemeMode.DIM))
