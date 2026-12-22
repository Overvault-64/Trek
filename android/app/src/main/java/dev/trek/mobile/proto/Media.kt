package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.put

/** The computer sends files a thread names: pictures in answers, and videos (feature `media`). */
const val FEATURE_MEDIA = "media"

/**
 * A file the thread names (`media`): an image fitting `maxPx` a side, or `length` bytes of a video
 * from `offset`. `long`: of a long picture, its "top" (as tall as it's wide) or all of it ("whole").
 */
data class MediaRequest(
    val threadId: String,
    val path: String,
    val maxPx: Int? = null,
    val offset: Long = 0,
    val length: Int? = null,
    val long: String? = null,
) : ClientMessage {
    override fun encode(id: String?) = obj("media", id) {
        put("thread_id", threadId)
        put("path", path)
        put("offset", offset)
        maxPx?.let { put("max_px", it) }
        length?.let { put("length", it) }
        long?.let { put("long", it) }
    }
}

/** The reply to `media`: a picture whole, scaled down, or a piece of a video. */
@Serializable
data class MediaChunk(
    val thread_id: String? = null,
    val path: String = "",
    val mime: String = "",
    val offset: Long = 0,
    val total: Long = 0,
    val bytes_b64: String = "",
    val width: Int? = null,
    val height: Int? = null,
    /** It's the top of a long picture. */
    val cut: Boolean? = null,
)
