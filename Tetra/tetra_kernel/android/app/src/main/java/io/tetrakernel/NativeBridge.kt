package io.tetrakernel

object NativeBridge {
    init { System.loadLibrary("tetrakernel") }
    external fun tkInit(): Int
    external fun tkGetVersion(): String
    external fun tkRingCreate(name: String, capacity: Long): Long
    external fun tkRingPush(ringPtr: Long, data: ByteArray, len: Int): Int
    external fun tkRingPop(ringPtr: Long, len: Int): ByteArray?
    external fun tkKillSwitch(): Boolean
    external fun tkBenchmarkArena(ops: Int): Long
    fun isEnabled(): Boolean = !tkKillSwitch()
    fun benchmarkString(ops: Int = 10000): String {
        val ns = tkBenchmarkArena(ops)
        val ms = ns / 1_000_000.0
        val perOpNs = ns.toDouble() / ops
        return "%,d ops in %.1f ms (%.1f ns/op)".format(ops, ms, perOpNs)
    }
    val version: String get() = tkGetVersion()
}
