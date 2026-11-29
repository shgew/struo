"""Native BTA contract probe. Run with mise exec -- python3 this_file --artifacts DIR.

DIR holds checksum-verified Maven JARs, downloaded when missing. All compiler
outputs are temporary and removed after the probe.
"""

import argparse
import ast
import hashlib
import os
import pathlib
import shutil
import subprocess
import tempfile
import urllib.request
import zipfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=pathlib.Path, required=True)
    args = parser.parse_args()
    prelude = pathlib.Path(__file__).parents[1] / "prelude/kotlin.star"
    tree = ast.parse(prelude.read_text())
    artifacts = ast.literal_eval(next(
        n.value for n in tree.body if isinstance(n, ast.Assign)
        and any(isinstance(t, ast.Name) and t.id == "_KOTLIN_JVM_BTA_ARTIFACTS" for t in n.targets)
    ))
    source = ast.literal_eval(next(
        n.body[0].value for n in tree.body if isinstance(n, ast.FunctionDef)
        and n.name == "_kotlin_jvm_incremental_source"
    ))
    args.artifacts.mkdir(parents=True, exist_ok=True)
    jars = []
    for group, name, version, digest in artifacts:
        jar = args.artifacts / f"{name}-{version}.jar"
        if not jar.exists():
            url = f"https://repo.maven.apache.org/maven2/{group}/{name}/{version}/{jar.name}"
            with urllib.request.urlopen(url, timeout=60) as response, jar.open("wb") as out:
                while block := response.read(65536):
                    out.write(block)
        with jar.open("rb") as inp:
            assert hashlib.file_digest(inp, "sha256").hexdigest() == digest, jar
        jars.append(jar.resolve())

    with tempfile.TemporaryDirectory(prefix="struo-kotlin-native-") as temporary:
        root = pathlib.Path(temporary)
        classpath = ":".join(map(str, jars))
        java = root / "StruoKotlinIncremental.java"
        java.write_text(source)
        helper = root / "helper"
        subprocess.run(["javac", "--release", "17", "-cp", classpath, "-d", str(helper), str(java)], check=True)
        keep = root / "Keep.kt"
        independent = root / "Independent.kt"
        removed = root / "Removed.kt"
        uses = root / "Uses.kt"
        reflection = root / "Reflection.kt"
        entry = root / "Entry.kt"
        keep.write_text("package probe\nclass Keep { fun answer(): Int = 1 }\n")
        independent.write_text('package probe\nclass Independent { fun text() = "unchanged" }\n')
        removed.write_text('package probe\nclass Removed\nfun removedFunction(): String = "remove"\n')
        uses.write_text("package probe\nclass Uses { fun dependency(): Int = dep.Dependency.VALUE }\n")
        reflection.write_text("package probe\nimport kotlin.reflect.full.memberProperties\nclass Reflection { fun members() = Keep::class.memberProperties.size }\n")
        entry.write_text('package probe\nfun main() { System.out.print("entrypoint-ok") }\n')
        dependency_java = root / "Dependency.java"
        dependency_jar = root / "dependency.jar"

        def build_dependency(value):
            dependency_java.write_text(f"package dep; public class Dependency {{ public static final int VALUE = {value}; }}")
            subprocess.run(["javac", "--release", "17", "-d", str(root / "dependency"), str(dependency_java)], check=True)
            subprocess.run(["jar", "--create", "--file", str(dependency_jar), "-C", str(root / "dependency"), "."], check=True)

        build_dependency(3)
        kotlin_home = pathlib.Path(shutil.which("kotlinc")).parents[1]
        implicit = [kotlin_home / "lib" / name for name in ["kotlin-stdlib.jar", "kotlin-script-runtime.jar", "kotlin-reflect.jar"]]
        assert all(path.is_file() for path in implicit)
        options = root / "options.txt"
        sources = root / "sources.txt"
        state = root / "state"

        def compile(name, target="17", cold=False, main_class=""):
            selected = root / "cold" if cold else state
            options.write_text("\n".join([
                "-jvm-target", target, "-module-name", "probe", "-classpath", ":".join(map(str, [dependency_jar] + implicit)),
                "-no-stdlib", "-no-reflect", "-Xdisable-default-scripting-plugin",
            ]) + "\n")
            sources.write_text("\n".join(str(p) for p in sorted(root.glob("*.kt"))) + "\n")
            result = subprocess.run([
                "java", "-Xmx512m", "-XX:TieredStopAtLevel=1", "-cp", str(helper) + ":" + classpath,
                "StruoKotlinIncremental", str(selected), classpath, str(options), str(sources), main_class,
            ], text=True, capture_output=True)
            if result.returncode:
                raise AssertionError(result.stdout + result.stderr)
            print(f"{name}:")
            for line in result.stderr.splitlines():
                if any(s in line for s in ["[KOTLIN] compile iteration", "Incremental compilation completed", "Non-incremental compilation", "Source changes"]):
                    print("  " + line)
            return result.stderr, selected / "result.jar"

        compile("initial")
        untouched = state / "classes/probe/Independent.class"
        initial_mtime = untouched.stat().st_mtime_ns
        keep.write_text("package probe\nclass Keep { fun answer(): Int = 2 }\n")
        log, jar = compile("body edit")
        assert "Incremental compilation completed" in log
        assert untouched.stat().st_mtime_ns == initial_mtime, "untouched source recompiled"
        assert "Keep.kt" in log
        assert not any("Independent.kt" in line for line in log.splitlines() if "[KOTLIN] compile iteration" in line)
        bytecode = subprocess.run(["javap", "-classpath", str(jar), "-c", "probe.Keep"], check=True, text=True, capture_output=True).stdout
        assert "iconst_2" in bytecode
        warm_bytes = jar.read_bytes()
        log, jar = compile("no-op")
        assert "Incremental compilation completed" in log
        assert jar.read_bytes() == warm_bytes
        assert untouched.stat().st_mtime_ns == initial_mtime
        removed.unlink()
        log, jar = compile("source removal")
        assert "Incremental compilation completed" in log
        assert not (state / "classes/probe/Removed.class").exists()
        with zipfile.ZipFile(jar) as archive:
            assert "probe/Removed.class" not in archive.namelist()
            assert "probe/RemovedKt.class" not in archive.namelist()
        removal_bytes = jar.read_bytes()
        _, cold_removal = compile("cold removal control", cold=True)
        assert cold_removal.read_bytes() == removal_bytes, "removal left stale Kotlin metadata"
        uses_class = state / "classes/probe/Uses.class"
        before_dependency = uses_class.stat().st_mtime_ns
        dependency_mtime = dependency_jar.stat().st_mtime_ns
        build_dependency(4)
        os.utime(dependency_jar, ns=(dependency_mtime, dependency_mtime))
        log, jar = compile("dependency content change")
        assert "Incremental compilation completed" in log
        assert uses_class.stat().st_mtime_ns != before_dependency
        bytecode = subprocess.run(["javap", "-classpath", str(jar), "-c", "probe.Uses"], check=True, text=True, capture_output=True).stdout
        assert "iconst_4" in bytecode
        assert untouched.stat().st_mtime_ns == initial_mtime
        _, jar = compile("target option change", target="11")
        with zipfile.ZipFile(jar) as archive:
            for name in archive.namelist():
                if name.endswith(".class"):
                    assert int.from_bytes(archive.read(name)[6:8], "big") == 55
        warm = jar.read_bytes()
        _, cold = compile("cold control", target="11", cold=True)
        assert cold.read_bytes() == warm, "warm and cold archive bytes differ"
        _, binary = compile("binary entrypoint manifest", target="11", main_class="probe.EntryKt")
        execution = subprocess.run(["java", "-jar", str(binary)], text=True, capture_output=True, check=True)
        assert execution.stdout == "entrypoint-ok"
        print("PASS: untouched class retained; edits/removal handled; dependencies/options invalidate; warm/cold JAR bytes identical")


if __name__ == "__main__":
    main()
