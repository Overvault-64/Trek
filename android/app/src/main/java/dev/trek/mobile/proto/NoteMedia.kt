package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.put

/** One of a note's pictures, scaled to [maxPx] a side; [long]: of a long one, its "top" or all of it ("whole"). */
data class NoteAssetRequest(val noteId: String, val path: String, val maxPx: Int? = null, val long: String? = null) : ClientMessage {
    override fun encode(id: String?) = obj("note_asset", id) {
        put("note_id", noteId)
        put("path", path)
        maxPx?.let { put("max_px", it) }
        long?.let { put("long", it) }
    }
}

/** Keep a photo with the notes; [data]: a JPEG in base64. */
data class AddNoteImage(val noteId: String, val data: String, val name: String? = null) : ClientMessage {
    override fun encode(id: String?) = obj("add_note_image", id) {
        put("note_id", noteId)
        put("data", data)
        name?.let { put("name", it) }
    }
}

/** [length] bytes from [offset] of a file kept with the notes (`attachments/…`). */
data class NoteFileRequest(val path: String, val offset: Long, val length: Int) : ClientMessage {
    override fun encode(id: String?) = obj("note_file", id) {
        put("path", path)
        put("offset", offset)
        put("length", length)
    }
}

/** The reply to `note_asset`: the picture, as a JPEG. */
@Serializable
data class NoteAsset(
    val note_id: String = "", val path: String = "", val mime: String = "", val data: String = "",
    val width: Int? = null, val height: Int? = null, val cut: Boolean? = null,
)

/** The reply to `add_note_image`: where the computer keeps the photo, and the line that shows it. */
@Serializable
data class NoteImage(val note_id: String = "", val path: String = "", val markdown: String = "")

/** The reply to `note_file`: a piece, and how long the whole file is. */
@Serializable
data class NoteFileChunk(val path: String = "", val offset: Long = 0, val total: Long = 0, val bytes_b64: String = "", val mime: String = "")
