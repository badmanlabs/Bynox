package com.bynox.native

/**
 * Clean Kotlin/JNI contract matching `crates/bynox-core/src/ffi.rs` and the
 * `DownloadTask` / `FilterPill` / `TransferDetailScreen` UI shapes from your Android app.
 *
 * When building the `.so` with cargo-ndk (see BUILD_ANDROID.md), add a thin JNI wrapper
 * exporting `Java_com_bynox_native_BynoxNative_nativeHandleCommandJson`.
 */
object BynoxNative {
    init {
        System.loadLibrary("bynox_core")
    }

    external fun nativeHandleCommandJson(commandJson: String): String

    fun ping(): String =
        nativeHandleCommandJson("""{"op":"ping"}""")

    fun addTask(url: String, outputPath: String, title: String? = null): String {
        val titleJson = if (title != null) ""","title":"${escape(title)}"""" else ""
        return nativeHandleCommandJson(
            """{"op":"addTask","url":"${escape(url)}","outputPath":"${escape(outputPath)}"$titleJson}"""
        )
    }

    fun togglePauseOrRetry(id: Long): String =
        nativeHandleCommandJson("""{"op":"togglePauseOrRetry","id":$id}""")

    fun updateTaskLink(id: Long, newUrl: String): String =
        nativeHandleCommandJson("""{"op":"updateTaskLink","id":$id,"newUrl":"${escape(newUrl)}"}""")

    fun updateSpeedLimit(id: Long, limitBytesPerSec: Long): String =
        nativeHandleCommandJson("""{"op":"updateSpeedLimit","id":$id,"limitBytesPerSec":$limitBytesPerSec}""")

    fun snapshot(): String =
        nativeHandleCommandJson("""{"op":"snapshot"}""")

    fun exportBackup(): String =
        nativeHandleCommandJson("""{"op":"exportBackup"}""")

    private fun escape(value: String): String =
        value.replace("\\", "\\\\").replace("\"", "\\\"")
}
