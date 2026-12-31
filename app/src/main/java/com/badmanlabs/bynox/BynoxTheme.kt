package com.badmanlabs.bynox

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

val InterFontFamily = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold)
)

val JetBrainsMonoFontFamily = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
    Font(R.font.jetbrains_mono_semibold, FontWeight.SemiBold),
    Font(R.font.jetbrains_mono_bold, FontWeight.Bold)
)

val BynoxMonoStyle = TextStyle(
    fontFamily = JetBrainsMonoFontFamily,
    fontFeatureSettings = "tnum"
)

val BynoxTypography = Typography(
    displayLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 57.sp, lineHeight = 64.sp),
    displayMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 45.sp, lineHeight = 52.sp),
    displaySmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 36.sp, lineHeight = 44.sp),
    headlineLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 32.sp, lineHeight = 40.sp),
    headlineMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 28.sp, lineHeight = 36.sp),
    headlineSmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 24.sp, lineHeight = 32.sp),
    titleLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 20.sp, lineHeight = 26.sp),
    titleMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 16.sp, lineHeight = 22.sp),
    titleSmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Medium, fontSize = 14.sp, lineHeight = 20.sp),
    bodyLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 16.sp, lineHeight = 22.sp),
    bodyMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 14.sp, lineHeight = 20.sp),
    bodySmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 12.sp, lineHeight = 16.sp),
    labelLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 14.sp, lineHeight = 20.sp),
    labelMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Medium, fontSize = 12.sp, lineHeight = 16.sp),
    labelSmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Medium, fontSize = 11.sp, lineHeight = 14.sp)
)

@Immutable
data class BynoxPalette(
    val isDark: Boolean,
    val bg: Color,
    val card: Color,
    val pill: Color,
    val border: Color,
    val accent: Color,
    val accentContainer: Color,
    val onAccentContainer: Color,
    val cyan: Color,
    val lime: Color,
    val error: Color,
    val textMain: Color,
    val textMuted: Color,
    val onAccent: Color,
    val onLime: Color
)

fun paletteFor(
    mode: BynoxThemeMode,
    accentChoice: BynoxAccent = BynoxAccent.CYAN
): BynoxPalette {
    val isDark = mode != BynoxThemeMode.LIGHT
    val accent = Color(if (isDark) accentChoice.darkHex else accentChoice.lightHex)
    val onAccent = when {
        !isDark -> Color.White
        accentChoice == BynoxAccent.CYAN -> Color(0xFF041418)
        accentChoice == BynoxAccent.ROSE -> Color(0xFF1A060B)
        accentChoice == BynoxAccent.AMBER -> Color(0xFF171002)
        accentChoice == BynoxAccent.EMERALD -> Color(0xFF04160F)
        else -> Color(0xFF081016)
    }
    val accentContainer = accent.copy(alpha = if (isDark) 0.16f else 0.12f)
    val onAccentContainer = if (isDark) {
        when (accentChoice) {
            BynoxAccent.CYAN -> Color(0xFF67E8F9)
            BynoxAccent.ROSE -> Color(0xFFFDA4AF)
            BynoxAccent.VIOLET -> Color(0xFFC4B5FD)
            BynoxAccent.BLUE -> Color(0xFF93C5FD)
            BynoxAccent.EMERALD -> Color(0xFF6EE7B7)
            BynoxAccent.AMBER -> Color(0xFFFCD34D)
        }
    } else {
        when (accentChoice) {
            BynoxAccent.CYAN -> Color(0xFF0E4F61)
            BynoxAccent.ROSE -> Color(0xFF881337)
            BynoxAccent.VIOLET -> Color(0xFF4C1D95)
            BynoxAccent.BLUE -> Color(0xFF1E3A8A)
            BynoxAccent.EMERALD -> Color(0xFF064E3B)
            BynoxAccent.AMBER -> Color(0xFF78350F)
        }
    }
    return when (mode) {
        BynoxThemeMode.OLED -> BynoxPalette(
            isDark = true,
            bg = Color(0xFF000000),
            card = Color(0xFF0B0D12),
            pill = Color(0xFF151922),
            border = Color(0xFF1F2430),
            accent = accent,
            accentContainer = accentContainer,
            onAccentContainer = onAccentContainer,
            cyan = Color(0xFF22D3EE),
            lime = Color(0xFFA3E635),
            error = Color(0xFFF87171),
            textMain = Color(0xFFE6EAF2),
            textMuted = Color(0xFF8F9AAD),
            onAccent = onAccent,
            onLime = Color(0xFF0A1402)
        )
        BynoxThemeMode.DIM -> BynoxPalette(
            isDark = true,
            bg = Color(0xFF0B0D14),
            card = Color(0xFF141824),
            pill = Color(0xFF1C2130),
            border = Color(0xFF2A3145),
            accent = accent,
            accentContainer = accentContainer,
            onAccentContainer = onAccentContainer,
            cyan = Color(0xFF22D3EE),
            lime = Color(0xFFA3E635),
            error = Color(0xFFF87171),
            textMain = Color(0xFFECEFF6),
            textMuted = Color(0xFF94A0B8),
            onAccent = onAccent,
            onLime = Color(0xFF0A1402)
        )
        BynoxThemeMode.LIGHT -> BynoxPalette(
            isDark = false,
            bg = Color(0xFFF3F5FA),
            card = Color(0xFFFFFFFF),
            pill = Color(0xFFE9EDF5),
            border = Color(0xFFD6DCE8),
            accent = accent,
            accentContainer = accentContainer,
            onAccentContainer = onAccentContainer,
            cyan = Color(0xFF0E7490),
            lime = Color(0xFF3F6212),
            error = Color(0xFFB91C1C),
            textMain = Color(0xFF111827),
            textMuted = Color(0xFF525E73),
            onAccent = onAccent,
            onLime = Color.White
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
        onPrimaryContainer = onAccentContainer,
        secondary = cyan,
        onSecondary = Color(0xFF041418),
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
        onPrimaryContainer = onAccentContainer,
        secondary = cyan,
        onSecondary = Color.White,
        onBackground = textMain,
        onSurface = textMain,
        onSurfaceVariant = textMuted,
        error = error,
        outline = border
    )
}

val LocalBynoxPalette = compositionLocalOf { paletteFor(BynoxThemeMode.OLED, BynoxAccent.CYAN) }
var activeBynoxPalette by mutableStateOf(paletteFor(BynoxThemeMode.OLED, BynoxAccent.CYAN))
