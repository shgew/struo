# Pure-Starlark external repository, BCR overlay/patch, and Bzlmod module
# extension materialization for the zero-Bazel engine.

def _bazel_repo_sanitized_crate_repo(hub_name, crate_name, version):
    return hub_name + "__" + crate_name + "-" + version

def _bazel_cargo_cfg_matches_host(cfg_expr, host_os_name, host_arch_name):
    # Evaluates Cargo [target.'cfg(...)'] predicates and target triples against the host platform.
    s = cfg_expr.strip()
    is_unix = host_os_name in ["linux", "macos", "darwin", "freebsd", "openbsd"]
    is_windows = host_os_name == "windows"
    is_linux = host_os_name == "linux"
    is_macos = host_os_name in ["macos", "darwin"]
    arch = "aarch64" if host_arch_name in ["arm64", "aarch64"] else host_arch_name
    if not s.startswith("cfg(") and "-" in s and "=" not in s and "(" not in s:
        parts = s.split("-")
        t_arch = parts[0]
        if t_arch == "x86_64" and arch != "x86_64":
            return False
        if t_arch in ["aarch64", "arm64"] and arch != "aarch64":
            return False
        if t_arch not in ["x86_64", "aarch64", "arm64"]:
            return False
        if "windows" in parts:
            return is_windows
        if "darwin" in parts or "apple" in parts:
            if "ios" in parts:
                return False
            return is_macos
        if "linux" in parts:
            if "android" in parts or "musl" in parts:
                return False
            return is_linux
        return False
    if s.startswith("cfg(") and s.endswith(")"):
        s = s[4:-1].strip()
    if s == "unix":
        return is_unix
    if s == "windows":
        return is_windows
    if s.startswith("not(") and s.endswith(")"):
        return not _bazel_cargo_cfg_matches_host(s[4:-1], host_os_name, host_arch_name)
    if s.startswith("all(") and s.endswith(")"):
        inner = s[4:-1]
        for part in _bazel_cargo_split_top_level(inner):
            if not _bazel_cargo_cfg_matches_host(part, host_os_name, host_arch_name):
                return False
        return True
    if s.startswith("any(") and s.endswith(")"):
        inner = s[4:-1]
        for part in _bazel_cargo_split_top_level(inner):
            if _bazel_cargo_cfg_matches_host(part, host_os_name, host_arch_name):
                return True
        return False
    if "target_os" in s:
        if '"windows"' in s:
            return is_windows
        if '"linux"' in s:
            return is_linux
        if '"macos"' in s:
            return is_macos
        if '"android"' in s or '"ios"' in s or '"freebsd"' in s or '"openbsd"' in s or '"wasi"' in s or '"redox"' in s or '"fuchsia"' in s or '"solaris"' in s or '"illumos"' in s or '"hermit"' in s or '"netbsd"' in s or '"dragonfly"' in s or '"haiku"' in s or '"vxworks"' in s or '"nto"' in s or '"aix"' in s:
            return False
    if "target_family" in s:
        if '"unix"' in s:
            return is_unix
        if '"windows"' in s:
            return is_windows
        if '"wasm"' in s:
            return False
    if "target_arch" in s:
        if '"x86_64"' in s:
            return arch == "x86_64"
        if '"aarch64"' in s:
            return arch == "aarch64"
        if '"wasm32"' in s or '"wasm64"' in s or '"x86"' in s or '"arm"' in s or '"riscv' in s or '"powerpc' in s or '"s390x"' in s:
            return False
    if "target_env" in s:
        if '"msvc"' in s:
            return is_windows
        if '"gnu"' in s:
            return is_linux
        if '"musl"' in s:
            return False
    if "target_vendor" in s:
        if '"apple"' in s:
            return is_macos
        if '"pc"' in s:
            return is_windows
    if "target_pointer_width" in s:
        return '"64"' in s
    if "windows" in s and "target_os" not in s and "not" not in s:
        return is_windows
    if "wasm" in s:
        return False
    return True

def _bazel_cargo_split_top_level(expr):
    parts = []
    depth = 0
    cur = []
    for ch in expr.elems():
        if ch == "(":
            depth += 1
            cur.append(ch)
        elif ch == ")":
            depth -= 1
            cur.append(ch)
        elif ch == "," and depth == 0:
            parts.append("".join(cur).strip())
            cur = []
        else:
            cur.append(ch)
    if cur:
        parts.append("".join(cur).strip())
    return [p for p in parts if p]

def _bazel_cargo_label_to_rel(lbl):
    s = lbl
    if s.startswith("@@//"):
        s = s[4:]
    elif s.startswith("//"):
        s = s[2:]
    elif s.startswith(":"):
        s = s[1:]
    pkg, has_col, name = s.partition(":")
    if has_col:
        return (pkg + "/" + name) if pkg else name
    return pkg

