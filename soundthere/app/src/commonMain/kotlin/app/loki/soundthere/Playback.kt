package app.loki.soundthere

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import com.appthere.loki.kit.WorkspaceContext
import kotlinx.coroutines.CompletableDeferred
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject

/**
 * The playhead while the engine plays. The engine plays the session itself (ffi/src/transport.rs):
 * Play, Stop and Locate are its `transport.*` commands, and the sound never reaches this side. What
 * moves here is the playhead, read with `loki.transport` once a frame, so the arrangement and the
 * clock follow it without re-reading the whole session. Null while stopped: they show the session's.
 */
object LivePlayhead {
    var position by mutableStateOf<Long?>(null)
}

/** The playhead to draw: the live one while playing, else the session's. */
fun playheadOf(state: JsonElement?): Long =
    LivePlayhead.position ?: (docOf(state).obj()?.get("transport").long("position") ?: 0L)

/**
 * While the session says it is playing, read the playhead every frame. When playback ends by itself
 * (the end of a selection), the session is read again, so the transport shows it stopped. Says once
 * per Play when there is no output device (the engine plays silently) or the output failed.
 */
@Composable
fun FollowPlayback(ws: WorkspaceContext?) {
    val playing = docOf(ws?.state).obj()?.get("transport").bool("playing") == true
    LaunchedEffect(playing, ws != null) {
        if (!playing || ws == null) {
            LivePlayhead.position = null
            return@LaunchedEffect
        }
        var told = false
        while (true) {
            val answer = CompletableDeferred<JsonElement?>()
            ws.call("loki.transport", JsonObject(emptyMap())) { answer.complete(it) }
            val t = answer.await() ?: break
            t.long("position")?.let { LivePlayhead.position = it }
            if (!told) {
                told = true
                val why = t.str("trouble")
                if (why != null) ws.status("Playback: $why")
                else if (t.bool("silent") == true) ws.status("No audio output device: the session plays without sound")
            }
            if (t.bool("playing") != true) {
                t.str("trouble")?.let { ws.status("Playback stopped: $it") }
                ws.refresh()
                break
            }
            withFrameNanos { }
        }
    }
}
