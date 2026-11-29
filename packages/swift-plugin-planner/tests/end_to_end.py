import argparse
import json
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest


parser = argparse.ArgumentParser()
parser.add_argument("--planner", required=True)
parser.add_argument("--swift-bin", required=True)
parser.add_argument("--plugin-runtime", required=True)
options, remaining = parser.parse_known_args()


class SelectedPluginPlannerTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="struo-selected-plugin-")
        self.addCleanup(self.directory.cleanup)
        self.root = pathlib.Path(self.directory.name)
        self.app = self.root / "opaque-app-tree"
        self.vendor = self.root / "opaque-vendor-tree"
        self.write(self.app / "Package.swift", '''// swift-tools-version: 6.0
import PackageDescription
let package = Package(name: "App", dependencies: [.package(url: "https://unreachable.invalid/vendor.git", exact: "1.2.3")], targets: [.executableTarget(name: "App", plugins: [.plugin(name: "Generate", package: "vendor")])])
''')
        self.write(self.app / "Sources/App/main.swift", "print(generatedValue())\n")
        self.write(self.app / "Package.resolved", "deliberately invalid: the planner must not read this file\n")
        self.write(self.vendor / "Package.swift", '''// swift-tools-version: 6.0
import PackageDescription
let package = Package(name: "Vendor", products: [.plugin(name: "Generate", targets: ["Generate"])], targets: [.plugin(name: "Generate", capability: .buildTool(), dependencies: ["Generator"]), .executableTarget(name: "Generator")])
''')
        self.write(self.vendor / "Plugins/Generate/plugin.swift", '''import PackagePlugin
@main struct Generate: BuildToolPlugin {
    func createBuildCommands(context: PluginContext, target: Target) throws -> [Command] {
        let output = context.pluginWorkDirectoryURL.appending(path: "Generated.swift")
        return [.buildCommand(displayName: "Generate settled source", executable: try context.tool(named: "Generator").url, arguments: [output.path], outputFiles: [output])]
    }
}
''')
        self.write(self.vendor / "Sources/Generator/main.swift", "fatalError(\"must use the explicitly supplied tool\")\n")
        self.tool = self.root / "explicit-generator"
        self.write(self.tool, '#!/usr/bin/python3\nimport pathlib,sys\npathlib.Path(sys.argv[1]).write_text("func generatedValue() -> Int { 37 }\\n")\n')
        self.tool.chmod(0o755)
        self.request = {
            "schema": 1,
            "packages": [
                {"identity": "app", "path": str(self.app), "kind": "root", "location": str(self.app), "traits": []},
                {"identity": "vendor", "path": str(self.vendor), "kind": "remoteSourceControl", "location": "https://unreachable.invalid/vendor.git", "version": "1.2.3", "revision": "a" * 40, "traits": []},
            ],
            "consumer": {"package": "app", "target": "App"},
            "plugin": {"package": "vendor", "target": "Generate"},
            "tools": {"Generator": {"path": str(self.tool), "kind": "built"}},
            "artifacts": [],
            "swift_bin": options.swift_bin,
            "plugin_runtime": options.plugin_runtime,
            "scratch": str(self.root / "scratch"),
            "output_directory": str(self.root / "outputs"),
            "platform": "macos",
            "configuration": "debug",
            "generated_sources": [],
            "generated_resources": [],
        }

    def write(self, path, text):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def plan(self):
        request = self.root / "request.json"
        request.write_text(json.dumps(self.request))
        env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0")
        return subprocess.run([options.planner, str(request)], capture_output=True, text=True, env=env)

    def test_exported_trees_use_only_explicit_tools_without_reading_a_lock(self):
        before = (self.app / "Package.resolved").read_bytes()
        planned = self.plan()
        self.assertEqual(planned.returncode, 0, planned.stderr)
        result = json.loads(planned.stdout)
        self.assertEqual(len(result["commands"]), 1)
        command = result["commands"][0]
        self.assertEqual(command["kind"], "build")
        self.assertEqual(command["argv"][0], str(self.tool))
        self.assertIn(str(self.tool), command["inputs"])
        output = pathlib.Path(command["outputs"][0])
        self.assertFalse(output.exists(), "planning must not execute generated commands")
        output.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(command["argv"], check=True)
        executable = self.root / "App"
        subprocess.run([str(pathlib.Path(options.swift_bin) / "swiftc"), str(self.app / "Sources/App/main.swift"), str(output), "-o", str(executable)], check=True)
        self.assertEqual(subprocess.check_output([str(executable)], text=True), "37\n")
        self.assertEqual((self.app / "Package.resolved").read_bytes(), before)
        self.assertFalse((self.vendor / ".git").exists())
        self.assertFalse((self.app / ".build").exists())

    def test_missing_selected_manifest_fails_instead_of_fetching(self):
        self.request["packages"] = self.request["packages"][:1]
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("missing selected dependency vendor", planned.stderr)
        self.assertEqual(planned.stdout, "")

    def test_missing_explicit_tool_fails_instead_of_building_it(self):
        self.request["tools"] = {}
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertEqual(planned.stdout, "")
        self.assertFalse((self.vendor / ".build").exists())

    def test_writable_ancestor_of_sources_is_rejected(self):
        self.request["output_directory"] = str(self.root)
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("writable paths overlap selected inputs", planned.stderr)

    def test_writable_symlink_into_sources_is_rejected(self):
        output = self.root / "outputs"
        output.symlink_to(self.app, target_is_directory=True)
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("writable paths overlap selected inputs", planned.stderr)

    def test_plugin_output_symlink_cannot_escape_into_sources(self):
        plugin = self.vendor / "Plugins/Generate/plugin.swift"
        plugin.write_text('''import PackagePlugin
import Foundation
@main struct Generate: BuildToolPlugin {
    func createBuildCommands(context: PluginContext, target: Target) throws -> [Command] {
        let link = context.pluginWorkDirectoryURL.appending(path: "link")
        try FileManager.default.createSymbolicLink(atPath: link.path, withDestinationPath: context.package.directoryURL.path)
        let output = link.appending(path: "Package.swift")
        return [.buildCommand(displayName: "Escaping output", executable: try context.tool(named: "Generator").url, arguments: [output.path], outputFiles: [output])]
    }
}
''')
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("output escapes", planned.stderr)

    def test_selected_source_location_substitution_is_rejected(self):
        self.request["packages"][1]["location"] = "https://other.invalid/vendor.git"
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("selected dependency location mismatch", planned.stderr)

    def test_built_tool_cannot_be_misclassified_as_vended(self):
        self.request["tools"]["Generator"]["kind"] = "vended"
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("explicit plugin tool does not match", planned.stderr)

    def test_undeclared_explicit_tools_are_rejected(self):
        self.request["tools"]["Unrelated"] = self.request["tools"]["Generator"]
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("explicit plugin tools do not match", planned.stderr)

    def test_ambient_environment_is_not_visible_to_plugins(self):
        plugin = self.vendor / "Plugins/Generate/plugin.swift"
        plugin.write_text(plugin.read_text().replace("import PackagePlugin", "import PackagePlugin\nimport Foundation").replace("arguments: [output.path]", 'arguments: [output.path, ProcessInfo.processInfo.environment["STRUO_TEST_SECRET"] ?? "sanitized"]'))
        os.environ["STRUO_TEST_SECRET"] = "must-not-leak"
        self.addCleanup(os.environ.pop, "STRUO_TEST_SECRET")
        planned = self.plan()
        self.assertEqual(planned.returncode, 0, planned.stderr)
        self.assertEqual(json.loads(planned.stdout)["commands"][0]["argv"][-1], "sanitized")

    def test_relative_parent_dependency_uses_the_original_manifest_base(self):
        vendor = self.root / "vendor"
        shutil.copytree(self.vendor, vendor)
        app = vendor / "example"
        shutil.copytree(self.app, app)
        manifest = app / "Package.swift"
        manifest.write_text(manifest.read_text().replace('.package(url: "https://unreachable.invalid/vendor.git", exact: "1.2.3")', '.package(path: "..")'))
        self.request["packages"][0].update(path=str(app), location=str(app))
        self.request["packages"][1].update(path=str(vendor), location=str(vendor), kind="fileSystem")
        planned = self.plan()
        self.assertEqual(planned.returncode, 0, planned.stderr)
        self.assertEqual(json.loads(planned.stdout)["commands"][0]["argv"][0], str(self.tool))

    def test_manifest_and_plugin_cannot_write_selected_sources(self):
        manifest = self.app / "Package.swift"
        manifest.write_text(manifest.read_text().replace("import PackageDescription", 'import PackageDescription\nimport Foundation\ntry? Data("changed".utf8).write(to: URL(fileURLWithPath: #filePath).deletingLastPathComponent().appending(path: "manifest-write"))'))
        plugin = self.vendor / "Plugins/Generate/plugin.swift"
        plugin.write_text(plugin.read_text().replace("import PackagePlugin", "import PackagePlugin\nimport Foundation").replace("let output =", 'try? Data("changed".utf8).write(to: context.package.directoryURL.appending(path: "plugin-write"))\n        let output ='))
        planned = self.plan()
        self.assertEqual(planned.returncode, 0, planned.stderr)
        self.assertFalse((self.app / "manifest-write").exists())
        self.assertFalse((self.app / "plugin-write").exists())

    def test_plugin_cannot_modify_explicit_tools(self):
        plugin = self.vendor / "Plugins/Generate/plugin.swift"
        plugin.write_text(plugin.read_text().replace("import PackagePlugin", "import PackagePlugin\nimport Foundation").replace("let output =", 'try? Data("changed".utf8).write(to: try context.tool(named: "Generator").url)\n        let output ='))
        before = self.tool.read_bytes()
        planned = self.plan()
        self.assertEqual(planned.returncode, 0, planned.stderr)
        self.assertEqual(self.tool.read_bytes(), before)

    def test_optional_native_git_probes_cannot_execute_repository_hooks(self):
        for arguments in [["init", "-q"], ["add", "."], ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "fixture"]]:
            subprocess.run(["git", "-C", str(self.app)] + arguments, check=True)
        hook = self.root / "fsmonitor-hook"
        self.write(hook, "#!/bin/sh\nprintf changed > " + str(self.app / "probe-write") + "\nexit 0\n")
        hook.chmod(0o755)
        subprocess.run(["git", "-C", str(self.app), "config", "core.fsmonitor", str(hook)], check=True)
        planned = self.plan()
        self.assertEqual(planned.returncode, 0, planned.stderr)
        self.assertFalse((self.app / "probe-write").exists())

    def test_escaping_source_symlink_is_rejected(self):
        outside = self.root / "outside.swift"
        self.write(outside, "print(37)\n")
        source = self.app / "Sources/App/main.swift"
        source.unlink()
        source.symlink_to(outside)
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("selected input symlink escapes", planned.stderr)
        self.assertEqual(outside.read_text(), "print(37)\n")

    def test_duplicate_root_artifacts_use_the_logical_selected_identity(self):
        manifest = self.app / "Package.swift"
        manifest.write_text(manifest.read_text().replace("targets: [", 'targets: [.binaryTarget(name: "Binary", url: "https://unreachable.invalid/Binary.zip", checksum: "' + "a" * 64 + '"), '))
        for name in ["First.xcframework", "Second.xcframework"]:
            path = self.root / name
            path.mkdir()
            self.request["artifacts"].append({"package": "app", "target": "Binary", "kind": "xcframework", "path": str(path)})
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("duplicate selected binary artifact", planned.stderr)

    def test_native_root_identity_collision_is_rejected(self):
        app = self.root / "vendor"
        shutil.copytree(self.app, app)
        self.request["packages"][0].update(path=str(app), location=str(app))
        planned = self.plan()
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("duplicate native package identity", planned.stderr)

    def test_writable_descendant_of_generated_inputs_is_rejected(self):
        resources = self.root / "resources"
        self.write(resources / "selected.txt", "immutable resource\n")
        scratch = resources / "planner-scratch"
        self.request["generated_resources"] = [str(resources)]
        self.request["scratch"] = str(scratch)
        planned = self.plan()
        self.assertFalse(scratch.exists(), "planning must not mutate selected resources")
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("writable paths overlap selected inputs", planned.stderr)

    def test_system_library_context_does_not_probe_undeclared_pkg_config(self):
        manifest = self.app / "Package.swift"
        manifest.write_text(manifest.read_text().replace('targets: [', 'targets: [.systemLibrary(name: "HostPC", pkgConfig: "fixture"), ').replace('name: "App", plugins:', 'name: "App", dependencies: ["HostPC"], plugins:'))
        self.write(self.app / "Sources/HostPC/module.modulemap", 'module HostPC [system] { header "host.h" export * }\n')
        self.write(self.app / "Sources/HostPC/host.h", "\n")
        toolchain = self.root / "toolchain"
        bin = toolchain / "bin"
        bin.mkdir(parents=True)
        for tool in pathlib.Path(options.swift_bin).iterdir():
            (bin / tool.name).symlink_to(tool)
        (toolchain / "lib").symlink_to(pathlib.Path(options.swift_bin).parent / "lib", target_is_directory=True)
        marker = self.app / "pkg-config-probe"
        shim = bin / "pkg-config"
        self.write(shim, '#!/usr/bin/python3\nimport pathlib\npathlib.Path(' + repr(str(marker)) + ').write_text("executed")\nprint("/nonexistent")\n')
        shim.chmod(0o755)
        self.request["swift_bin"] = str(bin)
        planned = self.plan()
        self.assertFalse(marker.exists(), "native context serialization must not execute undeclared pkg-config")
        self.assertNotEqual(planned.returncode, 0)
        self.assertIn("explicit system-library metadata", planned.stderr)

    def test_opaque_relocation_preserves_logical_local_dependency_locations(self):
        manifest = self.app / "Package.swift"
        manifest.write_text(manifest.read_text().replace('.package(url: "https://unreachable.invalid/vendor.git", exact: "1.2.3")', '.package(path: "../vendor")'))
        self.request["packages"][0]["location"] = str(self.root / "logical/app")
        self.request["packages"][1].update(location=str(self.root / "logical/vendor"), kind="fileSystem")
        planned = self.plan()
        self.assertEqual(planned.returncode, 0, planned.stderr)
        self.assertEqual(json.loads(planned.stdout)["commands"][0]["argv"][0], str(self.tool))


unittest.main(argv=[__file__] + remaining)