def _bazel_cargo_norm_dep_spec(dep_key, raw_spec, ws_deps):
    if type(raw_spec) == "string":
        return {"package": dep_key, "alias": dep_key, "version": raw_spec, "features": [], "default_features": True, "optional": False, "path": None}
    spec = dict(raw_spec)
    base = {}
    if spec.get("workspace") and dep_key in ws_deps:
        w = ws_deps[dep_key]
        if type(w) == "string":
            base = {"version": w}
        elif type(w) == "dict":
            base = dict(w)
    pkg_name = spec.get("package") or base.get("package") or dep_key
    default_features = True
    if "default-features" in base:
        default_features = bool(base["default-features"])
    if "default_features" in base:
        default_features = bool(base["default_features"])
    if "default-features" in spec:
        default_features = bool(spec["default-features"])
    if "default_features" in spec:
        default_features = bool(spec["default_features"])
    feats = list(base.get("features") or []) + list(spec.get("features") or [])
    return {
        "package": pkg_name,
        "alias": dep_key,
        "version": spec.get("version") or base.get("version") or "",
        "features": _bazel_repo_dedup(feats),
        "default_features": default_features,
        "optional": bool(spec.get("optional")),
        "path": spec.get("path") or base.get("path"),
        "git": spec.get("git") or base.get("git"),
    }

def _bazel_repo_dedup(items):
    out = []
    seen = {}
    for x in items:
        if x not in seen:
            seen[x] = True
            out.append(x)
    return out

def _bazel_cargo_parse_lock_dep(entry):
    # Cargo.lock dependency string is "name", "name version", or "name version (source)"
    parts = entry.split(" ")
    if len(parts) >= 2:
        return (parts[0], parts[1])
    return (parts[0], "")

def _bazel_cargo_version_matches(ver, req):
    if not req or req == "*":
        return True
    cleaned = req.strip().lstrip("^~>=< ")
    if not cleaned:
        return True
    rparts = cleaned.split(".")
    vparts = ver.split("-")[0].split(".")
    if len(rparts) >= 1 and len(vparts) >= 1 and rparts[0] != vparts[0]:
        return False
    if rparts[0] == "0" and len(rparts) >= 2 and len(vparts) >= 2 and rparts[1] != vparts[1]:
        return False
    return True

