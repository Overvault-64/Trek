package dev.trek.mobile.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

/**
 * Whether a pull to refresh is under way: set it as the page is pulled, and it lets go once what
 * was asked for has come ([loading]). Never sooner than a moment: an answer that comes at once (the
 * computer is away) would leave the indicator hanging, as nothing ever told it to go.
 */
@Composable
internal fun rememberPulled(loading: Boolean): MutableState<Boolean> {
    val pulled = remember { mutableStateOf(false) }
    val busy by rememberUpdatedState(loading)
    LaunchedEffect(pulled.value) {
        if (!pulled.value) return@LaunchedEffect
        delay(500)
        snapshotFlow { busy }.first { !it }
        pulled.value = false
    }
    return pulled
}
