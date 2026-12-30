package org.unify.bridge

/**
 * Bridge contract between Kotlin Android services and the shared Rust core (unify-ffi).
 * Native `.so` loading is gated on NDK cross-compilation (SP10).
 */
object UnifyCoreBridge {
    const val PROTOCOL_MAJOR: Int = 1
    const val PROTOCOL_MINOR: Int = 0
}
