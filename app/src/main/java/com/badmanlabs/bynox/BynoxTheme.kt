package com.badmanlabs.bynox

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.ceil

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

val BynoxRetroTypography = Typography(
    displayLarge = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Bold, fontSize = 52.sp, lineHeight = 60.sp),
    displayMedium = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Bold, fontSize = 40.sp, lineHeight = 48.sp),
    displaySmall = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.SemiBold, fontSize = 32.sp, lineHeight = 40.sp),
    headlineLarge = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Bold, fontSize = 28.sp, lineHeight = 36.sp),
    headlineMedium = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Bold, fontSize = 24.sp, lineHeight = 32.sp),
    headlineSmall = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.SemiBold, fontSize = 20.sp, lineHeight = 28.sp),
    titleLarge = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Bold, fontSize = 18.sp, lineHeight = 24.sp),
    titleMedium = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.SemiBold, fontSize = 15.sp, lineHeight = 21.sp),
    titleSmall = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Medium, fontSize = 13.sp, lineHeight = 19.sp),
    bodyLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 15.sp, lineHeight = 22.sp),
    bodyMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 13.5.sp, lineHeight = 19.sp),
    bodySmall = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Normal, fontSize = 11.5.sp, lineHeight = 16.sp),
    labelLarge = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.SemiBold, fontSize = 13.sp, lineHeight = 18.sp),
    labelMedium = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Medium, fontSize = 11.5.sp, lineHeight = 16.sp),
    labelSmall = TextStyle(fontFamily = JetBrainsMonoFontFamily, fontFeatureSettings = "tnum", fontWeight = FontWeight.Medium, fontSize = 10.5.sp, lineHeight = 14.sp)
)

@Immutable
data class BynoxPalette(
    val isDark: Boolean,
    val isRetro: Boolean = false,
    val bg: Color,
    val card: Color,
    val pill: Color,
    val trackBg: Color,
    val border: Color,
    val accent: Color,
    val accentContainer: Color,
    val onAccentContainer: Color,
    val cyan: Color,
    val lime: Color,
    val amber: Color,
    val error: Color,
    val textMain: Color,
    val textMuted: Color,
    val onAccent: Color,
    val onLime: Color
) {
    val cardShape: Shape get() = RoundedCornerShape(if (isRetro) 4.dp else 18.dp)
    val buttonShape: Shape get() = RoundedCornerShape(if (isRetro) 4.dp else 14.dp)
    val compactCorner: Dp get() = if (isRetro) 3.dp else 12.dp
    val pillCorner: Dp get() = if (isRetro) 3.dp else 50.dp
    val borderWidth: Dp get() = if (isRetro) 1.5.dp else 1.dp
}

