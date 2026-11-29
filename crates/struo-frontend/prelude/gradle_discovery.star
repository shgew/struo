def _gradle_declaration_sources(project = False):
    return {"java": _GRADLE_DECLARATION_JAVA, "init": (_GRADLE_JAVA_DECLARATIONS if project else "") + _GRADLE_DECLARATION_INIT}

def _gradle_declaration_resolver(ctx):
    attrs = ctx["attr"]
    if attrs.get("lock_proposal"):
        _diagnostic_fail("gradle_native_publication_unsupported", "lock_proposal", "Executable Gradle declarations lack complete input provenance for native source publication", "Use explicit declared or repository requirements for lock proposals; native evaluation supports builds only")
    for key in ["java_home", "gradle_home"]:
        if not (attrs.get(key) or "").startswith("/"):
            _diagnostic_fail("gradle_declaration_toolchain_required", key, "Native declarations require an absolute toolchain home", "Set java_home to Java 17 and gradle_home to Gradle 8.14.3")
    for key in ["requirements", "configuration_attributes", "module_metadata", "pom_metadata", "libraries", "artifacts", "artifact_urls"]:
        if attrs.get(key):
            _diagnostic_fail("gradle_declaration_override_unsupported", key, "Native declarations cannot be combined with explicit selection overrides", "Remove the override or use declared/repository metadata mode")
    configurations = attrs.get("configurations") or []
    if not configurations or len(configurations) > 128 or len(_unique(configurations)) != len(configurations) or any([not name or len(name) > 256 or any([character in name for character in [",", "\n", "\r", "\x00"]]) for name in configurations]):
        _diagnostic_fail("gradle_configuration_invalid", "configurations", "Native declarations require a bounded explicit list of distinct configuration names", "Select up to 128 native configurations")
    if not any([path in ctx["files"] for path in ["build.gradle", "build.gradle.kts"]]):
        _diagnostic_fail("gradle_declaration_inputs_missing", "srcs", "Native declarations require the package build script among srcs", "Declare the supported build script, settings, properties and catalogs; applied scripts are unsupported")
    owner = ctx["label"]["name"]
    producer = owner + ".declarations"
    promises = {owner + ".configuration." + name: "gradle_classpath" for name in configurations}
    roots = sorted(promises)
    return {
        "targets": [{"name": producer, "kind": "gradle_declarations", "srcs": sorted(ctx["files"]), "attrs": {"java_home": attrs["java_home"], "gradle_home": attrs["gradle_home"], "project_dir": workspace_root() + "/" + ctx["label"]["package"], "declaration_files": ctx["files"], "configurations": configurations}}],
        "roots": roots,
        "deferred": [defer_graph(
            key = producer,
            after = ["./" + producer],
            implementation = "gradle_declaration_continue",
            promises = promises,
            args = ctx,
            read = {"./" + producer: ["declarations.json"]},
            selectors = {owner + ".configuration." + name + ".module-": "./" + owner + ".configuration." + name for name in configurations},
        )],
    }

def gradle_declaration_continue(ctx):
    records = [record for records in ctx["inputs"].values() for record in records if "declarations.json" in record["files"]]
    if len(records) != 1:
        _diagnostic_fail("gradle_declarations_invalid", "metadata_mode", "Expected one declaration output", "Rebuild the native declaration producer")
    declaration = json_decode(records[0]["files"]["declarations.json"])
    selection = dict(ctx["args"])
    attrs = dict(selection["attr"])
    configurations = sorted(attrs["configurations"])
    if declaration.get("version") != 1 or sorted(declaration.get("requirements") or {}) != configurations or sorted(declaration.get("configuration_attributes") or {}) != configurations:
        _diagnostic_fail("gradle_declarations_invalid", "configurations", "Declaration output does not match the promised configurations", "Rebuild the native declaration producer")
    if declaration.get("dependency_locking") and (attrs.get("lockfile") or "gradle.lockfile") != "gradle.lockfile":
        _diagnostic_fail("gradle_native_lockfile_mismatch", "lockfile", "Native dependency locking uses the standard gradle.lockfile, not the overridden Struo lockfile", "Remove the lockfile override or use explicit repository declarations")
    attrs["metadata_mode"] = "repository"
    for key in ["requirements", "configuration_attributes", "repositories"]:
        attrs[key] = declaration[key]
    selection["attr"] = attrs
    selection["_gradle_declaration_inputs"] = sorted(selection["files"])
    result = _gradle_dependencies_resolver(selection)
    return {"targets": result["targets"], "deferred": result.get("deferred", [])}

