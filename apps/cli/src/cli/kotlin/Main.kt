package octo.cli

import kotlin.system.exitProcess
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.toKString
import octo.abi.OCTO_ABI_VERSION
import octo.abi.octo_abi_version
import octo.abi.octo_capabilities_json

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
        println("Usage: octo doctor --json | octo inspect [--snapshot=FILE [--size=WxH]]")
        return
    }
    if (!(args.contentEquals(arrayOf("doctor", "--json")) || args.firstOrNull() == "inspect" && validInspector(args.drop(1)))) {
        println("""{"error":"INVALID_ARGUMENTS"}""")
        exitProcess(2)
    }
    if (octo_abi_version().toUInt() != OCTO_ABI_VERSION.toUInt()) {
        println("""{"error":"ABI_MISMATCH"}""")
        exitProcess(1)
    }
    val capability = octo_capabilities_json()?.toKString() ?: run {
        println("""{"error":"ABI_CONTRACT_VIOLATION"}""")
        exitProcess(1)
    }
    if (args.first() == "inspect") {
        if (!renderInspector(capability, args.drop(1).toTypedArray())) exitProcess(3)
    } else {
        println(capability)
    }
}
