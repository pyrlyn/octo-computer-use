import java.io.ByteArrayOutputStream
import org.jetbrains.kotlin.gradle.plugin.mpp.KotlinNativeTarget
import org.jetbrains.kotlin.gradle.plugin.mpp.NativeBuildType

buildscript {
    configurations.classpath { resolutionStrategy.activateDependencyLocking() }
}

plugins {
    kotlin("multiplatform") version "2.4.21"
}

dependencyLocking {
    lockAllConfigurations()
    lockMode.set(LockMode.STRICT)
}

val os = System.getProperty("os.name")
val arch = System.getProperty("os.arch")
val apple = os.startsWith("Mac")
val windows = os.startsWith("Windows")
val arm = arch == "aarch64" || arch == "arm64"
val desktopUi = findProject(":terminal-ui") != null
val headerDir = file("../../crates/ffi/include")
val rustTargetDir = providers.environmentVariable("OCTO_RUST_LIB_DIR")
    .map { file(it) }.orElse(file("../../target/debug"))
val host: KotlinNativeTarget = kotlin.run {
    when {
        apple && arm -> macosArm64("host")
        apple && arch == "x86_64" -> macosX64("host")
        os.startsWith("Linux") && arm -> linuxArm64("host")
        os.startsWith("Linux") && (arch == "x86_64" || arch == "amd64") -> linuxX64("host")
        windows && (arch == "x86_64" || arch == "amd64") -> mingwX64("host")
        else -> error("Unsupported Kotlin/Native host: ${os} ${arch}")
    }
}
host.compilations.getByName("main").apply {
    cinterops.create("octo") {
        definitionFile.set(file("src/nativeInterop/cinterop/octo.def"))
        includeDirs(headerDir)
    }
    defaultSourceSet.kotlin.srcDir("src/cli/kotlin")
    defaultSourceSet.kotlin.srcDir(if (desktopUi) "src/tessera/kotlin" else "src/plain/kotlin")
    if (desktopUi) defaultSourceSet.dependencies { implementation(project(":terminal-ui")) }
}
host.binaries.executable {
    baseName = "octo"
    entryPoint = "octo.cli.main"
    linkerOpts(rustTargetDir.get().resolve("libocto_ffi.a").path)
    linkTaskProvider.configure { inputs.file(rustTargetDir.map { it.resolve("libocto_ffi.a") }) }
    if (os.startsWith("Linux")) linkerOpts("-ldl", "-lpthread", "-lm")
    if (windows) linkerOpts("-lws2_32", "-luserenv", "-lbcrypt", "-lntdll")
}
val debug = host.binaries.getExecutable(NativeBuildType.DEBUG)
val expected = """{"abi_version":1,"adapters":[],"live_input":false}"""
tasks.register<Exec>("smokeCli") {
    dependsOn(debug.linkTaskProvider)
    commandLine(debug.outputFile, "doctor", "--json")
    val receipt = ByteArrayOutputStream()
    standardOutput = receipt
    doLast {
        check(receipt.toString(Charsets.UTF_8).trim() == expected) { "Unexpected Octo output: $receipt" }
        println(receipt.toString(Charsets.UTF_8).trim())
    }
}