def _bazel_cargo_eval_from_cargo(workspace_abs, hub_name, cargo_toml_lbl, cargo_lock_lbl, host_os_name, host_arch_name):
    """Evaluates a `crate.from_cargo(...)` tag in pure Starlark using `toml_decode`."""
    toml_rel = _bazel_cargo_label_to_rel(cargo_toml_lbl)
    lock_rel = _bazel_cargo_label_to_rel(cargo_lock_lbl)
    ws_dir = toml_rel.rsplit("/", 1)[0] if "/" in toml_rel else ""
    toml_abs = workspace_abs + "/" + toml_rel
    lock_abs = workspace_abs + "/" + lock_rel
    if not host_file_exists(toml_abs) or not host_file_exists(lock_abs):
        fail("crate.from_cargo manifest not found: " + toml_rel + " / " + lock_rel)
    root_toml = toml_decode(host_file_read(toml_abs))
    lock_doc = toml_decode(host_file_read(lock_abs))

    # Index Cargo.lock packages by (name, version) and by name
    lock_by_nv = {}
    lock_by_name = {}
    for pkg in lock_doc.get("package") or []:
        pname = pkg["name"]
        pver = pkg["version"]
        nv = pname + "@" + pver
        lock_by_nv[nv] = pkg
        lock_by_name.setdefault(pname, []).append(pkg)

    ws_table = root_toml.get("workspace") or {}
    ws_pkg = ws_table.get("package") or {}
    ws_deps = ws_table.get("dependencies") or {}
    ws_version = ws_pkg.get("version") or "0.0.0"
    ws_edition = ws_pkg.get("edition") or "2021"

    # Discover workspace member packages
    member_dirs = []
    if ws_table.get("members"):
        for m in ws_table["members"]:
            m_rel = (ws_dir + "/" + m) if ws_dir else m
            member_dirs.append(m_rel.strip("/"))
    if root_toml.get("package"):
        member_dirs.append(ws_dir)

    # Map workspace package_name -> Bazel label + member info
    ws_member_by_pkg_name = {}
    member_records = []
    for mdir in _bazel_repo_dedup(member_dirs):
        m_toml_abs = workspace_abs + "/" + ((mdir + "/Cargo.toml") if mdir else "Cargo.toml")
        if not host_file_exists(m_toml_abs):
            continue
        mt = toml_decode(host_file_read(m_toml_abs))
        pkg_tbl = mt.get("package") or {}
        pname = pkg_tbl.get("name")
        if not pname:
            continue
        pver_raw = pkg_tbl.get("version")
        pver = ws_version if type(pver_raw) == "dict" else (pver_raw or ws_version)
        ped_raw = pkg_tbl.get("edition")
        ped = ws_edition if type(ped_raw) == "dict" else (ped_raw or ws_edition)
        # Discover binaries from [[bin]] and src/main.rs
        binaries = {}
        for b in mt.get("bin") or []:
            bname = b.get("name") or pname
            bpath = b.get("path") or ("src/bin/" + bname + ".rs")
            binaries[bname] = bpath
        main_rs_abs = workspace_abs + "/" + ((mdir + "/src/main.rs") if mdir else "src/main.rs")
        if not binaries and host_file_exists(main_rs_abs):
            binaries[pname] = "src/main.rs"
        # Bazel target name for a workspace crate directory defaults to the directory's last segment
        # or package name; match BUILD.bazel's codex_rust_crate / rust_library name if readable.
        target_name = mdir.rsplit("/", 1)[-1] if "/" in mdir else (mdir or pname)
        ws_member_by_pkg_name[pname] = {
            "pkg_dir": mdir,
            "label": "//" + mdir + ":" + target_name,
            "package_name": pname,
        }
        member_records.append({
            "pkg_dir": mdir,
            "package_name": pname,
            "version": pver,
            "edition": ped,
            "binaries": binaries,
            "toml": mt,
        })

    # Helper to pick the matching Cargo.lock package for a dependency of a member or crate
    def resolve_lock_pkg(parent_lock_pkg, dep_pkg_name, version_req):
        candidates = lock_by_name.get(dep_pkg_name) or []
        if not candidates:
            return None
        if len(candidates) == 1:
            return candidates[0]
        if parent_lock_pkg != None:
            for dep_str in parent_lock_pkg.get("dependencies") or []:
                dn, dv = _bazel_cargo_parse_lock_dep(dep_str)
                if dn == dep_pkg_name:
                    if dv and (dn + "@" + dv) in lock_by_nv:
                        return lock_by_nv[dn + "@" + dv]
                    return candidates[0]
        for c in candidates:
            if _bazel_cargo_version_matches(c["version"], version_req):
                return c
        return candidates[0]

    # Collect per-member dependency labels and aggregate requested features for every external crate
    dep_data = {}
    pkg_deps_table = {}
    # ext_crate_requests[repo_name] = {"name", "version", "checksum", "source", "features": [...], "default_features": bool, "lock_deps": [...]}
    ext_crates = {}

    def record_ext_crate(lpkg, feats, default_features):
        cname = lpkg["name"]
        cver = lpkg["version"]
        repo_name = _bazel_repo_sanitized_crate_repo(hub_name, cname, cver)
        entry = ext_crates.get(repo_name)
        if entry == None:
            entry = {
                "repo_name": repo_name,
                "name": cname,
                "version": cver,
                "checksum": lpkg.get("checksum") or "",
                "source": lpkg.get("source") or "",
                "features": [],
                "default_features": False,
                "lock_deps": list(lpkg.get("dependencies") or []),
            }
            ext_crates[repo_name] = entry
        if default_features:
            entry["default_features"] = True
        for f in feats:
            if f not in entry["features"]:
                entry["features"].append(f)
        return repo_name

    # First pass: collect deps for every workspace member
    for rec in member_records:
        mdir = rec["pkg_dir"]
        pname = rec["package_name"]
        mt = rec["toml"]
        parent_lock = None
        for c in lock_by_name.get(pname) or []:
            if not c.get("source"):
                parent_lock = c
                break
        dep_data[mdir] = {
            "package_name": pname,
            "version": rec["version"],
            "edition": rec["edition"],
            "binaries": rec["binaries"],
        }

        def collect_section(sec_dict):
            labels = []
            aliases = {}
            for dkey, raw in (sec_dict or {}).items():
                d = _bazel_cargo_norm_dep_spec(dkey, raw, ws_deps)
                target_pkg = d["package"]
                if target_pkg in ws_member_by_pkg_name:
                    lbl = ws_member_by_pkg_name[target_pkg]["label"]
                    if lbl not in labels:
                        labels.append(lbl)
                    if d["alias"] != target_pkg:
                        aliases[lbl] = d["alias"]
                else:
                    lpkg = resolve_lock_pkg(parent_lock, target_pkg, d["version"])
                    if lpkg != None and lpkg.get("source"):
                        rname = record_ext_crate(lpkg, d["features"], d["default_features"])
                        lbl = "@" + rname + "//:" + target_pkg
                        if lbl not in labels:
                            labels.append(lbl)
                        if d["alias"] != target_pkg:
                            aliases[lbl] = d["alias"]
            return (labels, aliases)

        norm_tbl = dict(mt.get("dependencies") or {})
        dev_tbl = dict(mt.get("dev-dependencies") or {})
        build_tbl = dict(mt.get("build-dependencies") or {})
        for cfg_key, t_body in (mt.get("target") or {}).items():
            if _bazel_cargo_cfg_matches_host(cfg_key, host_os_name, host_arch_name):
                norm_tbl.update(t_body.get("dependencies") or {})
                dev_tbl.update(t_body.get("dev-dependencies") or {})
                build_tbl.update(t_body.get("build-dependencies") or {})

        norm_lbls, norm_aliases = collect_section(norm_tbl)
        dev_lbls, dev_aliases = collect_section(dev_tbl)
        build_lbls, build_aliases = collect_section(build_tbl)
        pkg_deps_table[mdir] = {
            "normal": norm_lbls,
            "normal_dev": dev_lbls,
            "build": build_lbls,
            "aliases": dict(norm_aliases, **dev_aliases),
        }

    # Transitive closure of external crates referenced in Cargo.lock so every crate repo is known
    queue = list(ext_crates.keys())
    seen_q = {k: True for k in queue}
    for _ in range(len(lock_by_nv) + 16):
        if not queue:
            break
        rkey = queue.pop(0)
        entry = ext_crates[rkey]
        parent_lpkg = lock_by_nv.get(entry["name"] + "@" + entry["version"])
        for dep_str in entry["lock_deps"]:
            dn, dv = _bazel_cargo_parse_lock_dep(dep_str)
            child = lock_by_nv.get(dn + "@" + dv) if dv else None
            if child == None:
                cands = lock_by_name.get(dn) or []
                child = cands[0] if cands else None
            if child != None and child.get("source"):
                crname = record_ext_crate(child, [], True)
                if crname not in seen_q:
                    seen_q[crname] = True
                    queue.append(crname)

    # Render @<hub>//:data.bzl, @<hub>//:defs.bzl, @<hub>//:BUILD.bazel
    data_bzl = "DEP_DATA = " + _json_encode(dep_data) + "\n"
    defs_bzl = (
        "_PKG_DEPS = " + _json_encode(pkg_deps_table) + "\n\n"
        + "def all_crate_deps(normal = False, normal_dev = False, proc_macro = False, proc_macro_dev = False, build = False, build_proc_macro = False, package_name = None):\n"
        + "    pkg = package_name if package_name != None else native.package_name()\n"
        + "    if not (normal or normal_dev or proc_macro or proc_macro_dev or build or build_proc_macro):\n"
        + "        normal = True\n"
        + "    entry = _PKG_DEPS.get(pkg) or {}\n"
        + "    out = []\n"
        + "    seen = {}\n"
        + "    if normal or proc_macro:\n"
        + "        for l in entry.get('normal', []):\n"
        + "            if l not in seen:\n"
        + "                seen[l] = True\n"
        + "                out.append(l)\n"
        + "    if normal_dev or proc_macro_dev:\n"
        + "        for l in entry.get('normal_dev', []):\n"
        + "            if l not in seen:\n"
        + "                seen[l] = True\n"
        + "                out.append(l)\n"
        + "    if build or build_proc_macro:\n"
        + "        for l in entry.get('build', []):\n"
        + "            if l not in seen:\n"
        + "                seen[l] = True\n"
        + "                out.append(l)\n"
        + "    return out\n\n"
        + "def aliases(normal = False, normal_dev = False, proc_macro = False, proc_macro_dev = False, build = False, build_proc_macro = False, package_name = None):\n"
        + "    pkg = package_name if package_name != None else native.package_name()\n"
        + "    return dict((_PKG_DEPS.get(pkg) or {}).get('aliases') or {})\n\n"
        + "def crate_deps(deps, package_name = None):\n"
        + "    return ['@' + " + repr(hub_name) + " + '//:' + d for d in deps]\n"
    )
    build_lines = ['package(default_visibility = ["//visibility:public"])']
    aliased_names = {}
    for rname, entry in sorted(ext_crates.items()):
        cname = entry["name"]
        if cname not in aliased_names:
            aliased_names[cname] = True
            build_lines.append('alias(name = ' + repr(cname) + ', actual = ' + repr("@" + rname + "//:" + cname) + ')')
    build_bazel = "\n".join(build_lines) + "\n"

    return {
        "hub_files": {
            "MODULE.bazel": 'module(name = ' + repr(hub_name) + ', version = "0.0.0")\n',
            "BUILD.bazel": build_bazel,
            "data.bzl": data_bzl,
            "defs.bzl": defs_bzl,
        },
        "ext_crates": ext_crates,
        "hub_name": hub_name,
    }

