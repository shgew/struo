import Foundation
import Dispatch
import Basics
import PackageModel
import PackageLoading
import PackageGraph
import OrderedCollections
import struct TSCUtility.Version

func selectedGraph(
    _ request: PlannerRequest,
    toolchain: UserToolchain,
    scope: ObservabilityScope
) async throws -> ModulesGraph {
    let fs = localFileSystem
    let resolver = DefaultIdentityResolver()
    let loader = ManifestLoader(toolchain: toolchain)
    var manifests: [PackageIdentity: Manifest] = [:]
    var roots: [AbsolutePath: Manifest] = [:]
    var external: OrderedDictionary<PackageIdentity, (manifest: Manifest, fs: FileSystem)> = [:]
    var traits = EnabledTraitsMap()
    let selectedPackages = Dictionary(uniqueKeysWithValues: request.packages.map { (PackageIdentity.plain($0.identity), $0) })
    for selected in request.packages.sorted(by: { $0.identity < $1.identity }) {
        let identity = PackageIdentity.plain(selected.identity)
        let source = try AbsolutePath(validating: selected.path)
        let path = source
        let kind: PackageReference.Kind
        switch selected.kind {
        case "root":
            kind = .root(path)
        case "remoteSourceControl":
            kind = .remoteSourceControl(SourceControlURL(selected.location))
        case "localSourceControl":
            kind = .localSourceControl(try AbsolutePath(validating: selected.location))
        case "fileSystem":
            kind = .fileSystem(source)
        case "registry":
            kind = .registry(identity)
        default:
            throw PlannerError("unsupported selected package kind")
        }
        let version = try selected.version.map { try Version(versionString: $0) }
        let logicalParent = ["root", "fileSystem", "localSourceControl"].contains(selected.kind) ? try AbsolutePath(validating: selected.location) : source
        let mapper = SelectedDependencyMapper(parent: logicalParent, base: DefaultDependencyMapper(identityResolver: resolver))
        let manifest = try await loader.load(
            packagePath: path,
            packageIdentity: .plain(try request.nativeIdentity(selected.identity)),
            packageKind: kind,
            packageLocation: selected.location,
            packageVersion: (version, selected.revision),
            currentToolsVersion: .current,
            identityResolver: resolver,
            dependencyMapper: mapper,
            fileSystem: fs,
            observabilityScope: scope,
            delegateQueue: DispatchQueue(label: "struo.manifest")
        )
        manifests[identity] = manifest
        traits[manifest] = EnabledTraits(selected.traits, setBy: .traitConfiguration)
        if selected.kind == "root" {
            roots[path] = manifest
        } else {
            external[identity] = (manifest, fs)
        }
    }
    for manifest in manifests.values {
        for dependency in try manifest.dependenciesRequired(for: .everything, traits[manifest]) {
            guard let selected = selectedPackages[dependency.identity] else {
                throw PlannerError("missing selected dependency \(dependency.identity)")
            }
            let matches: Bool
            switch dependency {
            case .fileSystem(let dependency):
                matches = selected.kind == "fileSystem" && dependency.path.pathString == selected.location
            case .sourceControl(let dependency):
                switch dependency.location {
                case .local(let path):
                    matches = selected.kind == "localSourceControl" && path.pathString == selected.location
                case .remote(let url):
                    matches = selected.kind == "remoteSourceControl" && CanonicalPackageLocation(url.absoluteString) == CanonicalPackageLocation(selected.location)
                }
            case .registry:
                matches = selected.kind == "registry"
            }
            guard matches else { throw PlannerError("selected dependency location mismatch for \(dependency.identity)") }
        }
    }
    var artifacts: [PackageIdentity: [String: BinaryArtifact]] = [:]
    for selected in request.artifacts {
        let kind: BinaryModule.Kind
        switch selected.kind {
        case "xcframework": kind = .xcframework
        case "artifactbundle": kind = .artifactsArchive(types: [])
        default: throw PlannerError("unsupported selected binary artifact kind")
        }
        let identity = PackageIdentity.plain(selected.package)
        let nativeIdentity = PackageIdentity.plain(try request.nativeIdentity(selected.package))
        guard let manifest = manifests[identity],
              manifest.targets.contains(where: { $0.name == selected.target && $0.type == .binary }),
              artifacts[nativeIdentity]?[selected.target] == nil else {
            throw PlannerError("invalid or duplicate selected binary artifact")
        }
        let path = try AbsolutePath(validating: selected.path)
        guard fs.isDirectory(path) else { throw PlannerError("missing selected binary artifact") }
        artifacts[nativeIdentity, default: [:]][selected.target] = BinaryArtifact(kind: kind, originURL: selected.originUrl, path: path)
    }
    let root = try PackageGraphRoot(
        input: PackageGraphRootInput(packages: roots.keys.sorted()),
        manifests: roots,
        observabilityScope: scope,
        enabledTraitsMap: traits
    )
    let graph = try ModulesGraph.load(
        root: root,
        identityResolver: resolver,
        externalManifests: external,
        binaryArtifacts: artifacts,
        prebuilts: [:],
        fileSystem: fs,
        observabilityScope: scope,
        enabledTraitsMap: traits
    )
    guard !scope.errorsReported else { throw PlannerError("selected graph diagnostics") }
    return graph
}

struct SelectedDependencyMapper: DependencyMapper {
    let parent: AbsolutePath
    let base: DefaultDependencyMapper

    func mappedDependency(_ dependency: MappablePackageDependency, fileSystem: FileSystem) throws -> PackageDependency {
        try base.mappedDependency(
            MappablePackageDependency(parentPackagePath: parent, kind: dependency.kind, productFilter: dependency.productFilter, traits: dependency.traits),
            fileSystem: fileSystem
        )
    }
}
