import org.gradle.api.GradleException

pluginManagement {
    repositories {
        gradlePluginPortal()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositories { mavenCentral() }
}

rootProject.name = "octo-cli"
val tesseraCheckout = providers.environmentVariable("OCTO_TESSERA_DIR").orNull
if (!tesseraCheckout.isNullOrBlank()) {
    if (System.getProperty("os.name").startsWith("Windows", ignoreCase = true)) {
        throw GradleException("Tessera currently targets macOS and Linux. Build plain Kotlin CLI on Windows.")
    }
    val checkout = file(tesseraCheckout)
    val pinned = "e1af8e55ecefdc5ae2434e22244107cbb98fd4c8"
    val state = providers.exec {
        commandLine("git", "-C", checkout.absolutePath, "rev-parse", "HEAD")
    }.standardOutput.asText.get().trim()
    if (state != pinned) throw GradleException("Use Tessera commit ${pinned}; found ${state}.")
    includeBuild(checkout)
    include(":terminal-ui")
    project(":terminal-ui").projectDir = file("../../packages/terminal-ui")
}
