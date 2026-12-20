package octo.cli

internal fun renderInspector(capabilities: String, args: Array<String>): Boolean {
    println("""{"error":"INSPECT_UNAVAILABLE","capabilities":$capabilities}""")
    return false
}
