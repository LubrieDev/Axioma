import java.security.MessageDigest
import javax.inject.Inject
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val supportedAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86")
val selectedAbis = providers.gradleProperty("axiomaAbis").orElse("arm64-v8a,x86_64")
    .get().split(',').map { it.trim() }
require(selectedAbis.isNotEmpty() && selectedAbis.distinct().size == selectedAbis.size
    && selectedAbis.all { it in supportedAbis }) { "Unsupported or duplicate axiomaAbis." }
val buildId = providers.gradleProperty("axiomaBuildId").orElse("default").get()
val logicalBuildIds = supportedAbis + listOf("default", "universal", "tests")
require(buildId in logicalBuildIds + logicalBuildIds.map { "release-$it" }) { "Invalid axiomaBuildId." }
val testVariant = providers.gradleProperty("axiomaTestBuildType").orElse("debug").get()
require(testVariant in listOf("debug", "release")) { "Invalid axiomaTestBuildType." }
val releaseStore = providers.environmentVariable("AXIOMA_KEYSTORE_PATH").orNull
layout.buildDirectory.set(rootProject.layout.projectDirectory.dir("artifacts/android/.build/$buildId/app"))

android {
    namespace = "org.axioma.calculator"
    compileSdk = 36
    buildToolsVersion = "35.0.0"
    ndkVersion = "28.2.13676358"
    testBuildType = testVariant

    defaultConfig {
        applicationId = "org.axioma.calculator"
        minSdk = 26
        targetSdk = 36
        versionCode = 5
        versionName = "0.2.0"
        testInstrumentationRunner = "org.axioma.calculator.SmokeInstrumentation"

        ndk {
            abiFilters += selectedAbis
        }
    }

    signingConfigs {
        if (releaseStore != null) {
            create("permanentRelease") {
                storeFile = file(releaseStore)
                storePassword = providers.environmentVariable("AXIOMA_KEYSTORE_PASSWORD").get()
                keyAlias = providers.environmentVariable("AXIOMA_KEY_ALIAS").get()
                keyPassword = providers.environmentVariable("AXIOMA_KEY_PASSWORD").get()
            }
        }
    }
    buildTypes {
        // Function graphs are unfinished: the published app shows the entry dimmed.
        val graphing = providers.gradleProperty("axiomaGraphing").orNull?.toBooleanStrict()
        debug {
            buildConfigField("boolean", "GRAPHING", "${graphing ?: true}")
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-dev"
        }
        release {
            isDebuggable = false
            buildConfigField("boolean", "GRAPHING", "${graphing ?: false}")
            if (releaseStore != null) { signingConfig = signingConfigs.getByName("permanentRelease") }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        buildConfig = true
    }
}

tasks.register("verifyRendererAssets") {
    group = "verification"
    description = "Verify the pinned offline MathJax files against their recorded hashes."
    doLast {
        val root = file("src/main/assets/renderer/vendor")
        val manifest = groovy.json.JsonSlurper().parse(root.resolve("manifest.json")) as Map<*, *>
        val entries = manifest["files"] as List<*>
        val expectedPaths = mutableSetOf("manifest.json")
        for (entry in entries) {
            val record = entry as Map<*, *>
            val path = record["path"] as String
            check(!path.contains("..") && !path.startsWith("/")) { "Invalid renderer asset path: $path" }
            val asset = root.resolve(path)
            check(asset.isFile) { "Missing renderer asset: $path" }
            val hash = MessageDigest.getInstance("SHA-256").digest(asset.readBytes())
                .joinToString("") { "%02x".format(it) }
            check(hash == record["sha256"]) { "Renderer asset hash mismatch: $path" }
            expectedPaths.add(path)
        }
        val actualPaths = root.walkTopDown().filter { it.isFile }.map { it.relativeTo(root).invariantSeparatorsPath }.toSet()
        check(actualPaths == expectedPaths) { "Unrecorded renderer assets detected." }
        println("Offline MathJax: ${entries.size} pinned assets verified")
    }
}
tasks.named("preBuild") { dependsOn("verifyRendererAssets") }

tasks.register("verifyOwnRuntime") {
    group = "verification"
    description = "Audit native/Java dependencies and the allowed presentation assets."
    dependsOn("verifyRendererAssets")
    doLast {
        for (name in listOf("debugRuntimeClasspath", "releaseRuntimeClasspath", "${testVariant}AndroidTestRuntimeClasspath")) {
            val external = configurations.getByName(name).incoming.resolutionResult.allComponents
                .map { it.id }
                .filterIsInstance<org.gradle.api.artifacts.component.ModuleComponentIdentifier>()
                .map { "${it.group}:${it.module}" }
            val unexpected = external.filterNot { it in allowedRuntimeModules }
            check(unexpected.isEmpty()) { "Unreviewed runtime dependencies in $name: $unexpected" }
            println("$name: ${external.sorted()} reviewed; MathJax presentation assets audited separately")
        }
    }
}

dependencies {
    implementation("net.java.dev.jna:jna:5.19.1@aar")
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

// Every runtime module needs a THIRD_PARTY_NOTICES.md entry before it is added here.
val allowedRuntimeModules = setOf(
    "net.java.dev.jna:jna",
    "org.jetbrains.kotlin:kotlin-stdlib",
    "org.jetbrains:annotations",
)

val rustWorkspace = rootProject.layout.projectDirectory
val rustSources = rustWorkspace.files("Cargo.toml", "Cargo.lock", "rust-toolchain.toml").plus(
    rustWorkspace.dir("crates").asFileTree.matching { exclude("**/target/**") })

abstract class CargoNdkTask @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE) abstract val sources: ConfigurableFileCollection
    @get:Input abstract val abis: ListProperty<String>
    @get:Input abstract val release: Property<Boolean>
    @get:Input abstract val minSdk: Property<Int>
    @get:Internal abstract val workspace: DirectoryProperty
    @get:Internal abstract val ndkDirectory: DirectoryProperty
    @get:OutputDirectory abstract val output: DirectoryProperty

    @TaskAction fun build() {
        output.get().asFile.deleteRecursively()
        exec.exec {
            workingDir = workspace.get().asFile
            environment("ANDROID_NDK_HOME", ndkDirectory.get().asFile.absolutePath)
            // Rust writes source paths into the library, and they hold the builder's user name.
            environment("CARGO_ENCODED_RUSTFLAGS", "--remap-path-prefix=" + System.getProperty("user.home") + "=/build")
            commandLine(buildList {
                addAll(listOf("cargo", "ndk", "--platform", minSdk.get().toString(), "-o", output.get().asFile.absolutePath))
                abis.get().forEach { addAll(listOf("-t", it)) }
                addAll(listOf("build", "--locked", "-p", "axioma-ffi"))
                if (release.get()) add("--release")
            })
        }
    }
}

