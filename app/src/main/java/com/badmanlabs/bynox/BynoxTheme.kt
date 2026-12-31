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
    val accentContainer: Color,
    val cyan: Color,
    val lime: Color,
    val error: Color,
    val textMain: Color,
    val textMuted: Color,
    val onAccent: Color
)

fun paletteFor(
    mode: BynoxThemeMode,
    accentChoice: BynoxAccent = BynoxAccent.VIOLET
): BynoxPalette {
    val isDark = mode != BynoxThemeMode.LIGHT
    val accent = Color(if (isDark) accentChoice.darkHex else accentChoice.lightHex)
    val onAccent = when {
        !isDark -> Color.White
        accentChoice == BynoxAccent.AMBER || accentChoice == BynoxAccent.CYAN || accentChoice == BynoxAccent.EMERALD -> Color(0xFF0A0B0F)
        else -> Color(0xFF0B0C10)
    }
    val accentContainer = accent.copy(alpha = if (isDark) 0.16f else 0.12f)
    return when (mode) {
        BynoxThemeMode.OLED -> BynoxPalette(
            isDark = true,
            bg = Color(0xFF000000),
            card = Color(0xFF0E1016),
            pill = Color(0xFF191C26),
            border = Color(0xFF262B3B),
            accent = accent,
            accentContainer = accentContainer,
            cyan = Color(0xFF22D3EE),
            lime = Color(0xFFA3E635),
            error = Color(0xFFF87171),
            textMain = Color(0xFFF6F7FA),
            textMuted = Color(0xFF949EB2),
            onAccent = onAccent
        )
        BynoxThemeMode.DIM -> BynoxPalette(
            isDark = true,
            bg = Color(0xFF0B0D14),
            card = Color(0xFF141824),
            pill = Color(0xFF1C2130),
            border = Color(0xFF2A3145),
            accent = accent,
            accentContainer = accentContainer,
            cyan = Color(0xFF22D3EE),
            lime = Color(0xFFA3E635),
            error = Color(0xFFF87171),
            textMain = Color(0xFFF3F5F9),
            textMuted = Color(0xFF94A0B8),
            onAccent = onAccent
        )
        BynoxThemeMode.LIGHT -> BynoxPalette(
            isDark = false,
            bg = Color(0xFFF3F5FA),
            card = Color(0xFFFFFFFF),
            pill = Color(0xFFE9EDF5),
            border = Color(0xFFD6DCE8),
            accent = accent,
            accentContainer = accentContainer,
            cyan = Color(0xFF0891B2),
            lime = Color(0xFF4D7C0F),
            error = Color(0xFFDC2626),
            textMain = Color(0xFF111827),
            textMuted = Color(0xFF5A6579),
            onAccent = onAccent
        )
    }
}

fun BynoxPalette.toMaterialColorScheme(): ColorScheme = if (isDark) {
    darkColorScheme(
        background = bg,
        surface = card,
        surfaceVariant = pill,
        primary = accent,
        onPrimary = onAccent,
        primaryContainer = accentContainer,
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
        primaryContainer = accentContainer,
        secondary = cyan,
        onBackground = textMain,
        onSurface = textMain,
        onSurfaceVariant = textMuted,
        error = error,
        outline = border
    )
}

val LocalBynoxPalette = compositionLocalOf { paletteFor(BynoxThemeMode.DIM, BynoxAccent.VIOLET) }
var activeBynoxPalette by mutableStateOf(paletteFor(BynoxThemeMode.DIM, BynoxAccent.VIOLET))
