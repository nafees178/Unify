package org.unify.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Unify canonical palette: Obsidian Zinc + Signal Blue. */
object UnifyColors {
    // Dark palette (Obsidian Zinc + Signal Blue)
    val BackgroundDark = Color(0xFF09090B)
    val SidebarDark = Color(0xFF0E0E11)
    val SurfaceDark = Color(0xFF141417)
    val SurfaceElevatedDark = Color(0xFF202024)
    val BorderSubtleDark = Color(0xFF1E1E22)
    val BorderDark = Color(0xFF242429)
    val TextPrimaryDark = Color(0xFFFAFAFA)
    val TextSecondaryDark = Color(0xFFA1A1AA)
    val TextMutedDark = Color(0xFF71717A)
    val AccentDark = Color(0xFF3B82F6)
    val PrimaryContainerDark = Color(0xFF172554)
    val OnPrimaryContainerDark = Color(0xFFBFDBFE)
    val SwitchOffTrackDark = Color(0xFF2E2E34)

    // Semantic statuses (Dark)
    val Connected = Color(0xFF22C55E)
    val StatusOk = Color(0xFF22C55E)
    val StatusInfo = Color(0xFF38BDF8)
    val Warning = Color(0xFFF59E0B)
    val StatusWarn = Color(0xFFF59E0B)
    val Danger = Color(0xFFEF4444)
    val StatusError = Color(0xFFEF4444)

    // Light palette (Crisp Neutral + Signal Blue)
    val BackgroundLight = Color(0xFFF7F7F8)
    val SidebarLight = Color(0xFFEFEFF1)
    val SurfaceLight = Color(0xFFFFFFFF)
    val SurfaceElevatedLight = Color(0xFFEAEAED)
    val BorderSubtleLight = Color(0xFFECECEF)
    val BorderLight = Color(0xFFE4E4E7)
    val TextPrimaryLight = Color(0xFF09090B)
    val TextSecondaryLight = Color(0xFF52525B)
    val TextMutedLight = Color(0xFF71717A)
    val AccentLight = Color(0xFF2563EB)
    val PrimaryContainerLight = Color(0xFFDBEAFE)
    val OnPrimaryContainerLight = Color(0xFF1E3A8A)
    val SwitchOffTrackLight = Color(0xFFD4D4D8)

    // Semantic statuses (Light)
    val StatusOkLight = Color(0xFF16A34A)
    val StatusInfoLight = Color(0xFF0284C7)
    val StatusWarnLight = Color(0xFFD97706)
    val StatusErrorLight = Color(0xFFDC2626)
}

@Immutable
data class UnifySemanticColors(
    val isDark: Boolean,
    val rail: Color,
    val elevated: Color,
    val borderSubtle: Color,
    val textMuted: Color,
    val switchOffTrack: Color,
    val statusOk: Color,
    val statusOkBg: Color,
    val statusOkBorder: Color,
    val statusInfo: Color,
    val statusInfoBg: Color,
    val statusInfoBorder: Color,
    val statusWarn: Color,
    val statusWarnBg: Color,
    val statusWarnBorder: Color,
    val statusError: Color,
    val statusErrorBg: Color,
    val statusErrorBorder: Color,
)

private val UnifyDarkSemantic = UnifySemanticColors(
    isDark = true,
    rail = UnifyColors.SidebarDark,
    elevated = UnifyColors.SurfaceElevatedDark,
    borderSubtle = UnifyColors.BorderSubtleDark,
    textMuted = UnifyColors.TextMutedDark,
    switchOffTrack = UnifyColors.SwitchOffTrackDark,
    statusOk = UnifyColors.StatusOk,
    statusOkBg = Color(0xFF0B1F14),
    statusOkBorder = Color(0xFF1A432C),
    statusInfo = UnifyColors.StatusInfo,
    statusInfoBg = Color(0xFF0C1A26),
    statusInfoBorder = Color(0xFF193C56),
    statusWarn = UnifyColors.StatusWarn,
    statusWarnBg = Color(0xFF21180A),
    statusWarnBorder = Color(0xFF4C3510),
    statusError = UnifyColors.StatusError,
    statusErrorBg = Color(0xFF220E10),
    statusErrorBorder = Color(0xFF521E22),
)

private val UnifyLightSemantic = UnifySemanticColors(
    isDark = false,
    rail = UnifyColors.SidebarLight,
    elevated = UnifyColors.SurfaceElevatedLight,
    borderSubtle = UnifyColors.BorderSubtleLight,
    textMuted = UnifyColors.TextMutedLight,
    switchOffTrack = UnifyColors.SwitchOffTrackLight,
    statusOk = UnifyColors.StatusOkLight,
    statusOkBg = Color(0xFFF0FDF4),
    statusOkBorder = Color(0xFFBBF7D0),
    statusInfo = UnifyColors.StatusInfoLight,
    statusInfoBg = Color(0xFFF0F9FF),
    statusInfoBorder = Color(0xFFBAE6FD),
    statusWarn = UnifyColors.StatusWarnLight,
    statusWarnBg = Color(0xFFFFFBEB),
    statusWarnBorder = Color(0xFFFDE68A),
    statusError = UnifyColors.StatusErrorLight,
    statusErrorBg = Color(0xFFFEF2F2),
    statusErrorBorder = Color(0xFFFECACA),
)

