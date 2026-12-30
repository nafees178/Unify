package org.unify.bridge

/**
 * Bridge contract between Kotlin Android services and the shared Rust core (unify-ffi).
 */
object UnifyCoreBridge {
    const val PROTOCOL_MAJOR: Int = 1
    const val PROTOCOL_MINOR: Int = 0

    init {
        try {
            System.loadLibrary("unify_ffi")
        } catch (_: UnsatisfiedLinkError) {
            // Native library unavailable in JVM unit test environment.
        }
    }

    external fun nativeProtocolVersion(): Int
}
