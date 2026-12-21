// `cargo xtask android bridges`' init script (xtask/src/android/bridges.rs): run on the showcase's Gradle project with
// every KompozR Android module included (`-Pkompozr.crate=showcase`), it adds the task `kompozrBridges`, which builds
// each module's release AAR and writes what the prebuilt bridges are made of to the file `-Pkompozr.bridgesList`
// names, one record a line, fields split by tabs:
//
//   module    <gradle path>    <its release AAR>    (its namespace is its manifest's package there)
//   uses      <gradle path>    <group:artifact>          one a dependency the module's release build runs with
//   artifact  <group:artifact:version>    <file>          the app's release build's, every module included: the one
//                                                          version Gradle chose for each (no module gets another)
//
// The task only resolves and lists; xtask dexes the classes (d8) and lays the bridges out. Not in the apps' projects:
// an app's Gradle build never runs it.

val kompozrBridgesList: String? = gradle.startParameter.projectProperties["kompozr.bridgesList"]

fun kompozrResolved(project: Project, configuration: String): List<Pair<String, File>> =
    // (the external modules' artifacts alone: the KompozR modules a build depends on are bridges of their own)
    project.configurations.getByName(configuration).incoming
        .artifactView { componentFilter { it is org.gradle.api.artifacts.component.ModuleComponentIdentifier } }
        .artifacts.artifacts.map {
            val id = it.id.componentIdentifier as org.gradle.api.artifacts.component.ModuleComponentIdentifier
            "${id.group}:${id.module}:${id.version}" to it.file
        }

gradle.projectsEvaluated {
    val root = rootProject
    val modules = root.subprojects.filter { it.plugins.hasPlugin("com.android.library") }
    val app = root.subprojects.firstOrNull { it.plugins.hasPlugin("com.android.application") }
        ?: throw GradleException("kompozrBridges: the project has no app module")
    root.tasks.register("kompozrBridges") {
        for (module in modules) dependsOn("${module.path}:bundleReleaseAar")
        doLast {
            val out = File(kompozrBridgesList ?: throw GradleException("kompozrBridges: no -Pkompozr.bridgesList"))
            val lines = mutableListOf<String>()
            for (module in modules.sortedBy { it.path }) {
                val aar = module.layout.buildDirectory.dir("outputs/aar").get().asFile
                    .listFiles { f -> f.name.endsWith("-release.aar") }?.singleOrNull()
                    ?: throw GradleException("${module.path}: no release AAR in build/outputs/aar")
                lines += "module\t${module.path}\t${aar.path}"
                for ((id, _) in kompozrResolved(module, "releaseRuntimeClasspath")) {
                    lines += "uses\t${module.path}\t${id.substringBeforeLast(':')}"
                }
            }
            for ((id, file) in kompozrResolved(app, "releaseRuntimeClasspath")) {
                lines += "artifact\t$id\t${file.path}"
            }
            out.parentFile.mkdirs()
            out.writeText(lines.distinct().joinToString("") { "$it\n" })
        }
    }
}
