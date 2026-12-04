#!/usr/bin/env python3
import argparse
import json
from pathlib import Path
import plistlib
import xml.etree.ElementTree as ET


TIERS = {"smoke": 10, "medium": 100, "large": 300, "extra-large": 600}
SOURCES_PER_FRAMEWORK = 8
APP = "BenchmarkApp"
TESTS = "BenchmarkTests"
EXTENSIONS = ("ShareExtension", "NotificationExtension")
LEAF_EDIT = Path(f"{APP}/Caption.swift")
CORE_EDIT = Path("Module000/Value.swift")
MARKER = "BENCHMARK_{kind}_{revision:04d}"


def marker(kind, revision):
    return MARKER.format(kind=kind, revision=revision)


def modules(count):
    return [f"Module{i:03d}" for i in range(count)]


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def write_plist(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(plistlib.dumps(value, sort_keys=False))


class Project:
    def __init__(self):
        self.objects = {}
        self.sources = []
        self.products = {}
        self.targets = {}
        self.project = self.add("PBXProject")

    def add(self, isa, **fields):
        identifier = f"{len(self.objects) + 1:024X}"
        self.objects[identifier] = {"isa": isa, **fields}
        return identifier

    def configuration(self, **settings):
        return self.add("XCConfigurationList", defaultConfigurationIsVisible="0", defaultConfigurationName="Debug",
                        buildConfigurations=[self.add("XCBuildConfiguration", name="Debug", buildSettings=settings)])

    def file(self, path, file_type):
        ref = self.add("PBXFileReference", path=str(path), lastKnownFileType=file_type, sourceTree="<group>")
        self.sources.append(ref)
        return ref

    def phase(self, phase, refs, **fields):
        return self.add(f"PBX{phase}BuildPhase", buildActionMask="2147483647", runOnlyForDeploymentPostprocessing="0",
                        files=[self.add("PBXBuildFile", fileRef=ref, **settings) for ref, settings in refs], **fields)

    def dependency(self, name):
        target = self.targets[name]
        proxy = self.add("PBXContainerItemProxy", containerPortal=self.project, proxyType="1",
                         remoteGlobalIDString=target, remoteInfo=name)
        return self.add("PBXTargetDependency", target=target, targetProxy=proxy)

    def target(self, name, kind, extension, file_type, *, sources, resources=(), dependencies=(),
               links=(), embedded_frameworks=(), embedded_extensions=(), **settings):
        phases = [self.phase("Sources", [(s, {}) for s in sources])]
        if links:
            phases.append(self.phase("Frameworks", [(self.products[link], {}) for link in links]))
        if resources:
            phases.append(self.phase("Resources", [(r, {}) for r in resources]))
        for products, destination, title in (
            (embedded_frameworks, "10", "Embed Frameworks"), (embedded_extensions, "13", "Embed App Extensions"),
        ):
            if products:
                phases.append(self.phase("CopyFiles", [
                    (self.products[product], {"settings": {"ATTRIBUTES": ["CodeSignOnCopy", "RemoveHeadersOnCopy"]}})
                    for product in products
                ], dstPath="", dstSubfolderSpec=destination, name=title))
        self.products[name] = self.add("PBXFileReference", explicitFileType=file_type,
                                       path=f"{name}.{extension}", sourceTree="BUILT_PRODUCTS_DIR")
        bundle_name = f"{APP}.{name}" if kind == "app-extension" else name
        self.targets[name] = self.add(
            "PBXNativeTarget", name=name, productName=name, productReference=self.products[name],
            productType=f"com.apple.product-type.{kind}", buildPhases=phases, buildRules=[],
            dependencies=[self.dependency(dep) for dep in dependencies],
            buildConfigurationList=self.configuration(
                PRODUCT_NAME="$(TARGET_NAME)", PRODUCT_BUNDLE_IDENTIFIER=f"org.example.benchmark.{bundle_name}",
                GENERATE_INFOPLIST_FILE="YES", MARKETING_VERSION="1.0", CURRENT_PROJECT_VERSION="1", **settings),
        )

    def save(self, root):
        products = self.add("PBXGroup", name="Products", sourceTree="<group>", children=list(self.products.values()))
        main = self.add("PBXGroup", sourceTree="<group>", children=[*self.sources, products])
        self.objects[self.project].update(
            mainGroup=main, productRefGroup=products, compatibilityVersion="Xcode 14.0", projectDirPath="", projectRoot="",
            developmentRegion="en", knownRegions=["en", "Base"], targets=list(self.targets.values()),
            buildConfigurationList=self.configuration(
                SDKROOT="iphonesimulator", SUPPORTED_PLATFORMS="iphonesimulator", IPHONEOS_DEPLOYMENT_TARGET="17.0",
                TARGETED_DEVICE_FAMILY="1,2", ONLY_ACTIVE_ARCH="YES", ARCHS="$(NATIVE_ARCH_ACTUAL)",
                CODE_SIGN_IDENTITY="-", SWIFT_VERSION="5.0", SWIFT_OPTIMIZATION_LEVEL="-Onone",
                GCC_OPTIMIZATION_LEVEL="0", CLANG_ENABLE_MODULES="YES", CLANG_ENABLE_OBJC_ARC="YES",
                DEBUG_INFORMATION_FORMAT="dwarf", ENABLE_DEBUG_DYLIB="NO", COMPILATION_CACHE_ENABLE_CACHING="NO",
            ),
        )
        write_plist(root / f"{APP}.xcodeproj/project.pbxproj", {
            "archiveVersion": "1", "classes": {}, "objectVersion": "56", "objects": self.objects, "rootObject": self.project,
        })
        workspace = ET.Element("Workspace", version="1.0")
        ET.SubElement(workspace, "FileRef", location=f"group:{APP}.xcodeproj")
        write_xml(root / f"{APP}.xcworkspace/contents.xcworkspacedata", workspace)
        scheme = ET.Element("Scheme", version="1.7")
        build = ET.SubElement(scheme, "BuildAction", parallelizeBuildables="YES", buildImplicitDependencies="NO")
        entries = ET.SubElement(build, "BuildActionEntries")
        for name, product in ((APP, f"{APP}.app"), (TESTS, f"{TESTS}.xctest")):
            entry = ET.SubElement(entries, "BuildActionEntry", buildForTesting="YES", buildForRunning="YES",
                                  buildForProfiling="NO", buildForArchiving="NO", buildForAnalyzing="NO")
            self.buildable(entry, name, product)
        test = ET.SubElement(scheme, "TestAction", buildConfiguration="Debug")
        testable = ET.SubElement(ET.SubElement(test, "Testables"), "TestableReference", skipped="NO")
        self.buildable(testable, TESTS, f"{TESTS}.xctest")
        write_xml(root / f"{APP}.xcodeproj/xcshareddata/xcschemes/{APP}.xcscheme", scheme)

    def buildable(self, element, name, product):
        ET.SubElement(element, "BuildableReference", BuildableIdentifier="primary", BlueprintIdentifier=self.targets[name],
                      BuildableName=product, BlueprintName=name, ReferencedContainer=f"container:{APP}.xcodeproj")


def write_xml(path, element):
    path.parent.mkdir(parents=True, exist_ok=True)
    ET.indent(element, space="   ")
    ET.ElementTree(element).write(path, encoding="utf-8", xml_declaration=True)


def leaf_source(revision):
    return f'func caption() -> String {{ "{marker("LEAF", revision)}" }}\n'


def core_source(revision):
    return (f'public func coreCaption() -> String {{ "{marker("CORE", revision)}" }}\n'
            'public func value() -> Int { part1(0) }\n')


def add_framework(root, project, names, index):
    name = names[index]
    if index == 0:
        deps = []
        source = core_source(0)
    else:
        group, lane = divmod(index, 10)
        if group < 3:
            deps = [names[0 if group == 0 else lane]]
        else:
            deps = [names[10 + lane + 10 * (group % 2)]]
        source = (f"import {deps[0]}\n\n"
                  f"public func value() -> Int {{ part1({deps[0]}.value() &+ {index}) }}\n")
    value = Path(name) / "Value.swift"
    write(root / value, source)
    sources = [project.file(value, "sourcecode.swift")]
    for number in range(1, SOURCES_PER_FRAMEWORK):
        path = Path(name) / f"Part{number}.swift"
        result = f"(1...{16 + number}).reduce(seed) {{ ($0 &* 31) ^ ($1 + {index}) }}"
        if number + 1 < SOURCES_PER_FRAMEWORK:
            result = f"part{number + 1}({result})"
        write(root / path, f"""func part{number}(_ seed: Int) -> Int {{
    {result}
}}
""")
        sources.append(project.file(path, "sourcecode.swift"))
    resources = []
    if index % 10 == 0:
        resource = Path(name) / "Module.txt"
        write(root / resource, f"Fixture resource for {name}.\n")
        resources.append(project.file(resource, "text"))
    project.target(name, "framework", "framework", "wrapper.framework", sources=sources, resources=resources,
                   dependencies=deps, links=deps, DEFINES_MODULE="YES", SKIP_INSTALL="YES",
                   APPLICATION_EXTENSION_API_ONLY="YES", LD_RUNPATH_SEARCH_PATHS="$(inherited) @loader_path/..")


def add_extensions(root, project):
    extension_specs = {
        "ShareExtension": ("com.apple.share-services", "UIKit", "UIViewController",
                           {"NSExtensionActivationRule": {"NSExtensionActivationSupportsText": True}}),
        "NotificationExtension": ("com.apple.usernotifications.service", "UserNotifications",
                                  "UNNotificationServiceExtension", {}),
    }
    for name in EXTENSIONS:
        point, system_module, base, attributes = extension_specs[name]
        source = Path(name) / "Principal.swift"
        write(root / source, f"import {system_module}\n\nfinal class Principal: {base} {{}}\n")
        plist = Path(name) / "Info.plist"
        write_plist(root / plist, {"NSExtension": {
            "NSExtensionPointIdentifier": point, "NSExtensionPrincipalClass": "$(PRODUCT_MODULE_NAME).Principal",
            **({"NSExtensionAttributes": attributes} if attributes else {}),
        }})
        project.target(name, "app-extension", "appex", "wrapper.app-extension",
                       sources=[project.file(source, "sourcecode.swift")], INFOPLIST_FILE=str(plist),
                       APPLICATION_EXTENSION_API_ONLY="YES", SKIP_INSTALL="YES")


def add_app(root, project, names):
    main = Path(APP) / "AppDelegate.swift"
    used = [names[0], *names[9::10]]
    imports = "\n".join(f"import {name}" for name in used)
    terms = ", ".join(f"{name}.value()" for name in used)
    write(root / main, f"""import UIKit
{imports}

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {{
    var window: UIWindow?

    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {{
        let controller = UIViewController()
        let label = UILabel(frame: UIScreen.main.bounds)
        let values = [{terms}]
        label.text = caption() + " \\(values.reduce(0, &+)) " + coreCaption()
        label.textAlignment = .center
        controller.view = label
        let window = UIWindow(frame: UIScreen.main.bounds)
        window.rootViewController = controller
        window.makeKeyAndVisible()
        self.window = window
        return true
    }}
}}
""")
    write(root / LEAF_EDIT, leaf_source(0))
    objc = Path(APP) / "Badge.m"
    write(root / objc, """#import <Foundation/Foundation.h>

@interface BenchmarkBadge : NSObject
@end

@implementation BenchmarkBadge
@end
""")
    text = Path(APP) / "Fixture.txt"
    write(root / text, "Generated application resource.\n")
    assets = Path(APP) / "Assets.xcassets"
    info = {"author": "xcode", "version": 1}
    write(root / assets / "Contents.json", json.dumps({"info": info}) + "\n")
    write(root / assets / "Accent.colorset/Contents.json", json.dumps({"info": info, "colors": [{
        "idiom": "universal", "color": {"color-space": "srgb", "components": {
            "red": "0.10", "green": "0.30", "blue": "0.75", "alpha": "1.00",
        }},
    }]}) + "\n")
    project.target(APP, "application", "app", "wrapper.application",
                   sources=[project.file(path, kind) for path, kind in (
                       (main, "sourcecode.swift"), (LEAF_EDIT, "sourcecode.swift"), (objc, "sourcecode.c.objc"),
                   )], resources=[project.file(text, "text"), project.file(assets, "folder.assetcatalog")],
                   dependencies=[*names, *EXTENSIONS], links=names, embedded_frameworks=names,
                   embedded_extensions=EXTENSIONS, LD_RUNPATH_SEARCH_PATHS="$(inherited) @executable_path/Frameworks")


def add_tests(root, project):
    source = Path(TESTS) / "FixtureTests.swift"
    write(root / source, """import XCTest

final class FixtureTests: XCTestCase {
    func testFixtureNumber() {
        XCTAssertEqual((1...4).reduce(0, +), 10)
    }
}
""")
    project.target(TESTS, "bundle.unit-test", "xctest", "wrapper.cfbundle",
                   sources=[project.file(source, "sourcecode.swift")], SKIP_INSTALL="YES")


def generate(root, tier):
    root.mkdir(parents=True, exist_ok=False)
    project = Project()
    names = modules(TIERS[tier])
    for index in range(len(names)):
        add_framework(root, project, names, index)
    add_extensions(root, project)
    add_app(root, project, names)
    add_tests(root, project)
    project.save(root)


def main():
    parser = argparse.ArgumentParser(description="Generate a dependency-free iOS benchmark workspace.")
    parser.add_argument("destination", type=Path, help="new directory for the generated workspace")
    parser.add_argument("--tier", choices=TIERS, default="large")
    args = parser.parse_args()
    generate(args.destination, args.tier)


if __name__ == "__main__":
    main()
