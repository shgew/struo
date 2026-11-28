#shellcheck shell=bash

Describe 'Kotlin JVM tests'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  java_test_result() {
    struo --quiet test Tests >/dev/null || return
    jq -r '[.summary.total, .summary.passed, .cases[0].id] | @tsv' \
      "$WORKSPACE/.struo/out/Tests/test/test_results.json" || return
    struo --quiet --format json test Tests | jq -er 'select(.target == "Tests") | .cache'
  }

  It 'runs a Java-only test source set against a Kotlin library'
    cat > "$WORKSPACE/struo.toml" <<'EOF'
[[target]]
name = "Library"
kind = "kotlin_jvm_library"
srcs = ["src/main/java/**/*.kt"]

[[target]]
name = "Tests"
kind = "kotlin_jvm_test"
srcs = ["src/test/java/**/*.java"]
deps = ["./Library"]
EOF
    mkdir -p "$WORKSPACE/src/main/java/example" "$WORKSPACE/src/test/java/example"
    cat > "$WORKSPACE/src/main/java/example/Adapter.kt" <<'EOF'
package example

class Adapter {
    fun encode(value: Int) = "number:$value"
}
EOF
    cat > "$WORKSPACE/src/test/java/example/AdapterTest.java" <<'EOF'
package example;

public class AdapterTest {
  public void testEncodesNumber() {
    if (!new Adapter().encode(42).equals("number:42")) {
      throw new AssertionError("wrong encoding");
    }
  }
}
EOF

    When call java_test_result
    The status should be success
    The stdout should equal "$(printf '1\t1\tTests::example.AdapterTest.testEncodesNumber\nhit')"
  End
End
