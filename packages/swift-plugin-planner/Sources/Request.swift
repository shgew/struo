import Foundation
import Basics
import PackageModel
import enum TSCUtility.Git

struct PlannerRequest: Decodable {
    struct Package: Decodable {
        let identity: String
        let path: String
        let kind: String
        let location: String
        let version: String?
        let revision: String?
        let traits: [String]
    }

    struct Module: Decodable {
        let package: String
        let target: String
    }

    struct Tool: Decodable {
        let path: String
        let kind: String
    }

    struct Artifact: Decodable {
        let package: String
        let target: String
        let kind: String
        let path: String
        let originUrl: String?
    }

    let schema: Int
    let packages: [Package]
    let consumer: Module
    let plugin: Module
    let tools: [String: Tool]
    let artifacts: [Artifact]
    let swiftBin: String
    let pluginRuntime: String
    let scratch: String
    let outputDirectory: String
    let platform: String
    let configuration: String
    let generatedSources: [String]
    let generatedResources: [String]

    func validate() throws {
        #if !os(macOS)
        throw PlannerError("plugin planning requires an enforced macOS sandbox")
        #endif
        guard schema == 1 else { throw PlannerError("unsupported request schema") }
        guard !packages.isEmpty, packages.filter({ $0.kind == "root" }).count == 1 else {
            throw PlannerError("exactly one selected root is required")
        }
        guard Set(packages.map(\.identity)).count == packages.count else {
            throw PlannerError("duplicate selected package identity")
        }
        guard try Set(packages.map { try nativeIdentity($0.identity) }).count == packages.count else {
            throw PlannerError("duplicate native package identity")
        }
        for package in packages {
            guard !package.identity.isEmpty,
                  package.identity == package.identity.lowercased(),
                  !package.identity.contains("/"),
                  ![".", ".."].contains(package.identity)
            else { throw PlannerError("invalid selected package identity") }
            _ = try AbsolutePath(validating: package.path)
        }
        let scratch = try AbsolutePath(validating: scratch)
        let output = try AbsolutePath(validating: outputDirectory)
        let physicalScratch = try canonicalPath(scratch)
        let physicalOutput = try canonicalPath(output)
        for input in packages.map(\.path) + artifacts.map(\.path) + tools.values.map(\.path) + generatedSources + generatedResources {
            let source = try AbsolutePath(validating: input)
            let physicalSource = try canonicalPath(source)
            for writable in [scratch, output] {
                guard !pathsOverlap(source, writable), try !pathsOverlap(physicalSource, canonicalPath(writable)) else {
                    throw PlannerError("planner writable paths overlap selected inputs")
                }
            }
        }
        guard try packages.allSatisfy({ localFileSystem.isDirectory(try AbsolutePath(validating: $0.path)) }) else {
            throw PlannerError("missing selected source directory")
        }
        guard !pathsOverlap(scratch, output), !pathsOverlap(physicalScratch, physicalOutput) else {
            throw PlannerError("planner scratch and output directories overlap")
        }
        guard !localFileSystem.exists(scratch, followSymlink: false), !localFileSystem.exists(output, followSymlink: false) else {
            throw PlannerError("planner requires fresh scratch and output directories")
        }
        guard platform == "macos", ["debug", "release"].contains(configuration) else {
            throw PlannerError("unsupported plugin build environment")
        }
        var entries = 0
        for input in packages.map(\.path) + artifacts.map(\.path) + generatedSources + generatedResources {
            try validateInputTree(AbsolutePath(validating: input), entries: &entries)
        }
    }

    func configureEnvironment() throws {
        let scratch = try AbsolutePath(validating: scratch)
        let home = scratch.appending("home")
        let temporary = scratch.appending("temporary")
        try localFileSystem.createDirectory(home, recursive: true)
        try localFileSystem.createDirectory(temporary, recursive: true)
        for key in ProcessInfo.processInfo.environment.keys {
            guard unsetenv(key) == 0 else { throw PlannerError("cannot clear planner environment") }
        }
        for (key, value) in ["PATH": swiftBin + ":/usr/bin:/bin", "HOME": home.pathString, "TMPDIR": temporary.pathString] {
            guard setenv(key, value, 1) == 0 else { throw PlannerError("cannot configure planner environment") }
        }
        // Optional manifest Git probes must not execute repository-local hooks.
        Git.tool = "/usr/bin/false"
    }

    func nativeIdentity(_ identity: String) throws -> String {
        guard let selected = packages.first(where: { $0.identity == identity }) else {
            throw PlannerError("missing selected package \(identity)")
        }
        return selected.kind == "root" ? try PackageIdentity(path: AbsolutePath(validating: selected.path)).description : identity
    }
}

func pathsOverlap(_ first: AbsolutePath, _ second: AbsolutePath) -> Bool {
    first.isDescendantOfOrEqual(to: second) || second.isDescendantOfOrEqual(to: first)
}

func canonicalPath(_ path: AbsolutePath) throws -> AbsolutePath {
    var ancestor = path
    var components: [String] = []
    while !localFileSystem.exists(ancestor, followSymlink: false) {
        components.append(ancestor.basename)
        ancestor = ancestor.parentDirectory
    }
    var resolved = try resolveSymlinks(ancestor)
    for component in components.reversed() { resolved = resolved.appending(component: component) }
    return resolved
}

func validateInputTree(_ root: AbsolutePath, entries: inout Int) throws {
    let physicalRoot = try canonicalPath(root)
    var pending = [physicalRoot]
    while let path = pending.popLast() {
        entries += 1
        guard entries <= 100_000 else { throw PlannerError("selected input tree exceeds entry budget") }
        if localFileSystem.isSymlink(path) {
            guard try canonicalPath(path).isDescendantOfOrEqual(to: physicalRoot) else {
                throw PlannerError("selected input symlink escapes its immutable root")
            }
        } else if localFileSystem.isDirectory(path) {
            let children = try localFileSystem.getDirectoryContents(path)
            guard children.count <= 100_000 - entries - pending.count else {
                throw PlannerError("selected input tree exceeds entry budget")
            }
            pending += children.map { path.appending(component: $0) }
        } else if !localFileSystem.isFile(path) {
            throw PlannerError("selected input contains a nonregular file")
        }
    }
}

struct PlannerError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}
