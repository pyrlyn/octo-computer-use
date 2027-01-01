package octo.cli

import kotlin.system.exitProcess
import kotlinx.cinterop.*
import octo.abi.*
import platform.posix.fflush
import platform.posix.getchar

private fun fail(code: String, status: Int): Nothing {
    println("""{"error":"$code"}""")
    exitProcess(status)
}

@OptIn(ExperimentalForeignApi::class, ExperimentalUnsignedTypes::class)
private fun session(option: String): Int {
    val handle = octo_fixture_new_v1(OCTO_ABI_VERSION, option) ?: fail("INVALID_ARGUMENTS", 2)
    try {
        val buffer = UByteArray(65536)
        var length = 0
        while (true) {
            when (val byte = getchar()) {
                -1 -> return if (length == 0) 0 else 2
                10 -> {
                    val result = buffer.usePinned {
                        octo_fixture_call_v1(handle, it.addressOf(0), length.convert())?.toKString()
                    } ?: return 1
                    println(result)
                    fflush(null)
                    length = 0
                }
                else -> {
                    if (length == buffer.size) return 2
                    buffer[length++] = byte.toUByte()
                }
            }
        }
    } finally {
        octo_fixture_free_v1(handle)
    }
}

private fun validInspector(options: List<String>): Boolean {
    if (options.isEmpty()) return true
    val path = options.singleOrNull { it.startsWith("--snapshot=") } ?: return false
    if (path.substringAfter('=').isBlank()) return false
    if (options.size == 1) return true
    if (options.size != 2) return false
    val size = options.singleOrNull { it.startsWith("--size=") } ?: return false
    val dimensions = size.substringAfter('=').split('x', 'X')
    return dimensions.size == 2 && dimensions.all { (it.toIntOrNull() ?: 0) in 1..512 }
}

@OptIn(ExperimentalForeignApi::class)
fun main(args: Array<String>) {
    if (args.contentEquals(arrayOf("--help"))) {
        println("Usage: octo doctor --json | octo session --json [--fixture=SCENARIO | --browser=MODE] | octo inspect [--snapshot=FILE [--size=WxH]]")
        return
    }
    if (octo_abi_version() != OCTO_ABI_VERSION) fail("ABI_MISMATCH", 1)
    if (args.size in 2..3 && args[0] == "session" && args[1] == "--json") {
        when (session(args.getOrNull(2) ?: "--fixture=disabled")) {
            1 -> fail("ABI_CONTRACT_VIOLATION", 1)
            2 -> fail("INVALID_FRAME", 2)
        }
        return
    }
    if (!args.contentEquals(arrayOf("doctor", "--json")) &&
        !(args.firstOrNull() == "inspect" && validInspector(args.drop(1)))) {
        fail("INVALID_ARGUMENTS", 2)
    }
    val capability = octo_capabilities_json()?.toKString() ?: fail("ABI_CONTRACT_VIOLATION", 1)
    if (args.first() == "inspect") {
        if (!renderInspector(capability, args.drop(1).toTypedArray())) exitProcess(3)
    } else {
        println(capability)
    }
}