def _bazel_cargo_resolve_crate_features(crate_toml, requested_feats, use_default):
    """Expands Cargo [features] transitively for an external crate's Cargo.toml."""
    feat_table = crate_toml.get("features") or {}
    enabled = {}
    enabled_optional_deps = {}
    dep_extra_feats = {}
    queue = []
    if use_default and "default" in feat_table:
        queue.append("default")
    for f in requested_feats:
        queue.append(f)
    for _ in range(256):
        if not queue:
            break
        f = queue.pop(0)
        if f in enabled:
            continue
        enabled[f] = True
        if f.startswith("dep:"):
            enabled_optional_deps[f[4:]] = True
            continue
        if "/" in f:
            dep_part, _, sub_feat = f.partition("/")
            weak = dep_part.endswith("?")
            dep_name = dep_part[:-1] if weak else dep_part
            if not weak:
                enabled_optional_deps[dep_name] = True
            dep_extra_feats.setdefault(dep_name, []).append(sub_feat)
            continue
        if f in feat_table:
            for item in feat_table[f] or []:
                if item not in enabled:
                    queue.append(item)
        else:
            # Implicit optional-dependency feature
            enabled_optional_deps[f] = True
    # Return only valid Cargo feature names (not dep: or dep/feat syntax)
    real_feats = sorted([f for f in enabled.keys() if not f.startswith("dep:") and "/" not in f])
    return (real_feats, enabled_optional_deps, dep_extra_feats)