abstract class UniffiBindingsTask @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE) abstract val sources: ConfigurableFileCollection
    @get:Internal abstract val workspace: DirectoryProperty
    @get:OutputDirectory abstract val output: DirectoryProperty

    @TaskAction fun generate() {
        val root = workspace.get().asFile
        val out = output.get().asFile.apply { deleteRecursively(); mkdirs() }
        exec.exec { workingDir = root; commandLine("cargo", "build", "--locked", "-p", "axioma-ffi") }
        val hostLibrary = root.resolve("target/debug").listFiles().orEmpty()
            .single { it.nameWithoutExtension.removePrefix("lib") == "axioma_ffi" && it.extension in setOf("so", "dylib", "dll") }
        exec.exec {
            workingDir = root
            commandLine("cargo", "run", "--locked", "-q", "-p", "axioma-ffi", "--features", "bindgen", "--bin", "uniffi-bindgen", "--",
                "generate", "--no-format", "--library", hostLibrary.absolutePath, "--language", "kotlin", "--out-dir", out.absolutePath)
        }
        // This appeared in Android 9, and Axioma installs on Android 8.
        val fence = "java.lang.ref.Reference.reachabilityFence"
        val bindings = out.walkTopDown().single { it.name == "axioma_ffi.kt" }
        val text = bindings.readText()
        check(fence in text) { "The bindings no longer call $fence: drop its replacement." }
        bindings.writeText(text.replace(fence, "org.axioma.calculator.keepReachable"))
    }
}

val uniffiBindings = tasks.register<UniffiBindingsTask>("uniffiBindings") {
    sources.from(rustSources)
    workspace.set(rustWorkspace)
}

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar { it.uppercase() }
        val cargo = tasks.register<CargoNdkTask>("cargoNdk$name") {
            sources.from(rustSources)
            abis.set(selectedAbis)
            release.set(variant.buildType == "release")
            minSdk.set(variant.minSdk.apiLevel)
            workspace.set(rustWorkspace)
            ndkDirectory.set(androidComponents.sdkComponents.ndkDirectory)
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargo, CargoNdkTask::output)
        variant.sources.java?.addGeneratedSourceDirectory(uniffiBindings, UniffiBindingsTask::output)
    }
}
