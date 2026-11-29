def _gradle_java_compile_impl(ctx):
    sources = glob(ctx["srcs"])
    if ctx["capability"] == "metadata":
        return {"affected_inputs": sources}
    jars = _collect_transitive(ctx["deps"], "transitive_compile_jars", [])
    java_home = ctx["attr"].get("java_home") or host_env("JAVA_HOME") or _parent_dir(_parent_dir(host_path_canonicalize(_version_manager_tool("javac", host_which("javac")))))
    javac = java_home + "/bin/javac"
    classes = declare_output("classes")
    if sources:
        run_action(
            argv = [javac] + (ctx["attr"].get("compiler_args") or ["-encoding", "UTF-8", "-g", "-proc:none"]) + ["-classpath", (";" if host_os() == "windows" else ":").join(jars), "-sourcepath", "", "-d", classes] + sources,
            inputs = sources + jars,
            outputs = [classes],
            clean_paths = [classes],
            create_dirs = [classes],
            toolchain_identity = javac + "\x00" + host_command([javac, "-version"]).strip(),
            env = {"JAVA_HOME": java_home},
            resources = {"memory_bytes": 512 * 1024 * 1024},
            display_name = "Compile Gradle Java sources",
        )
    else:
        prepare_path(classes, kind = "remove")
        prepare_path(classes, kind = "directory")
    output = declare_output("classes.jar")
    write_archive([_artifact_entry(classes, "", kind = "tree")], output, format = "zip")
    return {"label_id": ctx["label"]["id"], "classes_jar": output, "transitive_compile_jars": [output] + jars, "affected_inputs": sources}

gradle_java_compile = target_kind(
    docs = "Compile a supported Gradle Java source set directly with javac. Produces a classes-only archive, not Gradle's configured JAR or a runtime/test provider.",
    attrs = [
        attr("java_home", "string", docs = "Java compiler home, defaulting to JAVA_HOME or resolved javac.", configurable = False),
        attr("compiler_args", "list<string>", docs = "Compiler options exported from the supported native JavaCompile model.", configurable = False),
    ],
    deps = [dep("deps", ["gradle_classpath"], "Only the source set's compile classpath. Runtime configurations do not block compilation.")],
    providers = ["gradle_compilation"],
    capabilities = [capability("build", ["default"])],
    examples = [example("gradle-java-compile-minimal", name = "Compile Java without Kotlin or Gradle execution", use_when = "Compile Java sources into a classes-only archive with an explicitly declared classpath.")],
    impl = _gradle_java_compile_impl,
)

_GRADLE_JAVA_DECLARATIONS = '''
def struoJavaTasks = [:]
gradle.beforeProject { project ->
    project.plugins.withId('java') {
        project.tasks.withType(org.gradle.api.tasks.compile.JavaCompile).configureEach { task ->
            struoJavaTasks[task.path] = [actions: task.actions.toList(), dependsOn: task.dependsOn.toSet()]
        }
    }
}
def struoJavaCompilation = { project, unsupported ->
    def task = project.tasks.named('compileJava', org.gradle.api.tasks.compile.JavaCompile).get()
    def baseline = struoJavaTasks[task.path]
    def options = task.options
    if (!task.classpath.is(project.configurations.getByName('compileClasspath')) ||
        !project.sourceSets.main.compileClasspath.is(project.configurations.getByName('compileClasspath')) ||
        task.source.buildDependencies.getDependencies(task)) {
        unsupported('struo_gradle_compile_unsupported', 'custom classpath or task-produced sources')
    }
    def sources = task.source.files.collect { file ->
        def relative = project.projectDir.toPath().relativize(file.toPath()).toString().replace(File.separator, '/')
        if (relative.startsWith('../') || !relative.endsWith('.java') || file.name == 'module-info.java') {
            unsupported('struo_gradle_compile_unsupported', 'external or modular Java sources')
        }
        relative
    }.sort()
    if (!task.enabled || !task.onlyIf.isSatisfiedBy(task) || baseline == null ||
        task.actions != baseline.actions || task.dependsOn.toSet() != baseline.dependsOn ||
        options.fork || !options.failOnError || options.compilerArgs || options.compilerArgumentProviders ||
        options.bootstrapClasspath || options.extensionDirs || options.sourcepath ||
        options.annotationProcessorPath?.files || options.javaModuleVersion.present || options.javaModuleMainClass.present ||
        options.debugOptions.debugLevel || !(project.java.toolchain.languageVersion.getOrNull()?.asInt() in [null, 17]) ||
        task.javaCompiler.get().metadata.installationPath.asFile.canonicalFile != new File(System.getProperty('java.home')).canonicalFile) {
        unsupported('struo_gradle_compile_unsupported', 'custom compiler, processor, module, task hook or source path')
    }
    def args = []
    if (options.release.present) args.addAll(['--release', options.release.get().toString()])
    else args.addAll(['-source', task.sourceCompatibility, '-target', task.targetCompatibility])
    args.addAll(['-encoding', options.encoding ?: 'UTF-8', options.debug ? '-g' : '-g:none', '-proc:none'])
    if (options.deprecation) args.add('-deprecation')
    if (!options.warnings) args.add('-nowarn')
    if (options.verbose) args.add('-verbose')
    [sources: sources, compiler_args: args]
}
'''
