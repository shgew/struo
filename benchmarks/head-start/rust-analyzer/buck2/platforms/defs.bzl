# prelude//platforms:default with the remote action cache enabled: actions
# still run locally, look up results in the cache and upload their own.
load("@prelude//cfg/exec_platform:marker.bzl", "get_exec_platform_marker")

def _platform_impl(ctx):
    constraints = dict()
    constraints.update(ctx.attrs.cpu[ConfigurationInfo].constraints)
    constraints.update(ctx.attrs.os[ConfigurationInfo].constraints)
    configuration = ConfigurationInfo(constraints = constraints, values = {})
    name = ctx.label.raw_target()
    platform = ExecutionPlatformInfo(
        label = name,
        configuration = configuration,
        executor_config = CommandExecutorConfig(
            local_enabled = True,
            remote_enabled = False,
            remote_cache_enabled = True,
            allow_cache_uploads = True,
            max_cache_upload_mebibytes = 4096,
            use_limited_hybrid = False,
        ),
    )
    return [
        DefaultInfo(),
        platform,
        PlatformInfo(label = str(name), configuration = configuration),
        ExecutionPlatformRegistrationInfo(platforms = [platform], exec_marker_constraint = get_exec_platform_marker()),
    ]

platforms = rule(impl = _platform_impl, attrs = {
    "cpu": attrs.dep(providers = [ConfigurationInfo], default = "prelude//cpu:x86_64"),
    "os": attrs.dep(providers = [ConfigurationInfo], default = "prelude//os:linux"),
})
