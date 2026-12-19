plugins {
    kotlin("multiplatform")
}

kotlin {
    macosArm64("appleArm")
    macosX64("appleX64")
    linuxArm64("linuxArm")
    linuxX64("linuxX64")
    sourceSets.commonMain.dependencies {
        implementation("io.github.pyrlyn:tessera-widgets")
    }
}
