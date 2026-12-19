package octo.terminal

import tessera.ui.AppConfig
import tessera.ui.runApp
import tessera.widgets.keyHints

fun showInspector(capabilities: String, args: Array<String>) = runApp(args, AppConfig(title = "Octo Inspector")) {
    column(gap = 1) {
        text("Octo Computer Use")
        text("Rust ABI status")
        text(capabilities)
        keyHints()
    }
    onKey("esc", "quit") { quit() }
}
