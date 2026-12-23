package com.romainlabs.tetramesh.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/**
 * TetraMesh Material 3 theme (Section 21.2).
 *
 * The palette is intentionally restrained; the app defers to system dark mode.
 * Status colours (healthy / degraded / suspend) are defined here so the
 * dashboard, permission centre, and resource monitor agree on meaning
 * (Section 27.2 — no colour implies a state that is actually Unknown).
 */

private val TetraBlue = Color(0xFF3F6DF6)
private val TetraBlueDark = Color(0xFF9DB6FF)

/** Healthy state — used for verified, positive signals only (Section 27.2). */
val StatusHealthy = Color(0xFF2E7D32)

/** Degraded state — e.g. battery saver active (Section 22.3). */
val StatusDegraded = Color(0xFFEF6C00)

/** Suspend / rejected state — e.g. battery below floor (Section 22.3). */
val StatusSuspend = Color(0xFFC62828)

/** Unknown state — explicitly displayed, never rendered as healthy (Section 26.2). */
val StatusUnknown = Color(0xFF757575)

private val LightColors = lightColorScheme(
    primary = TetraBlue,
    onPrimary = Color.White,
)

private val DarkColors = darkColorScheme(
    primary = TetraBlueDark,
    onPrimary = Color.Black,
)

@Composable
fun TetraMeshTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    MaterialTheme(
        colorScheme = if (darkTheme) DarkColors else LightColors,
        content = content,
    )
}
