import Foundation
import Basics
import PackageModel
import PackageGraph
import SPMBuildCore

struct PlannedCommand: Encodable {
    let kind: String
    let description: String?
    let argv: [String]
    let environment: [String: String]
    let cwd: String?
    let inputs: [String]
    let outputs: [String]
    let outputDirectory: String?
}

struct PluginPlan: Encodable {
    let schema = 1
    let commands: [PlannedCommand]
}

func planPlugin(_ request: PlannerRequest, scope: ObservabilityScope) async throws -> PluginPlan {
    let fs = localFileSystem
    let bin = try AbsolutePath(validating: request.swiftBin)
    let runtime = try AbsolutePath(validating: request.pluginRuntime)
    let toolchain = try UserToolchain(
        swiftSDK: SwiftSDK.hostSwiftSDK(bin, observabilityScope: scope),
        searchStrategy: .custom(searchPaths: [bin], useXcrun: false),
        customLibrariesLocation: .init(
            manifestLibraryPath: bin.parentDirectory.appending(components: "lib", "swift", "pm", "ManifestAPI"),
            pluginLibraryPath: runtime,
            pluginModulesPath: runtime
        )
    )
    let graph = try await selectedGraph(request, toolchain: toolchain, scope: scope)
    for module in graph.allModules {
        if let system = module.underlying as? SystemLibraryModule,
           system.pkgConfig != nil || !(system.providers?.isEmpty ?? true) {
            throw PlannerError("plugin planning requires explicit system-library metadata; native pkg-config/provider discovery is not permitted")
        }
    }
    guard let package = graph.package(for: .plain(try request.nativeIdentity(request.consumer.package))),
          let target = package.modules.first(where: { $0.name == request.consumer.target }) else {
        throw PlannerError("missing selected consumer target")
    }
    let environment = BuildEnvironment(platform: .macOS, configuration: request.configuration == "debug" ? .debug : .release)
    let pluginIdentity = PackageIdentity.plain(try request.nativeIdentity(request.plugin.package))
    let plugins = target.pluginDependencies(satisfying: environment).filter {
        $0.name == request.plugin.target && graph.package(for: $0)?.identity == pluginIdentity
    }
    guard plugins.count == 1, let plugin = plugins.first,
          let native = plugin.underlying as? PluginModule, native.capability == .buildTool else {
        throw PlannerError("missing or ambiguous selected build plugin")
    }
    let tools = try await plugin.preparePluginTools(fileSystem: fs, environment: environment, for: toolchain.targetTriple) { name, _ in
        guard let tool = request.tools[name] else { throw PlannerError("missing explicit plugin tool \(name)") }
        return try AbsolutePath(validating: tool.path)
    }
    guard Set(tools.keys) == Set(request.tools.keys) else { throw PlannerError("explicit plugin tools do not match declared dependencies") }
    for (name, prepared) in tools {
        let tool = request.tools[name]!
        guard prepared.path.pathString == tool.path,
              tool.kind == (prepared.source == .built ? "built" : "vended"),
              fs.isExecutableFile(prepared.path) else {
            throw PlannerError("explicit plugin tool does not match declared dependency \(name)")
        }
    }
    let scratch = try AbsolutePath(validating: request.scratch)
    let output = try AbsolutePath(validating: request.outputDirectory)
    try fs.createDirectory(output, recursive: true)
    let runner = DefaultPluginScriptRunner(fileSystem: fs, cacheDir: scratch.appending("compiled"), toolchain: toolchain)
    let result = try await native.invoke(
        module: plugin,
        action: .createBuildToolCommands(
            package: package, target: target,
            pluginGeneratedSources: try request.generatedSources.map { try AbsolutePath(validating: $0) },
            pluginGeneratedResources: try request.generatedResources.map { try AbsolutePath(validating: $0) }
        ),
        buildEnvironment: environment,
        workers: 1,
        scriptRunner: runner,
        workingDirectory: package.path,
        outputDirectory: output,
        toolSearchDirectories: [],
        accessibleTools: tools,
        writableDirectories: [output],
        readOnlyDirectories: try (request.packages.map(\.path) + request.artifacts.map(\.path) + request.tools.values.map(\.path) + request.generatedSources + request.generatedResources).map { try AbsolutePath(validating: $0) },
        allowNetworkConnections: [],
        pkgConfigDirectories: [],
        sdkRootPath: toolchain.sdkRootPath,
        fileSystem: fs,
        modulesGraph: graph,
        observabilityScope: scope
    )
    guard result.succeeded, !scope.errorsReported,
          !result.diagnostics.contains(where: { $0.severity == .error }) else {
        throw PlannerError("selected plugin invocation failed: \(result.diagnostics)")
    }
    func command(_ configuration: BuildToolPluginInvocationResult.CommandConfiguration, kind: String, inputs: [AbsolutePath], outputs: [AbsolutePath], directory: AbsolutePath? = nil) throws -> PlannedCommand {
        guard tools.values.contains(where: { $0.path == configuration.executable }) else {
            throw PlannerError("plugin command executable is not an explicitly supplied tool")
        }
        guard try (outputs + (directory.map { [$0] } ?? [])).allSatisfy({
            try $0.isDescendantOfOrEqual(to: output) && canonicalPath($0).isDescendantOfOrEqual(to: canonicalPath(output))
        }) else {
            throw PlannerError("plugin command output escapes its declared output directory")
        }
        return PlannedCommand(
            kind: kind, description: configuration.displayName,
            argv: [configuration.executable.pathString] + configuration.arguments,
            environment: Dictionary(uniqueKeysWithValues: configuration.environment.map { ($0.key.description, $0.value) }),
            cwd: configuration.workingDirectory?.pathString,
            inputs: inputs.map(\.pathString), outputs: outputs.map(\.pathString),
            outputDirectory: directory?.pathString
        )
    }
    let build = try result.buildCommands.map { try command($0.configuration, kind: "build", inputs: $0.inputFiles, outputs: $0.outputFiles) }
    let prebuild = try result.prebuildCommands.map { try command($0.configuration, kind: "prebuild", inputs: [], outputs: [], directory: $0.outputFilesDirectory) }
    return PluginPlan(commands: prebuild + build)
}