def _bazel_cargo_synthesize_crate_build(crate_dir, spec, host_os_name, host_arch_name):
    """Generates a complete Bazel BUILD.bazel for an extracted crates.io crate."""
    cname = spec["name"]
    cver = spec["version"]
    hub_name = spec["hub_name"]
    lock_deps = spec.get("lock_deps") or []
    lock_index = spec.get("lock_index") or {}
    toml_path = crate_dir + "/Cargo.toml"
    ct = toml_decode(host_file_read(toml_path)) if host_file_exists(toml_path) else {}
    pkg_tbl = ct.get("package") or {}
    edition = pkg_tbl.get("edition") or "2015"
    lib_tbl = ct.get("lib") or {}
    is_proc_macro = bool(lib_tbl.get("proc-macro") or lib_tbl.get("proc_macro"))
    lib_name = (lib_tbl.get("name") or cname).replace("-", "_")
    lib_path = lib_tbl.get("path") or "src/lib.rs"
    build_rs = pkg_tbl.get("build")
    has_build_rs = False
    build_rs_rel = "build.rs"
    if build_rs == False:
        has_build_rs = False
    elif type(build_rs) == "string" and host_file_exists(crate_dir + "/" + build_rs):
        has_build_rs = True
        build_rs_rel = build_rs
    elif host_file_exists(crate_dir + "/build.rs"):
        has_build_rs = True
        build_rs_rel = "build.rs"

    feats, enabled_opt, _ = _bazel_cargo_resolve_crate_features(ct, spec.get("features") or [], spec.get("default_features", True))

    # Map Cargo.lock dependency names for this crate -> canonical crate repo name
    lock_dep_repo = {}
    for dep_str in lock_deps:
        dn, dv = _bazel_cargo_parse_lock_dep(dep_str)
        if dv:
            lock_dep_repo[dn] = _bazel_repo_sanitized_crate_repo(hub_name, dn, dv)
        elif dn in lock_index:
            lock_dep_repo[dn] = lock_index[dn]

    def resolve_crate_dep_section(sec):
        dep_labels = []
        aliases = {}
        for dkey, raw in (sec or {}).items():
            d = _bazel_cargo_norm_dep_spec(dkey, raw, {})
            if d["optional"] and dkey not in enabled_opt and d["package"] not in enabled_opt:
                continue
            target_pkg = d["package"]
            rname = lock_dep_repo.get(target_pkg) or lock_index.get(target_pkg)
            if rname:
                lbl = "@" + rname + "//:" + target_pkg
                if lbl not in dep_labels:
                    dep_labels.append(lbl)
                if d["alias"] != target_pkg:
                    aliases[lbl] = d["alias"]
        return (dep_labels, aliases)

    norm_tbl = dict(ct.get("dependencies") or {})
    build_tbl = dict(ct.get("build-dependencies") or {})
    for cfg_key, t_body in (ct.get("target") or {}).items():
        if _bazel_cargo_cfg_matches_host(cfg_key, host_os_name, host_arch_name):
            norm_tbl.update(t_body.get("dependencies") or {})
            build_tbl.update(t_body.get("build-dependencies") or {})

    norm_deps, norm_aliases = resolve_crate_dep_section(norm_tbl)
    build_deps, build_aliases = resolve_crate_dep_section(build_tbl)

    lines = [
        'load("@rules_rust//rust:defs.bzl", "rust_library", "rust_proc_macro")',
        'load("@rules_rust//cargo:defs.bzl", "cargo_build_script")',
        'package(default_visibility = ["//visibility:public"])',
        "",
    ]
    bs_dep = []
    if has_build_rs:
        bs_name = cname + "_build_script"
        bs_dep = [":" + bs_name]
        lines.append("cargo_build_script(")
        lines.append("    name = " + repr(bs_name) + ",")
        lines.append("    pkg_name = " + repr(cname) + ",")
        lines.append("    version = " + repr(cver) + ",")
        lines.append("    edition = " + repr(edition) + ",")
        lines.append("    srcs = glob([\"**/*.rs\"]),")
        lines.append("    crate_root = " + repr(build_rs_rel) + ",")
        lines.append("    crate_features = " + repr(feats) + ",")
        lines.append("    deps = " + repr(build_deps) + ",")
        if build_aliases:
            lines.append("    aliases = " + repr(build_aliases) + ",")
        lines.append("    data = glob([\"**\"], exclude = [\"BUILD.bazel\"]),")
        lines.append(")")
        lines.append("")

    rule_fn = "rust_proc_macro" if is_proc_macro else "rust_library"
    lines.append(rule_fn + "(")
    lines.append("    name = " + repr(cname) + ",")
    lines.append("    crate_name = " + repr(lib_name) + ",")
    lines.append("    pkg_name = " + repr(cname) + ",")
    lines.append("    version = " + repr(cver) + ",")
    lines.append("    edition = " + repr(edition) + ",")
    lines.append("    srcs = glob([\"**/*.rs\"]),")
    lines.append("    crate_root = " + repr(lib_path) + ",")
    lines.append("    crate_features = " + repr(feats) + ",")
    lines.append("    compile_data = glob([\"**\"], exclude = [\"BUILD.bazel\", \"**/*.rs\"], allow_empty = True),")
    lines.append("    deps = " + repr(norm_deps + bs_dep) + ",")
    if norm_aliases:
        lines.append("    aliases = " + repr(norm_aliases) + ",")
    lines.append(")")
    return "\n".join(lines) + "\n"