def _gradle_declarations_impl(ctx):
    attrs = ctx["attr"]
    java_home = attrs.get("java_home") or host_env("JAVA_HOME") or _parent_dir(_parent_dir(host_path_canonicalize(_version_manager_tool("java", host_which("java")))))
    gradle_home = attrs.get("gradle_home") or host_env("GRADLE_HOME") or _parent_dir(_parent_dir(host_path_canonicalize(_version_manager_tool("gradle", host_which("gradle")))))
    prefix = ctx["label"]["package"] + "/" if ctx["label"]["package"] else ""
    sources = glob(ctx["srcs"])
    files = attrs.get("declaration_files")
    if files == None:
        files = {}
        for path in sources:
            if not path.startswith(prefix):
                _diagnostic_fail("gradle_declaration_inputs_invalid", "srcs", "Declaration sources must stay inside the owning package", "Declare package-local build scripts, settings, properties and catalogs")
            relative = path[len(prefix):]
            files[relative] = host_file_read(workspace_root() + "/" + path)
    runner = declare_output("StruoGradleDeclarations.java")
    init = declare_output("declarations.gradle")
    output = declare_output("declarations.json")
    write_path(runner, _GRADLE_DECLARATION_JAVA)
    write_path(init, _gradle_declaration_sources(attrs.get("project_compilation", False))["init"])
    project = declare_output("project")
    prepare_path(project, kind = "remove")
    snapshot = []
    for path, source in sorted(files.items()):
        staged = declare_output("project/" + path)
        write_path(staged, source)
        snapshot.append(staged)
    root = workspace_root()
    run_action(
        argv = [java_home + "/bin/java", "-Xmx64m", root + "/" + runner, gradle_home, root + "/" + project, root + "/" + init, attrs.get("project_dir") or root + "/" + ctx["label"]["package"]],
        inputs = [runner, init] + snapshot + sources,
        outputs = [output],
        stdout = output,
        env = {"JAVA_HOME": java_home, "PATH": java_home + "/bin:/usr/bin:/bin", "STRUO_GRADLE_CONFIGURATIONS": ",".join(attrs["configurations"]), "STRUO_GRADLE_PROJECT": "1" if attrs.get("project_compilation") else "0"},
        sandbox = "read-only-workspace",
        network = "bind-only",
        timeout_ms = 120000,
        cacheable = False,
        resources = {"memory_bytes": 1536 * 1024 * 1024},
        display_name = "Evaluate Gradle declarations without dependency resolution",
    )
    return {}

gradle_declarations = target_kind(
    docs = "Resolver-owned, confined Gradle 8.14.3 declaration producer. It never selects the production dependency graph.",
    attrs = [
        attr("java_home", "string", docs = "Java home; direct producers default to JAVA_HOME or the resolved java executable.", configurable = False),
        attr("gradle_home", "string", docs = "Gradle home; direct producers default to GRADLE_HOME or the resolved gradle executable.", configurable = False),
        attr("project_dir", "string", docs = "Original project location for local repository URLs; defaults to the owning package.", configurable = False),
        attr("declaration_files", "map<string,string>", docs = "Resolver-owned captured source bytes; direct producers capture their declared srcs during analysis.", configurable = False),
        attr("configurations", "list<string>", required = True, configurable = False),
        attr("project_compilation", "bool", default = "False", docs = "Resolver-owned request to export the supported main Java compiler model.", configurable = False),
    ],
    providers = ["gradle_declarations"],
    capabilities = [capability("build", ["default"])],
    examples = [example("gradle-declarations-minimal", name = "Evaluate Gradle declarations without selecting dependencies", use_when = "Inspect requirements from a supported Gradle project using Java 17 and Gradle 8.14.3.")],
    impl = _gradle_declarations_impl,
)

