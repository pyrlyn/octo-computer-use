package octo.cli

import octo.terminal.showInspector

internal fun renderInspector(capabilities: String, args: Array<String>): Boolean {
    showInspector(capabilities, args)
    return true
}
