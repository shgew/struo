import argparse
import json
from pathlib import Path


parser = argparse.ArgumentParser(description="Generate an iOS app with resource directory references.")
parser.add_argument("destination", type=Path)
parser.add_argument("--nibs", type=int, default=256)
args = parser.parse_args()
root = args.destination
project = root / "App.xcodeproj"
project.mkdir(parents=True)


def write(path, contents):
    destination = root / path
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(contents, encoding="utf-8")


def asset_json(path, **entries):
    write("Assets.xcassets/" + path, json.dumps({"info": {"author": "xcode", "version": 1}, **entries}))


write("main.swift", "print(\"Hello\")\n")
write("Folder/nested/payload.txt", "folder\n")
write("Payload.bundle/payload.txt", "bundle\n")
write("en.lproj/Localizable.strings", '"hello" = "Hello";\n')
asset_json("Contents.json")
asset_json("Accent.colorset/Contents.json", colors=[{
    "idiom": "universal",
    "color": {"color-space": "srgb", "components": {"red": "1", "green": "0", "blue": "0", "alpha": "1"}},
}])

objects = []
children = []
resources = []


def object_id(body):
    value = f"A{len(objects):023X}"
    objects.append(f"  {value} = {{ {body} }};")
    return value


def file_ref(path, file_type):
    return object_id(f'isa = PBXFileReference; path = "{path}"; lastKnownFileType = {file_type}; sourceTree = "<group>";')


def add_resource(reference):
    children.append(reference)
    resources.append(object_id(f"isa = PBXBuildFile; fileRef = {reference};"))


main = file_ref("main.swift", "sourcecode.swift")
children.append(main)
source = object_id(f"isa = PBXBuildFile; fileRef = {main};")
add_resource(file_ref("Folder", "folder"))
add_resource(file_ref("Payload.bundle", "wrapper.plug-in"))
add_resource(file_ref("Assets.xcassets", "folder.assetcatalog"))
localized = file_ref("en.lproj/Localizable.strings", "text.plist.strings")
add_resource(object_id(f'isa = PBXVariantGroup; name = Localizable.strings; children = ({localized}); sourceTree = "<group>";'))

# Precompiled nibs may be packages or flat files. The app copies them as-is.
for index in range(args.nibs):
    nib = f"View{index:03d}.nib"
    write(nib + "/runtime.nib", f"view {index}\n")
    add_resource(file_ref(nib, "wrapper.nib"))
write("Switch.nib", "flat\n")
add_resource(file_ref("Switch.nib", "wrapper.nib"))

product = object_id("isa = PBXFileReference; path = App.app; explicitFileType = wrapper.application; sourceTree = BUILT_PRODUCTS_DIR;")
products = object_id(f'isa = PBXGroup; name = Products; sourceTree = "<group>"; children = ({product});')
children.append(products)
group = object_id(f'isa = PBXGroup; sourceTree = "<group>"; children = ({", ".join(children)});')
sources_phase = object_id(f"isa = PBXSourcesBuildPhase; files = ({source});")
resources_phase = object_id(f'isa = PBXResourcesBuildPhase; files = ({", ".join(resources)});')
config = object_id("""isa = XCBuildConfiguration; name = Debug; buildSettings = {
    SDKROOT = iphonesimulator;
    SUPPORTED_PLATFORMS = iphonesimulator;
    IPHONEOS_DEPLOYMENT_TARGET = 17.0;
    IBC_STRIP_NIBS = NO;
    TARGETED_DEVICE_FAMILY = 1;
    SWIFT_VERSION = 5.0;
    PRODUCT_NAME = App;
    PRODUCT_BUNDLE_IDENTIFIER = com.example.resources;
    GENERATE_INFOPLIST_FILE = YES;
    CODE_SIGNING_ALLOWED = NO;
  };""")
configs = object_id(f"isa = XCConfigurationList; buildConfigurations = ({config}); defaultConfigurationName = Debug;")
app = object_id(f'isa = PBXNativeTarget; name = App; productType = "com.apple.product-type.application"; productReference = {product}; buildConfigurationList = {configs}; buildPhases = ({sources_phase}, {resources_phase}); dependencies = ();')
root_object = object_id(f"isa = PBXProject; mainGroup = {group}; productRefGroup = {products}; buildConfigurationList = {configs}; targets = ({app}); developmentRegion = en; knownRegions = (en, Base);")
write("App.xcodeproj/project.pbxproj", "// !$*UTF8*$!\n{\n archiveVersion = 1;\n objectVersion = 56;\n objects = {\n" + "\n".join(objects) + f"\n }};\n rootObject = {root_object};\n}}\n")