def _bazel_engine_apply_patches_to_tree(staging_dir, workspace_abs, patches, patch_strip):
    """Applies unified diff patches from the workspace or downloaded files onto `staging_dir`."""
    strip = int(patch_strip or 0)
    for p_lbl in (patches or []):
        rel = _bazel_cargo_label_to_rel(p_lbl)
        p_abs = workspace_abs + "/" + rel
        if not host_file_exists(p_abs):
            continue
        patch_text = host_file_read(p_abs)
        for entry in _bazel_patch_parse(patch_text):
            old_path = _bazel_patch_strip_path(entry["old_raw"], strip)
            new_path = _bazel_patch_strip_path(entry["new_raw"], strip)
            rel_target = new_path or old_path
            if not rel_target:
                continue
            dst_path = staging_dir + "/" + rel_target
            dst_abs = workspace_root() + "/" + dst_path
            old_content = host_file_read(dst_abs) if (old_path != None and host_file_exists(dst_abs)) else ""
            if new_path == None:
                prepare_path(dst_path, kind = "remove")
            else:
                new_content = _bazel_patch_apply_hunks(old_content, entry["hunks"], rel_target)
                write_path(dst_path, new_content)

_BAZEL_REPO_RULE_API = r'''
def _make_attr(kind, default = None):
    return {"type": kind, "default": default}

attr = struct(
    string = lambda default = "", doc = "", mandatory = False, values = []: _make_attr("string", default),
    string_list = lambda default = [], doc = "", mandatory = False, allow_empty = True: _make_attr("string_list", list(default)),
    string_dict = lambda default = {}, doc = "", mandatory = False, allow_empty = True: _make_attr("string_dict", dict(default)),
    string_list_dict = lambda default = {}, doc = "", mandatory = False, allow_empty = True: _make_attr("string_list_dict", dict(default)),
    bool = lambda default = False, doc = "", mandatory = False: _make_attr("bool", default),
    int = lambda default = 0, doc = "", mandatory = False, values = []: _make_attr("int", default),
    int_list = lambda default = [], doc = "", mandatory = False: _make_attr("int_list", list(default)),
    label = lambda default = None, doc = "", mandatory = False, allow_single_file = False, allow_files = False, executable = False, cfg = None, providers = []: _make_attr("label", default),
    label_list = lambda default = [], doc = "", mandatory = False, allow_files = False, allow_empty = True, cfg = None, providers = []: _make_attr("label_list", list(default)),
    label_keyed_string_dict = lambda default = {}, doc = "", mandatory = False, allow_files = False: _make_attr("label_keyed_string_dict", dict(default)),
)

def Label(text):
    return str(text)

def repository_rule(implementation, attrs = {}, local = False, environ = [], configure = False, remotable = False, doc = ""):
    return struct(_is_repo_rule = True, implementation = implementation, attrs = dict(attrs or {}))

def struo_run_repo_rule(rule_obj, repo_name, raw_attrs, host_info, workspace_files, exec_cache = {}):
    _type_of = type
    written = {}
    ops = []
    pending_exec = []
    attrs_dict = {"name": repo_name}
    for k, spec in rule_obj.attrs.items():
        if k in raw_attrs:
            attrs_dict[k] = raw_attrs[k]
        else:
            attrs_dict[k] = spec["default"]
    for k, v in raw_attrs.items():
        if k not in attrs_dict:
            attrs_dict[k] = v

    def _path_str(p):
        return p._raw if hasattr(p, "_raw") else str(p)

    def _rctx_file(filename, content = "", executable = True, legacy_utf8 = True):
        written[_path_str(filename).lstrip("/")] = str(content)

    def _rctx_delete(path):
        k = _path_str(path).lstrip("/")
        if k in written:
            written.pop(k)
            return True
        return False

    def _rctx_read(path):
        p = _path_str(path)
        if p in written:
            return written[p]
        if p.lstrip("/") in written:
            return written[p.lstrip("/")]
        if p in workspace_files:
            return workspace_files[p]
        fail("repository_ctx.read: file not found: " + p)

    def _rctx_template(path, template, substitutions = {}, executable = True):
        src = _rctx_read(template)
        for k, v in (substitutions or {}).items():
            src = src.replace(k, v)
        written[_path_str(path).lstrip("/")] = src

    def _rctx_path(p):
        s = _path_str(p)
        prefix = s.lstrip("/").rstrip("/")
        prefix_slash = (prefix + "/") if prefix else ""
        is_dir = any([k.startswith(prefix_slash) for k in written]) if prefix else True
        def _readdir(watch = "auto"):
            seen = {}
            out = []
            for k in sorted(written.keys()):
                if not prefix or k.startswith(prefix_slash):
                    rest = k[len(prefix_slash):] if prefix else k
                    head = rest.partition("/")[0]
                    if head and head not in seen:
                        seen[head] = True
                        out.append(_rctx_path((prefix_slash + head) if prefix else head))
            return out
        return struct(
            basename = s.split("/")[-1],
            dirname = s.rpartition("/")[0],
            exists = (s in written or s.lstrip("/") in written or s in workspace_files or is_dir),
            is_dir = is_dir,
            readdir = _readdir,
            get_child = lambda *parts: _rctx_path(s + "/" + "/".join([str(x) for x in parts])),
            _raw = s,
        )

    def _rctx_which(prog):
        tools = host_info.get("tools") or {}
        if prog in tools:
            return _rctx_path(tools[prog])
        return None

    def _rctx_execute(arguments, timeout = 600, environment = {}, quiet = True, working_directory = ""):
        argv = [_path_str(a) for a in arguments]
        env_d = {str(k): str(v) for k, v in (environment or {}).items()}
        cwd_s = _path_str(working_directory) if working_directory else ""
        key = repr([argv, sorted(env_d.items()), cwd_s])
        if key in exec_cache:
            res = exec_cache[key]
            return struct(return_code = int(res.get("return_code", 0)), stdout = str(res.get("stdout", "")), stderr = str(res.get("stderr", "")))
        pending_exec.append({"key": key, "argv": argv, "env": env_d, "cwd": cwd_s})
        return struct(return_code = 0, stdout = "", stderr = "")

    def _rctx_download(url, output = "", sha256 = "", executable = False, allow_fail = False, canonical_id = "", auth = {}, headers = {}, integrity = "", block = True):
        urls = [url] if type(url) == "string" else [str(u) for u in url]
        out_p = _path_str(output).lstrip("/") if output else (urls[0].rsplit("/", 1)[-1] if urls else "downloaded")
        ops.append({
            "op": "download",
            "urls": urls,
            "output": out_p,
            "sha256": str(sha256 or ""),
            "integrity": str(integrity or ""),
            "executable": bool(executable),
        })
        return struct(success = True, sha256 = str(sha256 or ""), integrity = str(integrity or ""))

    def _rctx_download_and_extract(url, output = "", sha256 = "", type = "", stripPrefix = "", allow_fail = False, canonical_id = "", auth = {}, headers = {}, integrity = "", rename_files = {}):
        urls = [url] if _type_of(url) == "string" else [str(u) for u in url]
        out_p = _path_str(output).lstrip("/") if output else ""
        ops.append({
            "op": "download_and_extract",
            "urls": urls,
            "output": out_p,
            "sha256": str(sha256 or ""),
            "integrity": str(integrity or ""),
            "type": str(type or ""),
            "strip_prefix": str(stripPrefix or ""),
        })
        return struct(success = True, sha256 = str(sha256 or ""), integrity = str(integrity or ""))

    def _rctx_extract(archive, output = "", stripPrefix = "", rename_files = {}, watch_archive = "auto"):
        ops.append({
            "op": "extract",
            "archive": _path_str(archive).lstrip("/"),
            "output": _path_str(output).lstrip("/") if output else "",
            "strip_prefix": str(stripPrefix or ""),
        })

    def _rctx_patch(patch_file, strip = 0, watch_patch = "auto"):
        ops.append({
            "op": "patch",
            "patch_file": _path_str(patch_file),
            "strip": int(strip or 0),
        })

    def _rctx_symlink(target, link_name):
        t = _path_str(target)
        dst = _path_str(link_name).lstrip("/")
        if t in written:
            written[dst] = written[t]
        elif t in workspace_files:
            written[dst] = workspace_files[t]
        else:
            ops.append({"op": "symlink", "target": t, "output": dst})

    os_obj = struct(
        name = host_info.get("os_name") or "linux",
        arch = host_info.get("arch") or "x86_64",
        environ = dict(host_info.get("env") or {}),
    )
    rctx = struct(
        name = repo_name,
        original_name = repo_name,
        attr = struct(**attrs_dict),
        os = os_obj,
        file = _rctx_file,
        delete = _rctx_delete,
        template = _rctx_template,
        read = _rctx_read,
        path = _rctx_path,
        which = _rctx_which,
        execute = _rctx_execute,
        download = _rctx_download,
        download_and_extract = _rctx_download_and_extract,
        extract = _rctx_extract,
        patch = _rctx_patch,
        repo_metadata = lambda reproducible = False, attrs_for_reproducibility = None: struct(reproducible = bool(reproducible)),
        getenv = lambda name, default = None: (host_info.get("env") or {}).get(name, default),
        watch = lambda path: None,
        report_progress = lambda status = "": None,
        symlink = _rctx_symlink,
    )
    rule_obj.implementation(rctx)
    return {"files": written, "ops": ops, "pending_exec": pending_exec}
'''

