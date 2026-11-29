import argparse
from pathlib import Path
import subprocess
import tempfile
import zipfile


def main():
    parser = argparse.ArgumentParser(description="Build the pinned Bazel analysis bootstrap without starting a Bazel server")
    parser.add_argument("--install-base", type=Path, required=True)
    compiler = parser.add_mutually_exclusive_group(required=True)
    compiler.add_argument("--javac", type=Path)
    compiler.add_argument("--ecj", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if (args.install_base / "build-label.txt").read_text().strip() != "9.3.3":
        parser.error("the bridge requires the Bazel 9.3.3 distribution")
    sources = sorted((Path(__file__).parent / "src").glob("*.java"))
    with tempfile.TemporaryDirectory() as temporary:
        classes = Path(temporary) / "classes"
        if args.ecj:
            command = [str(args.install_base / "embedded_tools/jdk/bin/java"), "-jar", str(args.ecj), "-21"]
        else:
            command = [str(args.javac), "--release", "21"]
        subprocess.run([*command, "-proc:none", "-cp", str(args.install_base / "A-server.jar"),
                        "-d", str(classes), *(str(source) for source in sources)], check=True)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(args.output, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            for path in sorted(classes.rglob("*.class")):
                info = zipfile.ZipInfo(path.relative_to(classes).as_posix())
                info.compress_type = zipfile.ZIP_DEFLATED
                info.external_attr = 0o100644 << 16
                archive.writestr(info, path.read_bytes())


if __name__ == "__main__":
    main()
