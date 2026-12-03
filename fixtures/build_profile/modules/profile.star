def _build(ctx):
    produced = declare_output("produced.txt")
    product = declare_output("product.txt")
    independent = declare_output("independent.txt")

    copy_path("input.txt", produced, identifier = "producer")
    copy_path(produced, product, identifier = "consumer")
    copy_path("input.txt", independent, identifier = "independent")
    return {"product": product, "independent": independent}

profile_fixture = target_kind(
    capabilities = [capability("build", ["default"])],
    impl = _build,
)