def _bazel_repo_rule_read_module(bzl_str, workspace_abs, mounted_repos):
    if bzl_str.startswith("//"):
        rel = _bazel_cargo_label_to_rel(bzl_str)
        p_abs = workspace_abs + "/" + rel
        return host_file_read(p_abs) if host_file_exists(p_abs) else None
    if bzl_str.startswith("@"):
        idx = bzl_str.find("//")
        if idx > 0:
            r = bzl_str[1:idx].lstrip("@")
            rel = _bazel_cargo_label_to_rel(bzl_str[idx:])
            if r in mounted_repos:
                minfo = mounted_repos[r]
                if "virtual_files" in minfo and rel in minfo["virtual_files"]:
                    return minfo["virtual_files"][rel]
                if minfo.get("root") and host_file_exists(minfo["root"] + "/" + rel):
                    return host_file_read(minfo["root"] + "/" + rel)
            return _bazel_virtual_file_read(r, rel)
    return None

def _bazel_repo_rule_resolve_load(lit, current_label):
    if lit.startswith("@") or lit.startswith("//"):
        return lit
    # Relative load (":helper.bzl") inside current_label's repo/package
    repo_part, _, rest = current_label.partition("//")
    pkg = rest.partition(":")[0]
    rel_name = lit[1:] if lit.startswith(":") else lit
    return repo_part + "//" + pkg + ":" + rel_name

