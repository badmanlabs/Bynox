package com.badmanlabs.bynox

/**
 * Safe bridge to the Rust `bynox-core` native library (`libbynox_core.so` + `libbynox_jni.so`).
 * If native `.so` binaries are not bundled in a local debug build, it gracefully degrades
 * without crashing the app.
 */
object BynoxNative {
    val isLoaded: Boolean by lazy {
        try {
            System.loadLibrary("bynox_core")
            System.loadLibrary("bynox_jni")
            true
        } catch (_: UnsatisfiedLinkError) {
            false
        }
    }

    private external fun nativeHandleCommandJson(commandJson: String): String

    fun dispatch(commandJson: String): String? {
        if (!isLoaded) return null
        return runCatching { nativeHandleCommandJson(commandJson) }.getOrNull()
    }

    fun ping(): String? = dispatch("""{"op":"ping"}""")

    fun addTask(url: String, outputPath: String, title: String? = null): String? {
        val titleField = if (!title.isNullOrBlank()) ""","title":"${escapeJson(title)}"""" else ""
        return dispatch(
            """{"op":"addTask","url":"${escapeJson(url)}","outputPath":"${escapeJson(outputPath)}"$titleField}"""
        )
    }

    fun togglePauseOrRetry(id: Long): String? =
        dispatch("""{"op":"togglePauseOrRetry","id":$id}""")

    fun updateTaskLink(id: Long, newUrl: String): String? =
        dispatch("""{"op":"updateTaskLink","id":$id,"newUrl":"${escapeJson(newUrl)}"}""")

    fun updateSpeedLimit(id: Long, limitBytesPerSec: Long): String? =
        dispatch("""{"op":"updateSpeedLimit","id":$id,"limitBytesPerSec":$limitBytesPerSec}""")

    fun snapshot(): String? =
        dispatch("""{"op":"snapshot"}""")

    fun exportBackup(): String? =
        dispatch("""{"op":"exportBackup"}""")

    private fun escapeJson(value: String): String =
        value
            .replace("\\", "\\\\")
            .replace("\"", "\\\"")
            .replace("\n", "\\n")
            .replace("\r", "\\r")
            .replace("\t", "\\t")
}
