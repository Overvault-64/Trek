package dev.trek.mobile

import dev.trek.mobile.model.ComposerRules
import dev.trek.mobile.model.Dictated
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ImageUpload
import dev.trek.mobile.proto.MessageFiles
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.Uploads
import dev.trek.mobile.proto.fileSizeWords
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Photos, videos and files sent with a message, the images a message shows, and dictation, as Trek on iPhone has them. */
class UploadsTest {
    private fun obj(s: String): JsonObject = wireJson.parseToJsonElement(s).jsonObject

    @Test fun aMessageCarriesItsPhotosAndNamesItsFilesOnlyWhenThereAreAny() {
        val plain = obj(ClientMessage.Send("t", "hi", null).encode("1"))
        assertNull(plain["images"])
        assertNull(plain["files"])
        val o = obj(
            ClientMessage.Send(
                "t", "Here's a photo.", "steer", images = listOf(ImageUpload("image/jpeg", "AAEC")),
                files = listOf("0f8fad5b-d9cb-469f-a165-70867728950e"),
            ).encode("2"),
        )
        assertEquals("send", o["type"]!!.jsonPrimitive.content)
        val image = o["images"]!!.jsonArray.single().jsonObject
        assertEquals("image/jpeg", image["mime"]!!.jsonPrimitive.content)
        assertEquals("AAEC", image["data"]!!.jsonPrimitive.content)
        assertEquals("0f8fad5b-d9cb-469f-a165-70867728950e", o["files"]!!.jsonArray.single().jsonPrimitive.content)
    }

    @Test fun aNewThreadTakesPhotosAndFilesToo() {
        val o = obj(
            ClientMessage.NewThread(
                "p", "codex", null, "Look at this.", true, images = listOf(ImageUpload("image/jpeg", "AAEC")), files = listOf("id-1"),
            ).encode("4"),
        )
        assertEquals("AAEC", o["images"]!!.jsonArray.single().jsonObject["data"]!!.jsonPrimitive.content)
        assertEquals("id-1", o["files"]!!.jsonArray.single().jsonPrimitive.content)
        // Nothing picked: neither is named, for a computer that doesn't know them.
        val plain = obj(ClientMessage.NewThread("p", "codex", null, "Hello", true).encode("5"))
        assertEquals(null, plain["images"])
        assertEquals(null, plain["files"])
    }

    @Test fun aPieceOfAFileSaysWhereItStartsAndHowBigTheWholeIs() {
        val o = obj(ClientMessage.UploadPart("id-1", "clip.mov", 10_000_000, 4_194_304, "AAAA").encode("3"))
        assertEquals("upload_part", o["type"]!!.jsonPrimitive.content)
        assertEquals("id-1", o["upload_id"]!!.jsonPrimitive.content)
        assertEquals("clip.mov", o["name"]!!.jsonPrimitive.content)
        assertEquals(10_000_000L, o["total"]!!.jsonPrimitive.long)
        assertEquals(4_194_304L, o["offset"]!!.jsonPrimitive.long)
        assertEquals("AAAA", o["data"]!!.jsonPrimitive.content)
        assertEquals("3", o["id"]!!.jsonPrimitive.content)
        assertEquals(null, o["from"])
        // From this phone, the computer keeps it under the phone's name, not "iPhone".
        val from = obj(ClientMessage.UploadPart("id-1", "clip.mov", 1, 0, "AA", from = Uploads.FROM).encode("3"))
        assertEquals("Android", from["from"]!!.jsonPrimitive.content)
    }

    @Test fun aLongPictureIsATallScreenshotNotAPhonesScreen() {
        assertEquals(true, dev.trek.mobile.ui.isLongPicture(1000, 2700))
        assertEquals(false, dev.trek.mobile.ui.isLongPicture(1080, 2400))
        assertEquals(false, dev.trek.mobile.ui.isLongPicture(100, 2000))
    }

    @Test fun aMessagesImageIsAskedForByItemAndIndexAtASize() {
        val o = obj(ClientMessage.Attachment("t", "i-7", 1, 480, "top").encode("4"))
        assertEquals("attachment", o["type"]!!.jsonPrimitive.content)
        assertEquals("i-7", o["item_id"]!!.jsonPrimitive.content)
        assertEquals(1L, o["index"]!!.jsonPrimitive.long)
        assertEquals(480L, o["max_px"]!!.jsonPrimitive.long)
        assertEquals("top", o["long"]!!.jsonPrimitive.content)
        assertNull(obj(ClientMessage.Attachment("t", "i", 0).encode("5"))["max_px"])
    }