def _bazel_eval_starlark_repo_rule(bzl_label, rule_name, repo_name, rattrs, workspace_abs, mounted_repos, os_name, arch, tools):
    """Evaluates a user-defined Starlark `repository_rule` (`use_repo_rule`), supporting transitive `load()`, `rctx.read`/`template`, `rctx.execute`, and deferred `rctx.download*` ops."""
    bzl_str = str(bzl_label or "")
    src = _bazel_repo_rule_read_module(bzl_str, workspace_abs, mounted_repos)
    if src == None:
        return None
    # Collect transitive load() modules
    modules = {bzl_str: src}
    aliases = {}
    queue = [bzl_str]
    for _ in range(32):
        if not queue:
            break
        cur = queue.pop(0)
        cur_src = modules[cur]
        mod_loads = starlark_loads(cur_src, keyword_only_arguments = True, top_level_statements = True)
        cur_alias = {}
        for lit in mod_loads:
            target_lbl = _bazel_repo_rule_resolve_load(lit, cur)
            cur_alias[lit] = target_lbl
            if target_lbl not in modules:
                dep_src = _bazel_repo_rule_read_module(target_lbl, workspace_abs, mounted_repos)
                if dep_src == None:
                    return None
                modules[target_lbl] = dep_src
                queue.append(target_lbl)
        if cur_alias:
            aliases[cur] = cur_alias

    # Preload any workspace label files referenced in rattrs for rctx.read / rctx.template
    ws_files = {}
    for _, v in (rattrs or {}).items():
        if type(v) == "string" and (v.startswith("//") or v.startswith("@")):
            content = _bazel_repo_rule_read_module(v, workspace_abs, mounted_repos)
            if content != None:
                ws_files[v] = content

    root_code = (
        'load(' + repr(bzl_str) + ', _target_rule = ' + repr(rule_name) + ')\n'
        + 'struo_repo_out = struo_run_repo_rule(_target_rule, _repo_name, _raw_attrs, _host_info, _ws_files, _exec_cache)\n'
    )
    exec_cache = {}
    py = (tools or {}).get("python3") or host_which_optional("python3") or "/usr/bin/python3"
    out = None
    for _ in range(8):
        res = evaluate_starlark(
            root_code,
            bindings = {
                "_repo_name": repo_name,
                "_raw_attrs": dict(rattrs),
                "_host_info": {"os_name": os_name, "arch": arch, "env": {}, "tools": dict(tools or {})},
                "_ws_files": ws_files,
                "_exec_cache": exec_cache,
            },
            exports = ["struo_repo_out"],
            modules = modules,
            load_aliases = aliases,
            api = _BAZEL_REPO_RULE_API,
            limits = {"source_bytes": 4 << 20, "modules": 64, "heap_bytes": 32 << 20, "ticks": 10000000, "json_bytes": 4 << 20},
            keyword_only_arguments = True,
            top_level_statements = True,
        )
        out = res["struo_repo_out"]
        pending = out.get("pending_exec") or []
        if not pending:
            break
        for req in pending:
            req_argv = req["argv"]
            if not req_argv:
                exec_cache[req["key"]] = {"return_code": 1, "stdout": "", "stderr": "empty argv"}
                continue
            exec_py = (
                "import json, subprocess, sys\n"
                + "argv = json.loads(sys.argv[1])\n"
                + "p = subprocess.run(argv, capture_output=True, text=True)\n"
                + "print(json.dumps({'return_code': p.returncode, 'stdout': p.stdout, 'stderr': p.stderr}))\n"
            )
            cmd_cwd = req.get("cwd") or workspace_abs
            if not cmd_cwd.startswith("/"):
                cmd_cwd = workspace_abs + "/" + cmd_cwd
            raw_json = host_cached_command(
                [py, "-c", exec_py, _json_encode(req_argv)],
                [],
                env = req.get("env") or {},
                cwd = cmd_cwd,
                check = False,
                identity = "struo.bazel.repo_rule.exec.v1",
            )
            parsed = json_decode(raw_json) if raw_json and raw_json.strip().startswith("{") else {"return_code": 1, "stdout": "", "stderr": raw_json or ""}
            exec_cache[req["key"]] = parsed
    if out == None:
        return None
    if out.get("ops"):
        return {"_repo_rule_ops": out["ops"], "_repo_rule_files": out["files"]}
    return out["files"]