_GRADLE_DECLARATION_JAVA = '''
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.TimeUnit;

class StruoGradleDeclarations {
    private static void stop(Process process) {
        process.descendants().forEach(child -> child.destroyForcibly());
        process.destroyForcibly();
    }

    public static void main(String[] args) throws Exception {
        Path scratch = Files.createTempDirectory(Path.of(System.getenv("TMPDIR")), "gradle-");
        String java = Path.of(System.getProperty("java.home"), "bin", "java").toString();
        List<String> command = new ArrayList<>(List.of(java,
            "-Xmx512m", "-Xms64m", "-Dfile.encoding=UTF-8", "-Duser.language=en",
            "-Duser.country=", "-Duser.variant=", "-Duser.home=" + scratch,
            "-Djava.io.tmpdir=" + scratch,
            "-Dorg.gradle.internal.instrumentation.agent=false",
            "-Dorg.gradle.native=false",
            "-jar", Path.of(args[0], "lib", "gradle-gradle-cli-main-8.14.3.jar").toString(),
            "--offline", "--no-daemon", "--no-watch-fs", "--no-configuration-cache",
            "--max-workers=1", "--console=plain", "--quiet", "--no-problems-report",
            "-Dorg.gradle.jvmargs=-Xmx512m -Xms64m -Dfile.encoding=UTF-8 -Duser.language=en -Duser.country= -Duser.variant=",
            "--project-cache-dir", scratch.resolve("project-cache").toString(),
            "--gradle-user-home", scratch.resolve("home").toString(),
            "--project-dir", args[1], "--init-script", args[2], "struoDeclarations"));
        ProcessBuilder builder = new ProcessBuilder(command).redirectErrorStream(true);
        builder.environment().put("GRADLE_USER_HOME", scratch.resolve("home").toString());
        builder.environment().put("STRUO_GRADLE_PARENT_PID", Long.toString(ProcessHandle.current().pid()));
        builder.environment().put("STRUO_GRADLE_ORIGINAL_PROJECT_DIR", args.length > 3 ? args[3] : args[1]);
        Process process = builder.start();
        Runtime.getRuntime().addShutdownHook(new Thread(() -> stop(process)));
        Thread watchdog = new Thread(() -> {
            try {
                if (!process.waitFor(120, TimeUnit.SECONDS)) stop(process);
            } catch (InterruptedException exception) {
                Thread.currentThread().interrupt();
                stop(process);
            }
        });
        watchdog.setDaemon(true);
        watchdog.start();
        ByteArrayOutputStream log = new ByteArrayOutputStream();
        try (InputStream reader = process.getInputStream()) {
            byte[] buffer = new byte[8192];
            int count;
            while ((count = reader.read(buffer)) != -1) {
                if (log.size() + count > 4194304) {
                    stop(process);
                    throw new IOException("Gradle declaration output exceeds 4 MiB");
                }
                log.write(buffer, 0, count);
            }
        }
        int exit = process.waitFor();
        String result = null;
        try (BufferedReader reader = new BufferedReader(new StringReader(log.toString(StandardCharsets.UTF_8)))) {
            String line;
            while ((line = reader.readLine()) != null) {
                if (line.startsWith("STRUO_DECLARATIONS_V1=")) {
                    if (result != null) throw new IOException("Duplicate declaration output");
                    result = line.substring("STRUO_DECLARATIONS_V1=".length());
                } else if (exit != 0) {
                    System.err.println(line);
                }
            }
        }
        if (exit != 0) System.exit(exit);
        if (result == null) throw new IOException("Missing Gradle declarations");
        System.out.print(result);
    }
}
'''

