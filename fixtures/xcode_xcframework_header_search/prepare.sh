#!/bin/bash
set -euo pipefail

work=$1
fixture=$(cd "$(dirname "$0")" && pwd -P)
mkdir -p "$work/vendor" "$work/staging" "$work/project/Consumer.xcodeproj"
cp "$fixture/"{Consumer.swift,MapReader.m,SourceCore.c,SourceCore.h} "$work/project/"
project="$work/project/Consumer.xcodeproj/project.pbxproj"
sed "s|VENDOR_PATH|$work/vendor|g" "$fixture/Consumer.xcodeproj/project.pbxproj" > "$project"
if [ "${MODULE_MAPS:-0}" = 1 ]; then
    sed -i '' '/\/\* MODULE_MAP_FLAGS \*\//c\
			OTHER_CFLAGS = ("-fmodule-map-file=\\"$(BUILT_PRODUCTS_DIR)/Core.framework/Modules/module.modulemap\\"", "-fmodule-map-file=\\"$(BUILT_PRODUCTS_DIR)/SourceCore.framework/Modules/module.modulemap\\"");\
			OTHER_SWIFT_FLAGS = ("-Xcc", "-fmodule-map-file=$(BUILT_PRODUCTS_DIR)/SourceCore.framework/Modules/module.modulemap");
' "$project"
fi

for module in Core Facade; do
    framework="$work/staging/$module.framework"
    mkdir -p "$framework/Modules" "$framework/Headers"
    cat > "$framework/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>$module</string>
<key>CFBundleIdentifier</key><string>com.example.$module</string>
<key>CFBundlePackageType</key><string>FMWK</string>
<key>CFBundleSupportedPlatforms</key><array><string>MacOSX</string></array>
</dict></plist>
PLIST
    printf 'int %s_identity(void) { return 1; }\n' "$module" > "$work/staging/$module.c"
    xcrun clang -arch "$(uname -m)" -mmacosx-version-min=14.0 -c "$work/staging/$module.c" -o "$work/staging/$module.o"
    xcrun libtool -static -o "$framework/$module" "$work/staging/$module.o"
done

core="$work/staging/Core.framework"
facade="$work/staging/Facade.framework"
core_headers="$core/PrivateHeaders/Includes/Core"
mkdir -p "$core_headers"
printf '#define CORE_VALUE 42\n' > "$core_headers/Value.h"
printf 'framework module Core {}\n' > "$core/Modules/module.modulemap"
cat > "$facade/Headers/Facade.h" <<'HEADER'
#include <Core/Value.h>
static inline int facade_value(void) { return CORE_VALUE; }
HEADER
printf 'framework module Facade { umbrella header "Facade.h" export * }\n' > "$facade/Modules/module.modulemap"
if [ "${CONTROL:-0}" = 1 ]; then
    mv "$core_headers/Value.h" "$core/Headers/Value.h"
fi

for module in Core Facade; do
    pgrep -lx xcodebuild || [ "$?" -eq 1 ]
    xcodebuild -create-xcframework -framework "$work/staging/$module.framework" -output "$work/vendor/$module.xcframework"
done
xcrun clang "$fixture/check.c" -o "$work/check"
