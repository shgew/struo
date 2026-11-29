use std::{
    collections::BTreeSet,
    env, fs, io,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use starlark_syntax::syntax;

#[path = "src/modules/export_definitions.rs"]
mod export_definitions;

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/modules/export_definitions.rs");
    println!("cargo:rustc-check-cfg=cfg(struo_embedded_prelude_exports)");
    println!("cargo:rustc-cfg=struo_embedded_prelude_exports");

    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set for build scripts"),
    );
    let prelude = manifest_dir.join("prelude");
    let root = prelude.canonicalize()?;
    let mut visited = BTreeSet::new();
    emit_rerun_if_changed(&prelude, &root, &mut visited)?;
    write_export_index(&root)
}

fn write_export_index(root: &Path) -> io::Result<()> {
    let mut paths = fs::read_dir(root)?.collect::<io::Result<Vec<_>>>()?;
    paths.sort_by_key(fs::DirEntry::file_name);
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set for build scripts"));
    let mut output = BufWriter::new(fs::File::create(out_dir.join("prelude_exports.rs"))?);
    writeln!(output, "&[")?;
    for entry in paths {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("star"))
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let Ok(source) = fs::read_to_string(entry.path()) else {
            continue;
        };
        if let Ok(names) = export_definitions::definitions(name, &source) {
            let digest = blake3::hash(source.as_bytes());
            writeln!(
                output,
                "    ({name:?}, {:?}, &{:?}),",
                digest.as_bytes(),
                names.into_iter().collect::<Vec<_>>()
            )?;
        }
    }
    writeln!(output, "]")?;
    output.flush()
}

fn emit_rerun_if_changed(
    path: &Path,
    root: &Path,
    visited: &mut BTreeSet<PathBuf>,
) -> io::Result<()> {
    let link_metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let canonical = match path.canonicalize() {
        Ok(canonical) => canonical,
        Err(error)
            if link_metadata.file_type().is_symlink()
                || error.kind() == io::ErrorKind::NotFound =>
        {
            println!("cargo:rerun-if-changed={}", path.display());
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    if !canonical.starts_with(root) {
        return Ok(());
    }

    println!("cargo:rerun-if-changed={}", path.display());

    let metadata = fs::metadata(path)?;
    if !metadata.is_dir() {
        return Ok(());
    }

    if !visited.insert(canonical) {
        return Ok(());
    }

    let mut entries = fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(std::fs::DirEntry::path);
    for entry in entries {
        emit_rerun_if_changed(&entry.path(), root, visited)?;
    }

    Ok(())
}
