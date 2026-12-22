package dev.trek.mobile.ui

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow

/**
 * A scroll that keeps a reader at the end there as the page grows, and leaves anyone else where
 * they are, as the thread does (TranscriptPlace). It opens at the end. Any move that isn't its
 * own (a finger, TalkBack, a keyboard) says whether the reader is at the end.
 */
@Composable
fun rememberFollowingScroll(): ScrollState {
    val scroll = rememberScrollState()
    val place = remember { Following() }
    LaunchedEffect(scroll) {
        snapshotFlow { scroll.maxValue }.collect { end ->
            if (place.following && scroll.value != end) {
                place.auto = true
                try { scroll.scrollTo(end) } finally { place.auto = false }
            }
        }
    }
    LaunchedEffect(scroll) {
        snapshotFlow { scroll.value }.collect { v -> if (!place.auto) place.following = v >= scroll.maxValue - 4 }
    }
    return scroll
}

private class Following {
    var following by mutableStateOf(true)
    var auto = false
}
