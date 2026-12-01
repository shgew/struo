def _group(ctx):
    return {"label_id": ctx["label"]["id"]}

zig_benchmark_group = target_kind(
    docs = "Build three independent Zig binaries in one graph.",
    deps = [dep("deps", ["zig_binary"], "Binaries built by the benchmark.")],
    capabilities = [capability("build", [])],
    impl = _group,
)
