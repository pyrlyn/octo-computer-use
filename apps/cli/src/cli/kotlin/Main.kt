package octo.cli

import kotlin.system.exitProcess
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.toKString
import octo.abi.OCTO_ABI_VERSION
import octo.abi.octo_abi_version
import octo.abi.octo_capabilities_json

@OptIn(ExperimentalForeignApi::class)
fun main(args: Array<String>) {
    if (args.contentEquals(arrayOf("--help"))) {
        println("Usage: octo doctor --json | octo inspect")
        return
    }
    if (!(args.contentEquals(arrayOf("doctor", "--json")) || args.firstOrNull() == "inspect" && args.drop(1).all { it.startsWith("--snapshot=") || it.startsWith("--size=") })) {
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
