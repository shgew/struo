load("@prelude//tests:test_toolchain.bzl", "noop_test_toolchain")
load("@prelude//toolchains:cxx.bzl", "system_cxx_toolchain")
load("@prelude//toolchains:genrule.bzl", "system_genrule_toolchain")
load("@prelude//toolchains:python.bzl", "remote_python_toolchain")
load("@prelude//toolchains:remote_test_execution.bzl", "remote_test_execution_toolchain")
load("@prelude//toolchains:rust.bzl", "system_rust_toolchain")

system_cxx_toolchain(name = "cxx", visibility = ["PUBLIC"])

system_genrule_toolchain(name = "genrule", visibility = ["PUBLIC"])

remote_python_toolchain(name = "python", visibility = ["PUBLIC"])

# rust-analyzer's dev profile sets debug = 1.
system_rust_toolchain(
    name = "rust",
    default_edition = "2021",
    rustc_flags = ["-Cdebuginfo=1"],
    visibility = ["PUBLIC"],
)

remote_test_execution_toolchain(name = "remote_test_execution", visibility = ["PUBLIC"])

noop_test_toolchain(name = "test", visibility = ["PUBLIC"])