fun paletteFor(
    mode: BynoxThemeMode,
    accentChoice: BynoxAccent = BynoxAccent.CYAN,
    retroMode: Boolean = false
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
    if (retroMode) {
        return if (isDark) {
            BynoxPalette(
                isDark = true,
                isRetro = true,
                bg = Color(0xFF0B111C),
                card = Color(0xFF111B2B),
                pill = Color(0xFF18263C),
                trackBg = Color(0xFF070C15),
                border = Color(0xFF2B3E59),
                accent = accent,
                accentContainer = accent.copy(alpha = 0.20f),
                onAccentContainer = onAccentContainer,
                cyan = Color(0xFF22D3EE),
                lime = Color(0xFF84CC16),
                amber = Color(0xFFF59E0B),
                error = Color(0xFFEF4444),
                textMain = Color(0xFFE6EEF8),
                textMuted = Color(0xFF8FA4C0),
                onAccent = onAccent,
                onLime = Color(0xFF081402)
            )
        } else {
            BynoxPalette(
                isDark = false,
                isRetro = true,
                bg = Color(0xFFDDE4EE),
                card = Color(0xFFEDF2F7),
                pill = Color(0xFFD2DCE8),
                trackBg = Color(0xFFC4CFDD),
                border = Color(0xFF64748B),
                accent = accent,
                accentContainer = accent.copy(alpha = 0.16f),
                onAccentContainer = onAccentContainer,
                cyan = Color(0xFF0E7490),
                lime = Color(0xFF4D7C0F),
                amber = Color(0xFFB45309),
                error = Color(0xFFB91C1C),
                textMain = Color(0xFF0F172A),
                textMuted = Color(0xFF475569),
                onAccent = onAccent,
                onLime = Color.White
            )
        }
    }
    return when (mode) {
        BynoxThemeMode.OLED -> BynoxPalette(
            isDark = true,
            isRetro = false,
            bg = Color(0xFF000000),
            card = Color(0xFF0B0D12),
            pill = Color(0xFF151922),
            trackBg = Color(0xFF151922),
            border = Color(0xFF1F2430),
            accent = accent,
            accentContainer = accentContainer,
            onAccentContainer = onAccentContainer,
            cyan = Color(0xFF22D3EE),
            lime = Color(0xFFA3E635),
            amber = Color(0xFFF59E0B),
            error = Color(0xFFF87171),
            textMain = Color(0xFFE6EAF2),
            textMuted = Color(0xFF8F9AAD),
            onAccent = onAccent,
            onLime = Color(0xFF0A1402)
        )
        BynoxThemeMode.DIM -> BynoxPalette(
            isDark = true,
            isRetro = false,
            bg = Color(0xFF0B0D14),
            card = Color(0xFF141824),
            pill = Color(0xFF1C2130),
            trackBg = Color(0xFF1C2130),
            border = Color(0xFF2A3145),
            accent = accent,
            accentContainer = accentContainer,
            onAccentContainer = onAccentContainer,
            cyan = Color(0xFF22D3EE),
            lime = Color(0xFFA3E635),
            amber = Color(0xFFF59E0B),
            error = Color(0xFFF87171),
            textMain = Color(0xFFECEFF6),
            textMuted = Color(0xFF94A0B8),
            onAccent = onAccent,
            onLime = Color(0xFF0A1402)
        )
        BynoxThemeMode.LIGHT -> BynoxPalette(
            isDark = false,
            isRetro = false,
            bg = Color(0xFFF3F5FA),
            card = Color(0xFFFFFFFF),
            pill = Color(0xFFE9EDF5),
            trackBg = Color(0xFFE9EDF5),
            border = Color(0xFFD6DCE8),
            accent = accent,
            accentContainer = accentContainer,
            onAccentContainer = onAccentContainer,
            cyan = Color(0xFF0E7490),
            lime = Color(0xFF3F6212),
            amber = Color(0xFFB45309),
            error = Color(0xFFB91C1C),
            textMain = Color(0xFF111827),
            textMuted = Color(0xFF525E73),
            onAccent = onAccent,
            onLime = Color.White
        )
    }
}

fun BynoxPalette.retroStatusColor(status: TransferStatus): Color = when (status) {
    TransferStatus.DOWNLOADING -> lime
    TransferStatus.PAUSED -> amber
    TransferStatus.ERROR -> error
    TransferStatus.COMPLETED, TransferStatus.SEEDING -> cyan
}

/**
 * Chunky glossy segmented block progress bar for Retro Mode HUD:
 * - Thick crisp white (#FFFFFF) rounded capsule border around a recessed dark-navy track
 * - Tall vertical blocks with equal gaps and a bright top glossy highlight band
 * - State colors:
 *   - DOWNLOADING: lime-green gloss
 *   - PAUSED: amber-orange gloss
 *   - ERROR: red gloss
 *   - COMPLETED / SEEDING: crisp cyan/emerald gloss
 */
