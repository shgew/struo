"""Three rule classes with build outputs that require no external toolchains."""

def _example_file_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(out, "hello from bz_" + ctx.label.name + "\n")
    return [DefaultInfo(files = depset([out]))]

def _example_executable_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".ok")
    ctx.actions.write(out, "#!/bin/sh\n# hello from bz_" + ctx.label.name + "\n", is_executable = True)
    return [DefaultInfo(executable = out, runfiles = ctx.runfiles(files = [ctx.file._external_runfile]))]

example_file = rule(implementation = _example_file_impl)

example_binary = rule(
    implementation = _example_executable_impl,
    executable = True,
    attrs = {"_external_runfile": attr.label(default = Label("@bazel_tools//tools/test:runfile.txt"), allow_single_file = True)},
)

example_test = rule(
    implementation = _example_executable_impl,
    test = True,
    exec_groups = {"test": exec_group()},
    attrs = {"_external_runfile": attr.label(default = Label("@bazel_tools//tools/test:runfile.txt"), allow_single_file = True)},
)