val LocalUnifySemanticColors = staticCompositionLocalOf { UnifyDarkSemantic }

object UnifyThemeTokens {
    val colors: UnifySemanticColors
        @Composable
        @ReadOnlyComposable
        get() = LocalUnifySemanticColors.current
}

private val UnifyDarkScheme = darkColorScheme(
    primary = UnifyColors.AccentDark,
    onPrimary = Color.White,
    primaryContainer = UnifyColors.PrimaryContainerDark,
    onPrimaryContainer = UnifyColors.OnPrimaryContainerDark,
    secondary = UnifyColors.StatusOk,
    onSecondary = Color(0xFF052E16),
    tertiary = UnifyColors.StatusInfo,
    onTertiary = Color(0xFF082F49),
    background = UnifyColors.BackgroundDark,
    onBackground = UnifyColors.TextPrimaryDark,
    surface = UnifyColors.SurfaceDark,
    onSurface = UnifyColors.TextPrimaryDark,
    surfaceVariant = UnifyColors.SurfaceElevatedDark,
    onSurfaceVariant = UnifyColors.TextSecondaryDark,
    surfaceContainerLowest = UnifyColors.BackgroundDark,
    surfaceContainerLow = UnifyColors.SidebarDark,
    surfaceContainer = UnifyColors.SurfaceDark,
    surfaceContainerHigh = UnifyColors.SurfaceElevatedDark,
    surfaceContainerHighest = UnifyColors.BorderDark,
    outline = UnifyColors.BorderDark,
    outlineVariant = UnifyColors.BorderSubtleDark,
    error = UnifyColors.StatusError,
    onError = Color.White,
    errorContainer = Color(0xFF220E10),
    onErrorContainer = Color(0xFFFECACA),
)

private val UnifyLightScheme = lightColorScheme(
    primary = UnifyColors.AccentLight,
    onPrimary = Color.White,
    primaryContainer = UnifyColors.PrimaryContainerLight,
    onPrimaryContainer = UnifyColors.OnPrimaryContainerLight,
    secondary = UnifyColors.StatusOkLight,
    onSecondary = Color.White,
    tertiary = UnifyColors.StatusInfoLight,
    onTertiary = Color.White,
    background = UnifyColors.BackgroundLight,
    onBackground = UnifyColors.TextPrimaryLight,
    surface = UnifyColors.SurfaceLight,
    onSurface = UnifyColors.TextPrimaryLight,
    surfaceVariant = UnifyColors.SurfaceElevatedLight,
    onSurfaceVariant = UnifyColors.TextSecondaryLight,
    surfaceContainerLowest = UnifyColors.SurfaceLight,
    surfaceContainerLow = UnifyColors.SidebarLight,
    surfaceContainer = UnifyColors.SurfaceLight,
    surfaceContainerHigh = UnifyColors.SurfaceElevatedLight,
    surfaceContainerHighest = UnifyColors.BorderLight,
    outline = UnifyColors.BorderLight,
    outlineVariant = UnifyColors.BorderSubtleLight,
    error = UnifyColors.StatusErrorLight,
    onError = Color.White,
    errorContainer = Color(0xFFFEF2F2),
    onErrorContainer = Color(0xFF991B1B),
)

private val UnifyShapes = Shapes(
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(14.dp),
    large = RoundedCornerShape(20.dp),
    extraLarge = RoundedCornerShape(24.dp),
)

private val UnifyTypography = Typography(
    headlineLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 30.sp,
        lineHeight = 36.sp,
        letterSpacing = (-0.75).sp,
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        lineHeight = 28.sp,
        letterSpacing = (-0.45).sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 15.5.sp,
        lineHeight = 21.sp,
        letterSpacing = (-0.15).sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 14.5.sp,
        lineHeight = 21.sp,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.5.sp,
        lineHeight = 17.sp,
    ),
)

@Composable
fun UnifyTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val semantic = if (darkTheme) UnifyDarkSemantic else UnifyLightSemantic
    CompositionLocalProvider(LocalUnifySemanticColors provides semantic) {
        MaterialTheme(
            colorScheme = if (darkTheme) UnifyDarkScheme else UnifyLightScheme,
            typography = UnifyTypography,
            shapes = UnifyShapes,
            content = content,
        )
    }
}
