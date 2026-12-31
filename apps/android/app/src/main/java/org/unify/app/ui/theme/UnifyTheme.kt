package org.unify.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Unify exact graphite + restrained indigo palette matching the visual design system. */
object UnifyColors {
    val BackgroundDark = Color(0xFF101318)
    val SidebarDark = Color(0xFF151820)
    val SurfaceDark = Color(0xFF1A1F28)
    val SurfaceElevatedDark = Color(0xFF232936)
    val BorderDark = Color(0xFF2B303B)
    val AccentDark = Color(0xFFA5A6FA)
    val TextPrimaryDark = Color(0xFFF1F5F9)
    val TextSecondaryDark = Color(0xFF929BAA)
    val Connected = Color(0xFF72D6AD)
    val Warning = Color(0xFFFBBF24)
    val Danger = Color(0xFFF87171)

    val BackgroundLight = Color(0xFFF5F7FA)
    val SurfaceLight = Color(0xFFFFFFFF)
    val SurfaceElevatedLight = Color(0xFFE9EDF4)
    val BorderLight = Color(0xFFDCE2EC)
    val AccentLight = Color(0xFF4F46E5)
    val TextPrimaryLight = Color(0xFF0F172A)
    val TextSecondaryLight = Color(0xFF475569)
}

private val UnifyDarkScheme = darkColorScheme(
    primary = UnifyColors.AccentDark,
    onPrimary = Color(0xFF0E1117),
    primaryContainer = Color(0xFF252B48),
    onPrimaryContainer = UnifyColors.AccentDark,
    secondary = UnifyColors.Connected,
    onSecondary = Color(0xFF0B1F16),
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
    surfaceContainerHighest = Color(0xFF2D3545),
    outline = UnifyColors.BorderDark,
    outlineVariant = Color(0xFF1F2532),
    error = UnifyColors.Danger,
    onError = Color(0xFF1F0909),
)

private val UnifyLightScheme = lightColorScheme(
    primary = UnifyColors.AccentLight,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFE0E7FF),
    onPrimaryContainer = Color(0xFF312E81),
    secondary = Color(0xFF059669),
    onSecondary = Color.White,
    background = UnifyColors.BackgroundLight,
    onBackground = UnifyColors.TextPrimaryLight,
    surface = UnifyColors.SurfaceLight,
    onSurface = UnifyColors.TextPrimaryLight,
    surfaceVariant = UnifyColors.SurfaceElevatedLight,
    onSurfaceVariant = UnifyColors.TextSecondaryLight,
    outline = UnifyColors.BorderLight,
    outlineVariant = Color(0xFFE7EBF2),
    error = Color(0xFFDC2626),
    onError = Color.White,
)

private val UnifyShapes = Shapes(
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(20.dp),
)

private val UnifyTypography = Typography(
    headlineLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 28.sp,
        lineHeight = 34.sp,
        letterSpacing = (-0.5).sp,
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        lineHeight = 28.sp,
        letterSpacing = (-0.3).sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
    ),
)

@Composable
fun UnifyTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    MaterialTheme(
        colorScheme = if (darkTheme) UnifyDarkScheme else UnifyLightScheme,
        typography = UnifyTypography,
        shapes = UnifyShapes,
        content = content,
    )
}