    @Test fun progressAndImagesAreReadAndDoneIsFalseUntilSaid() {
        val part = ServerMessage.decode("""{"type":"upload_progress","re":"a1","upload_id":"x","received":4194304,"total":9000000}""")
        assertEquals(ServerMessage.UploadProgress("a1", "x", 4_194_304, 9_000_000, false), part)
        val whole = ServerMessage.decode("""{"type":"upload_progress","re":"a2","upload_id":"x","received":9000000,"total":9000000,"done":true,"path":"/p"}""")
        assertTrue((whole as ServerMessage.UploadProgress).done)
        val image = ServerMessage.decode(
            """{"type":"attachment","re":"a3","thread_id":"t","item_id":"i","index":2,"mime":"image/jpeg","data":"/9j/","width":10,"height":20,"cut":true}""",
        ) as ServerMessage.AttachmentImage
        assertEquals(2, image.index)
        assertEquals("/9j/", image.data)
        assertTrue(image.cut)
    }

    @Test fun aFileGoesInPiecesOfFourMegabytesTheLastShortAndAnEmptyOneAsOneEmptyPiece() {
        assertEquals(listOf(0L to 0), Uploads.pieces(0))
        assertEquals(listOf(0L to 5), Uploads.pieces(5))
        val p = Uploads.pieces(Uploads.PIECE * 2L + 3)
        assertEquals(listOf(0L to Uploads.PIECE, Uploads.PIECE.toLong() to Uploads.PIECE, Uploads.PIECE * 2L to 3), p)
        assertEquals(listOf(0L to Uploads.PIECE), Uploads.pieces(Uploads.PIECE.toLong()))
    }

    @Test fun aFileOverTwoGigabytesIsRefusedBeforeAnythingGoes() {
        assertNull(Uploads.tooBig("a.mov", Uploads.MAX))
        assertEquals("a.mov is 2.15 GB: the most the computer takes is 2.15 GB", Uploads.tooBig("a.mov", Uploads.MAX + 1))
    }

    @Test fun sizesReadAsTheIphoneWritesThem() {
        assertEquals("820 bytes", fileSizeWords(820))
        assertEquals("820 KB", fileSizeWords(820_000))
        assertEquals("12.4 MB", fileSizeWords(12_400_000))
        assertEquals("1 MB", fileSizeWords(1_000_000))
        assertEquals("2.15 GB", fileSizeWords(2L shl 30))
    }

    @Test fun attachmentsSentWithNoWordsSayWhatTheyAre() {
        assertEquals("Here's a photo.", Uploads.caption(1, 0, 0))
        assertEquals("Here are 3 photos.", Uploads.caption(3, 0, 0))
        assertEquals("Here's a video.", Uploads.caption(0, 1, 0))
        assertEquals("Here are 2 files.", Uploads.caption(0, 0, 2))
        assertEquals("Here are 3 attachments.", Uploads.caption(1, 1, 1))
        assertEquals("0:42", Uploads.clock(42.4))
        assertEquals("1:02:05", Uploads.clock(3725.0))
    }

    @Test fun theFilesAMessageEndsWithComeOffItsWords() {
        val kept = "/Users/sam/Library/Application Support/dev.trek.Trek/uploads/iPhone 2026-12-22 at 09.15.02 Quarterly report.pdf"
        val (said, files) = MessageFiles.split("Look at this @\"$kept\" @/tmp/clip.mov")
        assertEquals("Look at this", said)
        assertEquals(listOf(kept, "/tmp/clip.mov"), files)
        assertEquals("Quarterly report.pdf", MessageFiles.displayName(kept))
        // One in the middle of a sentence stays in it; so does an address.
        assertEquals("Read @/tmp/a.txt first" to emptyList<String>(), MessageFiles.split("Read @/tmp/a.txt first"))
        assertEquals("mail sam@example.com" to emptyList<String>(), MessageFiles.split("mail sam@example.com"))
        assertEquals("clip.mov", MessageFiles.displayName("/a/clip.mov"))
        assertEquals("iPhone notes.txt", MessageFiles.displayName("/a/iPhone notes.txt"))
        assertEquals("clip.mov", MessageFiles.displayName("/u/Android 2026-12-22 at 05.10.44 clip.mov"))
    }

    @Test fun somethingAttachedCanBeSentWithNoWords() {
        assertEquals(ComposerRules.Button.SEND, ComposerRules.button(working = false, text = "", attached = true))
        assertEquals(ComposerRules.Button.SEND, ComposerRules.button(working = true, text = "", attached = true))
        assertEquals(ComposerRules.Button.OFF, ComposerRules.button(working = false, text = " ", attached = false))
    }

    @Test fun dictationKeepsClosedRoundsAndRevisesTheLiveOneThenFollowsWhatWasTyped() {
        var d = Dictated().revise("it is can")
        d = d.revise("it is. Can you make the button")
        assertEquals("it is. Can you make the button", d.text)
        d = d.settle().revise("bigger")
        assertEquals("it is. Can you make the button bigger", d.text)
        assertEquals("Fix this: it is. Can you make the button bigger", d.mergedInto("Fix this:"))
        assertEquals("Line one\nit is. Can you make the button bigger", d.mergedInto("Line one\n"))
        assertEquals("typed", Dictated().mergedInto("typed"))
        assertEquals(Dictated(), Dictated().revise("  ").settle())
        assertEquals(0f, Dictated.level(-5f))
        assertEquals(1f, Dictated.level(12f))
    }
}
