def _build(ctx):
    root = host_env("FILTERED_DIRECTORY")
    names = ",".join(host_read_dir(root, exclude = ["source.txt"]))
    if host_env("DIRECTORY_COMMAND") == "opaque":
        names += ":" + host_command(["/bin/cat", root + "/source.txt"]).strip()
    out = declare_output("value.txt")
    write_path(out, names)
    return {"out": out}

filtered_directory = target_kind(
    capabilities = [capability("build", ["default"])],
    impl = _build,
)
