import argparse
import pathlib
import shutil
import subprocess


parser = argparse.ArgumentParser()
parser.add_argument("swiftpm", type=pathlib.Path)
options = parser.parse_args()
revision = "60ee711f97839792b7d3d695e32e09af24b23699"
actual = subprocess.check_output(["git", "-C", str(options.swiftpm), "rev-parse", "HEAD"], text=True).strip()
if actual != revision:
    raise SystemExit("the plugin bridge requires SwiftPM " + revision)
manifest = options.swiftpm / "Package.swift"
text = manifest.read_text()
original = subprocess.check_output(["git", "-C", str(options.swiftpm), "show", "HEAD:Package.swift"], text=True)
expected = original + '''
// Struo selected-input plugin planner
package.products.append(.executable(name: "struo-plugin-plan", targets: ["StruoPluginPlanner"]))
package.targets.append(.executableTarget(
    name: "StruoPluginPlanner",
    dependencies: ["Basics", "PackageModel", "PackageLoading", "PackageGraph", "SPMBuildCore", .product(name: "OrderedCollections", package: "swift-collections"), .product(name: "SwiftToolsSupport-auto", package: "swift-tools-support-core")],
    swiftSettings: commonExperimentalFeatures
))
'''
if text not in [original, expected]:
    raise SystemExit("refusing to modify a changed SwiftPM manifest")
if text != expected:
    manifest.write_text(expected)
shutil.copyfile(pathlib.Path(__file__).parent / "Package.resolved", options.swiftpm / "Package.resolved")
destination = options.swiftpm / "Sources/StruoPluginPlanner"
destination.mkdir(exist_ok=True)
for source in (pathlib.Path(__file__).parent / "Sources").glob("*.swift"):
    shutil.copyfile(source, destination / source.name)
print("Prepared struo-plugin-plan in " + str(options.swiftpm))