@Composable
fun RetroSegmentedProgressBar(
    progress: Float,
    status: TransferStatus,
    modifier: Modifier = Modifier,
    segmentCount: Int = 16,
    barHeight: Dp = 30.dp,
    segmentGap: Dp = 3.5.dp,
    borderWidth: Dp = 3.dp
) {
    val palette = LocalBynoxPalette.current
    val clamped = progress.coerceIn(0f, 1f)

    // Top highlight, vivid mid body, rich deep bottom shade
    val (glossTop, bodyMid, bodyBottom) = when (status) {
        TransferStatus.DOWNLOADING -> Triple(
            Color(0xFFE9FFA6),
            Color(0xFF7BE818),
            Color(0xFF3E9E0B)
        )
        TransferStatus.PAUSED -> Triple(
            Color(0xFFFFE4A3),
            Color(0xFFF59E0B),
            Color(0xFFBE5A04)
        )
        TransferStatus.ERROR -> Triple(
            Color(0xFFFFB5B5),
            Color(0xFFEF4444),
            Color(0xFFA31616)
        )
        TransferStatus.COMPLETED, TransferStatus.SEEDING -> Triple(
            Color(0xFFC2FAFF),
            Color(0xFF1CC8E2),
            Color(0xFF0A859C)
        )
    }

    val capsuleShape = RoundedCornerShape(if (barHeight >= 34.dp) 11.dp else 9.dp)
    val capsuleBorderColor = Color(0xFFFFFFFF)
    val recessedTrackColor = if (palette.isDark) Color(0xFF0A1220) else Color(0xFF172233)
    val emptySocketColor = if (status == TransferStatus.ERROR) Color(0xFF2B141A) else Color(0xFF16243A)
    val emptySocketHighlight = if (status == TransferStatus.ERROR) Color(0xFF472028) else Color(0xFF223654)

    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(barHeight)
            .clip(capsuleShape)
            .background(recessedTrackColor)
            .border(borderWidth, capsuleBorderColor, capsuleShape)
            .padding(borderWidth + 2.dp)
    ) {
        if (size.width <= 0f || size.height <= 0f) return@Canvas
        val count = segmentCount.coerceAtLeast(6)
        val gapPx = segmentGap.toPx()
        val totalGap = gapPx * (count - 1)
        val segWidth = ((size.width - totalGap) / count).coerceAtLeast(2f)
        val segHeight = size.height.coerceAtLeast(1f)
        val filledCount = when {
            clamped >= 0.999f -> count
            clamped <= 0f -> 0
            else -> ceil(clamped * count).toInt().coerceIn(1, count)
        }
        val blockRadius = CornerRadius(2.5.dp.toPx(), 2.5.dp.toPx())
        val sheenRadius = CornerRadius(2.dp.toPx(), 2.dp.toPx())
        val bodyBrush = androidx.compose.ui.graphics.Brush.verticalGradient(
            colors = listOf(glossTop, bodyMid, bodyBottom),
            startY = 0f,
            endY = segHeight
        )
        val sheenInset = 1.dp.toPx()
        val sheenHeight = (segHeight * 0.34f).coerceAtLeast(3f)

        for (i in 0 until count) {
            val left = i * (segWidth + gapPx)
            val isFilled = i < filledCount
            if (isFilled) {
                // Main glossy block
                drawRoundRect(
                    brush = bodyBrush,
                    topLeft = Offset(left, 0f),
                    size = Size(segWidth, segHeight),
                    cornerRadius = blockRadius
                )
                // Bright top glossy reflection band
                if (segWidth > sheenInset * 2f + 1f) {
                    drawRoundRect(
                        color = Color.White.copy(alpha = 0.52f),
                        topLeft = Offset(left + sheenInset, sheenInset),
                        size = Size(segWidth - sheenInset * 2f, sheenHeight),
                        cornerRadius = sheenRadius
                    )
                }
                // Crisp subtle bottom depth edge
                drawRoundRect(
                    color = Color.Black.copy(alpha = 0.22f),
                    topLeft = Offset(left, segHeight - 2.dp.toPx()),
                    size = Size(segWidth, 2.dp.toPx()),
                    cornerRadius = CornerRadius(1.dp.toPx(), 1.dp.toPx())
                )
            } else {
                // Recessed unlit socket block
                drawRoundRect(
                    color = emptySocketColor,
                    topLeft = Offset(left, 0f),
                    size = Size(segWidth, segHeight),
                    cornerRadius = blockRadius
                )
                drawRoundRect(
                    color = emptySocketHighlight,
                    topLeft = Offset(left + sheenInset, sheenInset),
                    size = Size((segWidth - sheenInset * 2f).coerceAtLeast(1f), 1.5.dp.toPx()),
                    cornerRadius = CornerRadius(1.dp.toPx(), 1.dp.toPx())
                )
            }
        }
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