_GRADLE_DECLARATION_INIT = '''
import groovy.json.JsonOutput
import org.gradle.api.artifacts.ExternalModuleDependency
import org.gradle.api.artifacts.repositories.MavenArtifactRepository
import org.gradle.api.attributes.Attribute

def unsupported = { String code, String message -> throw new GradleException(code + ': ' + message) }
def attributes = { container ->
    container.keySet().sort { it.name }.collectEntries { key ->
        if (key.name == 'artifactType') unsupported('struo_gradle_attribute_unsupported', 'artifact type selection')
        if (key.name == 'org.gradle.plugin.api-version') unsupported('struo_gradle_attribute_unsupported', 'Gradle plugin API version matching')
        def value = container.getAttribute(key)
        if (!(value instanceof String || value instanceof Number || value instanceof Boolean)) {
            if (!(value instanceof Named)) unsupported('struo_gradle_attribute_unsupported', key.name)
            value = value.name
        }
        [(key.name): value]
    }
}
def version = { constraint ->
    def result = [:]
    if (constraint.requiredVersion) result.requires = constraint.requiredVersion
    if (constraint.strictVersion) result.strictly = constraint.strictVersion
    if (constraint.preferredVersion) result.prefers = constraint.preferredVersion
    if (constraint.rejectedVersions) result.rejects = constraint.rejectedVersions.toList()
    if (constraint.branch) unsupported('struo_gradle_rule_unsupported', 'version branch')
    result
}
def schema = { attributesSchema ->
    [attributesSchema.attributeDisambiguationPrecedence, attributesSchema.attributes.collectEntries { key ->
        def strategy = attributesSchema.getMatchingStrategy(key)
        [(key): [strategy.compatibilityRules.rules.toList(), strategy.disambiguationRules.rules.toList()]]
    }]
}
def field = { object, name ->
    def type = object.class
    while (type != null) {
        def found = type.declaredFields.find { it.name == name }
        if (found != null) { found.accessible = true; return found.get(object) }
        type = type.superclass
    }
    unsupported('struo_gradle_rule_unsupported', 'unrecognized Gradle internal field ' + name)
}
def queryFactory = org.gradle.api.internal.artifacts.dsl.dependencies.DefaultDependencyHandler.getDeclaredField('resolutionQueryFactory')
queryFactory.accessible = true
def rejectArtifactQueries = { handler ->
    queryFactory.set(handler, { unsupported('struo_gradle_native_resolution_forbidden', 'artifact resolution query') } as org.gradle.api.internal.artifacts.query.ArtifactResolutionQueryFactory)
}
def exportedDeclaration = null
def baselines = [:]
def remainingScripts = [] as Set
def listenerRegistrations = { manager ->
    def result = Collections.newSetFromMap(new IdentityHashMap())
    while (manager != null) {
        ['allListeners', 'allLoggers'].each { name ->
            field(manager, name).keySet().each { listener ->
                if (listener instanceof org.gradle.api.artifacts.DependencyResolutionListener) result.add(listener)
            }
        }
        manager = field(manager, 'parent')
    }
    result
}
def validateConfigurationListeners = { configuration, manager ->
    def broadcast = field(configuration, 'dependencyResolutionListeners')
    def forwarding = field(manager.createAnonymousBroadcaster(org.gradle.api.artifacts.DependencyResolutionListener), 'forwardingDispatch')
    broadcast.visitListenersUntyped { listener ->
        if (!listener.is(forwarding)) unsupported('struo_gradle_rule_unsupported', 'resolution callback in ' + configuration.name)
    }
}
gradle.addListener([
    beforeResolve: { incoming ->
        if (incoming.dependencies.any { it instanceof org.gradle.api.artifacts.ModuleDependency }) {
            unsupported('struo_gradle_native_resolution_forbidden', incoming.name)
        }
    },
    afterResolve: { incoming -> },
] as org.gradle.api.artifacts.DependencyResolutionListener)
def listenerBaseline = listenerRegistrations(gradle.services.get(org.gradle.internal.event.ListenerManager))
gradle.rootProject { root ->
    root.allprojects.each { project ->
        rejectArtifactQueries(project.dependencies)
        rejectArtifactQueries(project.buildscript.dependencies)
    }
}
gradle.beforeSettings { settings ->
    if (ProcessHandle.current().parent().get().pid().toString() != System.getenv('STRUO_GRADLE_PARENT_PID')) unsupported('struo_gradle_daemon_unsupported', 'declaration evaluation must stay in the directly launched JVM')
    if (gradle.gradleVersion != '8.14.3') unsupported('struo_gradle_version_unsupported', 'requires Gradle 8.14.3')
    if (new File(settings.settingsDir, 'buildSrc').exists()) unsupported('struo_gradle_rule_unsupported', 'buildSrc')
    remainingScripts.add(settings.settingsScript.resource.file.canonicalPath)
    gradle.services.get(org.gradle.internal.operations.BuildOperationListenerManager).addListener([
        started: { descriptor, event ->
            def details = descriptor.details
            if (details instanceof org.gradle.configuration.ApplyScriptPluginBuildOperationType.Details &&
                (details.file == null || !remainingScripts.remove(new File(details.file).canonicalPath))) {
                unsupported('struo_gradle_rule_unsupported', 'applied scripts')
            }
        },
        progress: { identifier, event -> },
        finished: { descriptor, event -> },
    ] as org.gradle.internal.operations.BuildOperationListener)
    rejectArtifactQueries(settings.buildscript.dependencies)
    settings.pluginManagement.resolutionStrategy.eachPlugin { request ->
        if (!(request.requested.id.id in ['java', 'java-library', 'org.gradle.java', 'org.gradle.java-library'])) {
            unsupported('struo_gradle_plugin_unsupported', request.requested.id.id)
        }
    }
    settings.buildscript.configurations.all { configuration ->
        configuration.incoming.beforeResolve {
            if (configuration.allDependencies.size()) unsupported('struo_gradle_native_resolution_forbidden', 'settings buildscript')
        }
    }
}
def evaluatedSettings = null
def validateSettings = { settings ->
    if (settings.dependencyResolutionManagement.repositoriesMode.get().toString() != 'PREFER_PROJECT') {
        unsupported('struo_gradle_repository_unsupported', 'settings repository precedence')
    }
    if (settings.includedBuilds || settings.rootProject.children || settings.dependencyResolutionManagement.repositories.size() ||
        field(settings.dependencyResolutionManagement, 'componentMetadataRulesActions')) {
        unsupported('struo_gradle_rule_unsupported', 'composite, multi-project or settings repositories')
    }
}
gradle.settingsEvaluated { settings ->
    evaluatedSettings = settings
    validateSettings(settings)
}
gradle.beforeProject { project ->
    remainingScripts.add(project.buildScriptSource.resource.file.canonicalPath)
    rejectArtifactQueries(project.dependencies)
    rejectArtifactQueries(project.buildscript.dependencies)
    def supportedPlugins = [
        'org.gradle.api.plugins.HelpTasksPlugin', 'org.gradle.api.plugins.SoftwareReportingTasksPlugin',
        'org.gradle.buildinit.plugins.BuildInitPlugin', 'org.gradle.buildinit.plugins.WrapperPlugin',
        'org.gradle.language.base.plugins.LifecycleBasePlugin', 'org.gradle.api.plugins.BasePlugin',
        'org.gradle.api.plugins.JvmEcosystemPlugin', 'org.gradle.api.plugins.ReportingBasePlugin',
        'org.gradle.api.plugins.JvmToolchainsPlugin', 'org.gradle.api.plugins.JavaBasePlugin',
        'org.gradle.testing.base.plugins.TestSuiteBasePlugin', 'org.gradle.api.plugins.JvmTestSuitePlugin',
        'org.gradle.api.plugins.JavaPlugin', 'org.gradle.api.plugins.JavaLibraryPlugin',
        'org.gradle.kotlin.dsl.provider.plugins.KotlinScriptBasePlugin',
        'org.gradle.kotlin.dsl.provider.plugins.KotlinScriptRootPlugin',
    ]
    project.plugins.all { plugin ->
        if (!(plugin.class.name.replaceFirst(/_Decorated$/, '') in supportedPlugins)) {
            unsupported('struo_gradle_plugin_unsupported', plugin.class.name)
        }
    }
    project.buildscript.configurations.all { configuration ->
        configuration.incoming.beforeResolve {
            if (configuration.allDependencies.size()) unsupported('struo_gradle_native_resolution_forbidden', 'project buildscript')
        }
    }
    project.configurations.all { configuration ->
        validateConfigurationListeners(configuration, project.services.get(org.gradle.internal.event.ListenerManager))
    }
    def expected = new org.gradle.api.internal.attributes.DefaultAttributesSchema(
        project.services.get(org.gradle.internal.instantiation.InstantiatorFactory),
        project.services.get(org.gradle.internal.isolation.IsolatableFactory))
    project.services.get(org.gradle.api.internal.artifacts.dsl.dependencies.PlatformSupport).configureSchema(expected)
    org.gradle.api.internal.artifacts.dsl.dependencies.GradlePluginVariantsSupport.configureSchema(expected)
    org.gradle.api.internal.artifacts.JavaEcosystemSupport.configureServices(expected, new org.gradle.api.internal.attributes.AttributeDescriberRegistry(), project.objects)
    baselines[project.path] = schema(expected)
    schema(project.dependencies.attributesSchema)[1].each { key, rules ->
        if (!baselines[project.path][1].containsKey(key)) {
            if (rules.any { !it.empty }) unsupported('struo_gradle_rule_unsupported', 'preexisting attribute matching rule ' + key.name)
            baselines[project.path][1][key] = rules
        }
    }
    if (field(field(project.dependencies.components, 'metadataRuleContainer'), 'rules')) {
        unsupported('struo_gradle_rule_unsupported', 'preexisting component metadata rule')
    }
    project.dependencies.components.onAddRule { unsupported('struo_gradle_rule_unsupported', 'component metadata rule') }
}
gradle.taskGraph.whenReady { graph ->
    def task = gradle.rootProject.tasks.findByName('struoDeclarations')
    if (task == null || !task.enabled || task.actions.size() != 1 || graph.allTasks != [task]) unsupported('struo_gradle_rule_unsupported', 'export task mutation')
}
gradle.projectsEvaluated {
  gradle.rootProject.tasks.register('struoDeclarations') { task -> task.doLast {
    def project = gradle.rootProject
    if (!project.plugins.hasPlugin('java-library')) unsupported('struo_gradle_plugin_unsupported', 'requires java-library')
    if (task.actions.size() != 1 || gradle.taskGraph.allTasks != [task]) unsupported('struo_gradle_rule_unsupported', 'export task mutation')
    def names = System.getenv('STRUO_GRADLE_CONFIGURATIONS').split(',').toList()
    def lockingActivation = [:]
    names.each { name ->
        def configuration = project.configurations.findByName(name)
        if (configuration == null || !configuration.canBeResolved) unsupported('struo_gradle_configuration_unsupported', name)
        lockingActivation[name] = configuration.resolutionStrategy.dependencyLockingEnabled
    }
    def validateLockingActivation = {
        if (names.any { project.configurations.getByName(it).resolutionStrategy.dependencyLockingEnabled != lockingActivation[it] }) {
            unsupported('struo_gradle_lock_policy_unsupported', 'locking activation changed during declaration realization')
        }
    }
    names.each { name ->
        def configuration = project.configurations.getByName(name)
        configuration.incoming.dependencies.size()
        validateLockingActivation()
    }
    def dependencyDeclarations = new IdentityHashMap()
    def dependencyMembership = [:]
    def dependencyRecord = { dependency ->
        if (!(dependency instanceof ExternalModuleDependency) || dependency.changing || dependency.force ||
            !dependency.transitive || dependency.artifacts || dependency.targetConfiguration || dependency.requestedCapabilities || dependency.endorsingStrictVersions) {
            unsupported('struo_gradle_dependency_unsupported', dependency.name)
        }
        def result = [group: dependency.group, module: dependency.name, version: version(dependency.versionConstraint)]
        def attrs = attributes(dependency.attributes)
        if (attrs) result.attributes = attrs
        if (dependency.excludeRules) result.excludes = dependency.excludeRules.collect { rule -> [group: rule.group ?: '*', module: rule.module ?: '*'] }
        result
    }
    def snapshotDependencies = { configuration ->
        def dependencies = configuration.incoming.dependencies.toList()
        if (dependencyMembership.containsKey(configuration.name) && dependencyMembership[configuration.name] != dependencies) {
            unsupported('struo_gradle_rule_unsupported', 'dependencies changed during evaluation')
        }
        dependencyMembership[configuration.name] = dependencies
        dependencies.each { dependency ->
            if (!dependencyDeclarations.containsKey(dependency)) dependencyDeclarations[dependency] = dependencyRecord(dependency)
        }
    }
    def constraintDeclarations = [:]
    def constraints = { configuration ->
        configuration.allDependencyConstraints.collect { constraint ->
            if (constraint.class.name.replaceFirst(/_Decorated$/, '') != 'org.gradle.api.internal.artifacts.dependencies.DefaultDependencyConstraint' ||
                constraint.force || field(constraint, 'attributes') != null) {
                unsupported('struo_gradle_dependency_unsupported', 'project, forced or attributed constraint in ' + configuration.name)
            }
            [group: constraint.group, module: constraint.name, version: version(constraint.versionConstraint), constraint: true]
        }
    }
    def snapshotConstraints = { configuration ->
        def declarations = constraints(configuration)
        if (constraintDeclarations.containsKey(configuration.name) && constraintDeclarations[configuration.name] != declarations) {
            unsupported('struo_gradle_rule_unsupported', 'constraints changed during evaluation')
        }
        constraintDeclarations[configuration.name] = declarations
    }
    def lockingPolicy = null
    def properties = null
    def suppliers = null
    if (names.any { project.configurations.getByName(it).resolutionStrategy.dependencyLockingEnabled }) {
        def locking = project.dependencyLocking
        properties = [locking.lockMode, locking.lockFile, locking.ignoredDependencies]
        suppliers = properties.collect { field(it, 'value') }
        def fixedProvider = 'org.gradle.api.internal.provider.Providers$FixedValueProvider'
        def ignored = suppliers[2]
        def fixedIgnored = ignored.class.name in [
            'org.gradle.api.internal.provider.AbstractCollectionProperty$EmptySupplier',
            'org.gradle.api.internal.provider.AbstractCollectionProperty$NoValueSupplier',
        ] || (ignored.class.name == 'org.gradle.api.internal.provider.AbstractCollectionProperty$FixedSupplier' && field(ignored, 'sideEffect') == null)
        if (suppliers[0].class.name != fixedProvider || suppliers[1].class.name != fixedProvider || !fixedIgnored) {
            unsupported('struo_gradle_lock_policy_unsupported', 'pending lock policy providers; use fixed lockMode and lockFile values and an empty ignoredDependencies property')
        }
        names.each { name ->
            def configuration = project.configurations.getByName(name)
            try {
                configuration.markAsObserved('observed by Struo declaration export')
                org.gradle.internal.component.external.model.ImmutableCapabilities.of(
                    org.gradle.api.internal.artifacts.configurations.Configurations.collectCapabilities(configuration, new HashSet(), new HashSet()))
                configuration.collectVariants([
                    visitOwnVariant: { displayName, variantAttributes, artifacts -> },
                    visitChildVariant: { variantName, displayName, variantAttributes, artifacts -> },
                ] as org.gradle.api.internal.artifacts.configurations.ConfigurationInternal.VariantVisitor)
                snapshotDependencies(configuration)
            } catch (Exception exception) {
                if (exception instanceof GradleException && exception.message?.startsWith('struo_gradle_')) throw exception
                unsupported('struo_gradle_rule_unsupported', 'lazy attribute evaluation changed frozen declarations')
            }
            snapshotConstraints(configuration)
            validateLockingActivation()
            properties.eachWithIndex { property, index ->
                if (!field(property, 'value').is(suppliers[index])) {
                    unsupported('struo_gradle_lock_policy_unsupported', 'lock policy changed during configuration realization')
                }
            }
        }
    }
    names.each { name ->
        def configuration = project.configurations.getByName(name)
        try {
            configuration.attributes.freeze()
            snapshotDependencies(configuration)
        } catch (Exception exception) {
            if (exception instanceof GradleException && exception.message?.startsWith('struo_gradle_')) throw exception
            unsupported('struo_gradle_rule_unsupported', 'lazy attribute evaluation changed frozen declarations')
        }
        snapshotConstraints(configuration)
        validateLockingActivation()
    }
    def repositories = project.repositories.collect { repository ->
        if (properties != null && repository instanceof MavenArtifactRepository) {
            def urlValue = field(field(repository, 'urlArtifactRepository'), 'url')
            if (!(urlValue?.getClass() in [String, java.net.URI, File])) {
                unsupported('struo_gradle_lock_policy_unsupported', 'pending or custom repository URLs under native locking; use fixed String, URI or File URLs')
            }
        }
        def url = repository instanceof MavenArtifactRepository ? repository.url : null
        if (!(repository instanceof MavenArtifactRepository) || repository.contentFilter != org.gradle.internal.Actions.doNothing() ||
            repository instanceof org.gradle.api.internal.artifacts.repositories.DefaultMavenLocalArtifactRepository ||
            (url.scheme == 'http' && !repository.allowInsecureProtocol) ||
            repository.includedConfigurations || repository.excludedConfigurations || repository.requiredAttributes ||
            repository.artifactUrls || repository.configuredCredentials.present || repository.authentication.size() ||
            field(repository, 'componentMetadataSupplierRuleClass') != null || field(repository, 'componentMetadataListerRuleClass') != null) {
            unsupported('struo_gradle_repository_unsupported', repository.name)
        }
        if (url.scheme == 'file') {
            def relative = project.projectDir.toURI().relativize(url)
            if (relative.absolute) unsupported('struo_gradle_repository_unsupported', 'native file repositories must stay inside the declared project; use explicit repository mode for external locations')
            url = new File(System.getenv('STRUO_GRADLE_ORIGINAL_PROJECT_DIR')).toURI().resolve(relative)
        }
        def source = repository.metadataSources
        [url: url.toString().replaceFirst('^file:/+', 'file:///'), metadata_sources: ['gradleMetadata', 'mavenPom', 'artifact'].findAll { source."is${it.capitalize()}Enabled"() }, ignore_gradle_metadata_redirection: source.ignoreGradleMetadataRedirectionEnabled]
    }
    validateLockingActivation()
    if (properties != null) {
        properties.eachWithIndex { property, index ->
            if (!field(property, 'value').is(suppliers[index])) {
                unsupported('struo_gradle_lock_policy_unsupported', 'lock policy changed during declaration or repository realization')
            }
        }
        def locking = project.dependencyLocking
        locking.lockMode.finalizeValue()
        locking.lockFile.finalizeValue()
        locking.ignoredDependencies.finalizeValue()
        def lockFile = locking.lockFile.get()
        if (lockFile.getClass().name != 'org.gradle.api.internal.file.DefaultFilePropertyFactory$FixedFile' ||
            field(lockFile, 'file').getClass() != File) {
            unsupported('struo_gradle_lock_policy_unsupported', 'custom lockfile values; use a Gradle fixed file backed by java.io.File')
        }
        lockingPolicy = locking.lockMode.get().toString()
        if (!(lockingPolicy in ['DEFAULT', 'STRICT']) || locking.ignoredDependencies.getOrElse([]) ||
            lockFile.asFile != new File(project.projectDir, 'gradle.lockfile')) {
            unsupported('struo_gradle_lock_policy_unsupported', 'requires DEFAULT or STRICT locking, standard gradle.lockfile and no ignored dependencies')
        }
    }
    def artifactTypes = project.dependencies.artifactTypes.collectEntries {
        if (field(it.attributes, 'lazyAttributes')) unsupported('struo_gradle_rule_unsupported', 'lazy artifact attributes')
        [(it.name): attributes(it.attributes)]
    }
    def requirements = [:]
    def consumerAttributes = [:]
    def dependencyLocking = [:]
    names.each { name ->
        def configuration = project.configurations.findByName(name)
        if (configuration == null || !configuration.canBeResolved) unsupported('struo_gradle_configuration_unsupported', name)
        def dependencies = configuration.incoming.dependencies
        def strategy = configuration.resolutionStrategy
        validateConfigurationListeners(configuration, project.services.get(org.gradle.internal.event.ListenerManager))
        if (strategy.dependencyLockingEnabled) {
            if (lockingPolicy == null) unsupported('struo_gradle_rule_unsupported', 'dependency locking changed during attribute evaluation')
            dependencyLocking[name] = lockingPolicy
        }
        if (configuration.consistentResolutionSource != null) {
            unsupported('struo_gradle_rule_unsupported', 'consistent resolution in ' + name)
        }
        if (strategy.forcedModules || !strategy.dependencySubstitutionRule.empty || strategy.componentSelection.rules ||
            field(strategy.capabilitiesResolution, 'actions') || strategy.conflictResolution.toString() != 'latest' ||
            strategy.sortOrder.toString() != 'DEFAULT' || strategy.failingOnDynamicVersions || strategy.failingOnChangingVersions ||
            !configuration.transitive || configuration.hierarchy.any { it.excludeRules }) {
            unsupported('struo_gradle_rule_unsupported', name)
        }
        requirements[name] = dependencies.collect { dependency ->
            if (!dependencyDeclarations.containsKey(dependency) || dependencyRecord(dependency) != dependencyDeclarations[dependency]) {
                unsupported('struo_gradle_rule_unsupported', 'dependency declarations changed during evaluation')
            }
            dependencyDeclarations[dependency]
        }
        if (constraints(configuration) != constraintDeclarations[name]) unsupported('struo_gradle_rule_unsupported', 'constraints changed during evaluation')
        requirements[name].addAll(constraintDeclarations[name])
        consumerAttributes[name] = attributes(configuration.attributes)
    }
    def compilation = System.getenv('STRUO_GRADLE_PROJECT') == '1' ? struoJavaCompilation(project, unsupported) : null
    dependencyDeclarations.each { dependency, snapshot ->
        if (dependencyRecord(dependency) != snapshot) unsupported('struo_gradle_rule_unsupported', 'dependency declarations changed during evaluation')
    }
    names.each { name ->
        snapshotDependencies(project.configurations.getByName(name))
        if (constraints(project.configurations.getByName(name)) != constraintDeclarations[name]) unsupported('struo_gradle_rule_unsupported', 'constraints changed during evaluation')
    }
    validateLockingActivation()
    validateSettings(evaluatedSettings)
    def currentListeners = listenerRegistrations(project.services.get(org.gradle.internal.event.ListenerManager))
    if (currentListeners.size() != listenerBaseline.size() || !currentListeners.containsAll(listenerBaseline)) {
        unsupported('struo_gradle_rule_unsupported', 'global resolution callbacks')
    }
    if (schema(project.dependencies.attributesSchema) != baselines[project.path]) unsupported('struo_gradle_rule_unsupported', 'attribute matching schema')
    if (field(project.dependencies.modules.moduleReplacements, 'replacements')) unsupported('struo_gradle_rule_unsupported', 'module replacements')
    def javaArtifactTypes = [jar: ['org.gradle.usage': 'java-runtime', 'org.gradle.libraryelements': 'jar']]
    if (project.dependencies.defaultArtifactAttributes.keySet() || artifactTypes != javaArtifactTypes || field(project.dependencies, 'transforms').registrations) {
        unsupported('struo_gradle_rule_unsupported', 'artifact attribute mappings or transforms')
    }
    def declaration = [version: 1, requirements: requirements, configuration_attributes: consumerAttributes, repositories: repositories, dependency_locking: dependencyLocking]
    if (compilation != null) declaration.compilation = compilation
    exportedDeclaration = JsonOutput.toJson(declaration)
  } }
}
gradle.buildFinished { result ->
    if (result.failure == null) {
        if (exportedDeclaration == null) unsupported('struo_gradle_rule_unsupported', 'export task did not run')
        println('STRUO_DECLARATIONS_V1=' + exportedDeclaration)
    }
}
'''
