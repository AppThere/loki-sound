package app.loki.soundthere

import android.content.Context

/**
 * Hands the engine the app's context, so it can open the sound output (ffi/src/android.rs). cpal's
 * AAudio host reads it through JNI to open a stream; the engine library is loaded through JNA, which
 * sets nothing of the kind, so without this Play would report that the output did not open.
 */
object EngineAudio {
    @JvmStatic
    private external fun attach(context: Context): Boolean

    /** True when the engine has the context. Loads the library the JVM way, which is what lets it find [attach]. */
    fun attachTo(context: Context): Boolean = runCatching {
        System.loadLibrary("loki_ffi")
        attach(context.applicationContext)
    }.getOrElse { e ->
        android.util.Log.w(APP_NAME, "the engine's sound output has no Android context: ${e.message}")
        false
    }
}
