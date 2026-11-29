use super::*;

fn parse(source: &str) -> Result<String, String> {
    eval_prelude_source_to_repr(format!(
        "{}\n{}\nresult = _json_encode(_swiftpm_static_manifest({}))",
        include_str!("../../prelude/common.star"),
        include_str!("../../prelude/swift_package_static.star"),
        serde_json::to_string(source).unwrap(),
    ))
}

#[test]
fn captured_static_native_declarations_preserve_requirements() {
    let source = r#"// swift-tools-version:5.1
import PackageDescription
let package = Package(name: "Root", products: [.library(name: "Root", targets: ["Root"])], dependencies: [.package(url: "https://example.invalid/Library.git", from: "1.2.3"), .package(url: "https://example.invalid/Other", .exact("2.1.0"))], targets: [.target(name: "Root", dependencies: ["Library", "Other"])])
"#;
    let parsed: serde_json::Value = serde_json::from_str(&parse(source).unwrap()).unwrap();
    assert_eq!(
        parsed,
        serde_json::json!({
            "name": "Root", "products": [], "targets": [], "toolsVersion": {"_version": "5.1.0"},
            "dependencies": [
                {"sourceControl": [{"identity": "library", "location": {"remote": [{"urlString": "https://example.invalid/Library.git"}]}, "requirement": {"range": [{"lowerBound": "1.2.3", "upperBound": "2.0.0"}]}}]},
                {"sourceControl": [{"identity": "other", "location": {"remote": [{"urlString": "https://example.invalid/Other"}]}, "requirement": {"exact": ["2.1.0"]}}]}
            ]
        })
    );
}

#[test]
fn newer_static_declarations_retain_product_and_test_dependency_boundaries() {
    let source = r#"// swift-tools-version:6.4
import PackageDescription
let package = Package(name: "Library", products: [.library(name: "Library", targets: ["Core"])], dependencies: [.package(url: "https://example.invalid/used.git", from: "1.0.0"), .package(url: "https://example.invalid/tests.git", from: "2.0.0")], targets: [.target(name: "Core", dependencies: ["Helper"]), .target(name: "Helper", dependencies: ["used"]), .testTarget(name: "Tests", dependencies: ["Core", "tests"]), .target(name: "used")])
"#;
    let parsed: serde_json::Value = serde_json::from_str(&parse(source).unwrap()).unwrap();
    assert_eq!(
        parsed["products"][0]["targets"],
        serde_json::json!(["Core"])
    );
    assert_eq!(
        parsed["targets"][0]["dependencies"],
        serde_json::json!([{"byName":["Helper", null]}])
    );
    assert_eq!(
        parsed["targets"][1]["dependencies"],
        serde_json::json!([{"byName":["used", null]}])
    );
    assert_eq!(parsed["targets"][2]["type"], "test");
    let edges = eval_prelude_source_to_repr(format!(
        "{}\ninfo = _swiftpm_static_manifest({})\nresult = repr([[edge['identity'] for edge in _swiftpm_resolution_manifest_edges(info, root = root)] for root in [False, True]])",
        all_prelude_source(), serde_json::to_string(source).unwrap(),
    )).unwrap();
    assert_eq!(edges, r#"[["used"], ["tests", "used"]]"#);
    assert!(parse("// swift-tools-version:6.4\nimport PackageDescription\nlet package = Package(name: \"Ambiguous\", targets: [.target(name: \"ImplicitExecutable\")])").is_err());
}

#[test]
fn static_declarations_reject_executable_or_unproven_semantics() {
    for source in [
        "import Foundation\nlet package = Package(name: \"Root\")",
        "import PackageDescription\nlet version = \"1.0.0\"\nlet package = Package(name: \"Root\")",
        "import PackageDescription\nlet package = Package(name: String(contentsOfFile: \"/tmp/value\"))",
        "import PackageDescription\nlet package = Package(name: ProcessInfo.processInfo.environment[\"NAME\"])",
        "import PackageDescription\nlet package = Package(name: \"Root\", dependencies: [.package(path: \"../Library\")])",
        "import PackageDescription\nlet package = Package(name: \"Root\", dependencies: [.package(url: \"https://example.invalid/Lib\", from: version)])",
        "import PackageDescription\nlet package = Package(name: \"Root\"); package.dependencies = []",
        "import PackageDescription\nlet package = Package(name: \"Root\", targets: [.target(name: \"Root\", dependencies: [.product(name: \"Lib\", package: \"lib\", condition: .when(platforms: [.macOS]))])])",
        "import PackageDescription\nlet package = Package(name: \"Root\", traits: [.trait(name: \"Feature\")])",
        "import PackageDescription\nlet package = Package(name: \"Root\")\nEOF\nimport Foundation",
        "import PackageDescription\nlet package = .Package(name: \"Root\")",
        "import PackageDescription\nlet package = Package(name: \"Root\", products: [.library(name: \"Root\")])",
        "import PackageDescription\nlet package = Package(dependencies: [], name: \"Root\")",
        "import PackageDescription\nlet package = Package(name: \"Root\", dependencies: [.package(from: \"1.2.3\", url: \"https://example.invalid/Lib.git\")])",
        "import PackageDescription\nlet package = Package(name: \"Root\", dependencies: [.package(.exact(\"1.2.3\"), url: \"https://example.invalid/Lib.git\")])",
        "import PackageDescription\nlet package = Package(name: \"Root\", dependencies: [.\"package\"(url: \"https://example.invalid/Lib.git\", .\"exact\"(\"1.2.3\"))])",
        "import PackageDescription\nlet package = Package(name: \"Root\", dependencies: [.package(url: \"file:///tmp/Library.git/..\", from: \"1.2.3\")])",
        "import PackageDescription let package = Package(name: \"Root\")",
        "import PackageDescription\nlet package = Package(name: \"Root\", dependencies: [\"]\")",
        "import PackageDescription\nlet package = Package(name: \"Root\") // ignored\rpackage.dependencies = []",
        "import PackageDescription\nlet package = Package(name: \"Root\") // ignored\u{2028}package.dependencies = []",
    ] {
        assert!(
            parse(&format!("// swift-tools-version:5.1\n{source}")).is_err(),
            "accepted {source}"
        );
    }
    assert!(parse("// swift-tools-version:6.5\nimport PackageDescription\nlet package = Package(name: \"Root\")").is_err());
    assert!(parse(" // swift-tools-version:5.1\nimport PackageDescription\nlet package = Package(name: \"Root\")").is_err());
    assert!(parse("// swift-tools-version: 5.1\nimport PackageDescription\nlet package = Package(name: \"Root\")").is_err());
}
