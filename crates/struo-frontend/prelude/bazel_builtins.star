# Embedded built-in Bazel repository sources (`@bazel_tools`, `@platforms`,
# and standard ruleset entrypoints) so Struo loads and executes Bazel
# workspaces with zero dependency on a local `bazel` binary or install base.

_BAZEL_GENRULE_SETUP_SH = """#!/bin/bash
set -e
export PATH="${PATH:-/usr/local/bin:/usr/bin:/bin}"
"""

_BAZEL_RUNFILES_BASH = """#!/bin/bash
# Pure-Bash Bazel runfiles lookup library (rlocation / runfiles_export_envvars).
if [[ -z "${RUNFILES_DIR:-}" && -z "${RUNFILES_MANIFEST_FILE:-}" ]]; then
  if [[ "${BASH_SOURCE[0]}" == */bazel_tools/tools/bash/runfiles/runfiles.bash ]]; then
    RUNFILES_DIR="${BASH_SOURCE[0]%/bazel_tools/tools/bash/runfiles/runfiles.bash}"
    export RUNFILES_DIR
  elif [[ -d "$0.runfiles" ]]; then
    RUNFILES_DIR="$0.runfiles"
    export RUNFILES_DIR
  fi
fi
if [[ -n "${RUNFILES_LIB_DEBUG:-}" ]]; then
  echo >&2 "INFO[runfiles.bash]: RUNFILES_DIR=${RUNFILES_DIR:-} RUNFILES_MANIFEST_FILE=${RUNFILES_MANIFEST_FILE:-}"
fi

function rlocation() {
  local path="$1"
  local source_repo="${2:-}"
  if [[ "$path" == /* ]]; then
    echo "$path"
    return 0
  fi
  local mapped="$path"
  if [[ "$path" == */* && -n "${RUNFILES_DIR:-}" && -f "${RUNFILES_DIR}/_repo_mapping" ]]; then
    local repo="${path%%/*}"
    local rest="${path#*/}"
    local target_repo
    target_repo=$(awk -F, -v src="$source_repo" -v app="$repo" '$1==src && $2==app {print $3; exit}' "${RUNFILES_DIR}/_repo_mapping" 2>/dev/null || true)
    if [[ -n "$target_repo" ]]; then
      mapped="${target_repo}/${rest}"
    fi
  fi
  if [[ -n "${RUNFILES_DIR:-}" ]]; then
    if [[ -e "${RUNFILES_DIR}/${mapped}" ]]; then
      echo "${RUNFILES_DIR}/${mapped}"
      return 0
    fi
    if [[ -e "${RUNFILES_DIR}/${path}" ]]; then
      echo "${RUNFILES_DIR}/${path}"
      return 0
    fi
    if [[ -e "${RUNFILES_DIR}/_main/${path}" ]]; then
      echo "${RUNFILES_DIR}/_main/${path}"
      return 0
    fi
  fi
  if [[ -n "${RUNFILES_MANIFEST_FILE:-}" && -f "${RUNFILES_MANIFEST_FILE}" ]]; then
    local line
    line=$(grep -m1 "^${mapped} " "${RUNFILES_MANIFEST_FILE}" 2>/dev/null || grep -m1 "^${path} " "${RUNFILES_MANIFEST_FILE}" 2>/dev/null || true)
    if [[ -n "$line" ]]; then
      echo "${line#* }"
      return 0
    fi
  fi
  return 0
}

function runfiles_export_envvars() {
  if [[ -n "${RUNFILES_DIR:-}" ]]; then
    export RUNFILES_DIR
  fi
  if [[ -n "${RUNFILES_MANIFEST_FILE:-}" ]]; then
    export RUNFILES_MANIFEST_FILE
  fi
}

function runfiles_current_repository() {
  echo ""
}
"""

_BAZEL_TOOLS_FILES = {
    "MODULE.bazel": 'module(name = "bazel_tools", version = "0.0.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "tools/genrule/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\nexports_files(["genrule-setup.sh"])\n',
    "tools/genrule/genrule-setup.sh": _BAZEL_GENRULE_SETUP_SH,
    "tools/bash/runfiles/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
sh_library(
    name = "runfiles",
    srcs = ["runfiles.bash"],
)
exports_files(["runfiles.bash"])
""",
    "tools/bash/runfiles/runfiles.bash": _BAZEL_RUNFILES_BASH,
    "tools/test/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
exports_files(["test-setup.sh"])
toolchain_type(name = "default_test_toolchain_type")
toolchain(
    name = "empty_toolchain",
    toolchain_type = ":default_test_toolchain_type",
    toolchain = ":empty_toolchain_impl",
)
filegroup(name = "empty_toolchain_impl", srcs = [])
""",
    "tools/test/test-setup.sh": "#!/bin/bash\nset -e\nexec \"$@\"\n",
    "tools/sh/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
toolchain_type(name = "toolchain_type")
""",
    "tools/cpp/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
load(":compiler_flag.bzl", "compiler_flag")
toolchain_type(name = "toolchain_type")
toolchain_type(name = "optional_current_cc_toolchain")
alias(name = "current_cc_toolchain", actual = ":cc_toolchain")
cc_toolchain_alias(name = "cc_toolchain")
compiler_flag(name = "compiler", build_setting_default = "gcc")
constraint_setting(name = "compiler_constraint")
constraint_value(name = "gcc", constraint_setting = ":compiler_constraint")
constraint_value(name = "clang", constraint_setting = ":compiler_constraint")
constraint_value(name = "clang-cl", constraint_setting = ":compiler_constraint")
constraint_value(name = "msvc", constraint_setting = ":compiler_constraint")
constraint_value(name = "mingw", constraint_setting = ":compiler_constraint")
constraint_value(name = "cygwin", constraint_setting = ":compiler_constraint")
""",
    "tools/cpp/compiler_flag.bzl": """def _compiler_flag_impl(ctx):
    return [struo_engine.builtins.BuildSettingInfo(value = ctx.build_setting_value)]

compiler_flag = rule(
    implementation = _compiler_flag_impl,
    build_setting = config.string(flag = True),
)
""",
    "tools/cpp/toolchain_utils.bzl": """def find_cpp_toolchain(ctx, mandatory = True):
    tc = ctx.toolchains.get("@@bazel_tools//tools/cpp:toolchain_type")
    if tc == None:
        tc = ctx.toolchains.get("@bazel_tools//tools/cpp:toolchain_type")
    return tc

def use_cpp_toolchain(mandatory = True):
    return [config_common.toolchain_type("@@bazel_tools//tools/cpp:toolchain_type", mandatory = mandatory)]
""",
    "tools/python/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
toolchain_type(name = "toolchain_type")
""",
    "tools/build_defs/cc/action_names.bzl": """C_COMPILE_ACTION_NAME = "c-compile"
CPP_COMPILE_ACTION_NAME = "c++-compile"
CPP_HEADER_PARSING_ACTION_NAME = "c++-header-parsing"
CPP_MODULE_COMPILE_ACTION_NAME = "c++-module-compile"
CPP_MODULE_CODEGEN_ACTION_NAME = "c++-module-codegen"
ASSEMBLE_ACTION_NAME = "assemble"
PREPROCESS_ASSEMBLE_ACTION_NAME = "preprocess-assemble"
CPP_LINK_EXECUTABLE_ACTION_NAME = "c++-link-executable"
CPP_LINK_DYNAMIC_LIBRARY_ACTION_NAME = "c++-link-dynamic-library"
CPP_LINK_NODEPS_DYNAMIC_LIBRARY_ACTION_NAME = "c++-link-nodeps-dynamic-library"
CPP_LINK_STATIC_LIBRARY_ACTION_NAME = "c++-link-static-library"
STRIP_ACTION_NAME = "strip"
ACTION_NAMES = struct(
    c_compile = C_COMPILE_ACTION_NAME,
    cpp_compile = CPP_COMPILE_ACTION_NAME,
    cpp_header_parsing = CPP_HEADER_PARSING_ACTION_NAME,
    cpp_module_compile = CPP_MODULE_COMPILE_ACTION_NAME,
    cpp_module_codegen = CPP_MODULE_CODEGEN_ACTION_NAME,
    assemble = ASSEMBLE_ACTION_NAME,
    preprocess_assemble = PREPROCESS_ASSEMBLE_ACTION_NAME,
    cpp_link_executable = CPP_LINK_EXECUTABLE_ACTION_NAME,
    cpp_link_dynamic_library = CPP_LINK_DYNAMIC_LIBRARY_ACTION_NAME,
    cpp_link_nodeps_dynamic_library = CPP_LINK_NODEPS_DYNAMIC_LIBRARY_ACTION_NAME,
    cpp_link_static_library = CPP_LINK_STATIC_LIBRARY_ACTION_NAME,
    strip = STRIP_ACTION_NAME,
)
""",
    "tools/build_defs/repo/http.bzl": """def http_archive(**kwargs):
    native.http_archive(**kwargs)

def http_file(**kwargs):
    native.http_file(**kwargs)

def http_jar(**kwargs):
    native.http_jar(**kwargs)
""",
    "tools/build_defs/repo/git.bzl": """def git_repository(**kwargs):
    native.git_repository(**kwargs)

def new_git_repository(**kwargs):
    native.new_git_repository(**kwargs)
""",
    "tools/build_defs/repo/local.bzl": """def local_repository(**kwargs):
    native.local_repository(**kwargs)

def new_local_repository(**kwargs):
    native.new_local_repository(**kwargs)
""",
    "tools/build_defs/repo/utils.bzl": """def maybe(repo_rule, name, **kwargs):
    if name not in native.existing_rules():
        repo_rule(name = name, **kwargs)

def patch(ctx, patches = None, patch_cmds = None, patch_tool = None, patch_args = None):
    for p in (patches or []):
        ctx.patch(p, strip = 0)

def update_attrs(orig_attrs, keys, override):
    out = dict(orig_attrs)
    out.update(override)
    return out
""",
    "tools/build_defs/repo/cache.bzl": """DEFAULT_CANONICAL_ID_ENV = "BAZEL_HTTP_RULES_URLS_AS_DEFAULT_CANONICAL_ID"
def get_default_canonical_id(repository_ctx, urls):
    return " ".join(urls or [])
""",
    "src/conditions/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
config_setting(name = "linux_x86_64", constraint_values = ["@platforms//os:linux", "@platforms//cpu:x86_64"])
config_setting(name = "linux_aarch64", constraint_values = ["@platforms//os:linux", "@platforms//cpu:aarch64"])
config_setting(name = "darwin", constraint_values = ["@platforms//os:macos"])
config_setting(name = "darwin_x86_64", constraint_values = ["@platforms//os:macos", "@platforms//cpu:x86_64"])
config_setting(name = "darwin_arm64", constraint_values = ["@platforms//os:macos", "@platforms//cpu:arm64"])
config_setting(name = "windows", constraint_values = ["@platforms//os:windows"])
config_setting(name = "windows_x64", constraint_values = ["@platforms//os:windows", "@platforms//cpu:x86_64"])
config_setting(name = "openbsd", constraint_values = ["@platforms//os:openbsd"])
config_setting(name = "freebsd", constraint_values = ["@platforms//os:freebsd"])
config_setting(name = "remote", values = {"define": "EXECUTOR=remote"})
""",
    "tools/allowlists/function_transition_allowlist/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
package_group(name = "function_transition_allowlist", packages = ["public"])
""",
    "tools/allowlists/config_feature_flag/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
package_group(name = "config_feature_flag", packages = ["public"])
""",
    "tools/allowlists/android_binary_allowlist/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
package_group(name = "android_binary_allowlist", packages = ["public"])
""",
}

_BAZEL_PLATFORMS_FILES = {
    "MODULE.bazel": 'module(name = "platforms", version = "1.1.0")\n',
    "BUILD.bazel": """package(default_visibility = ["//visibility:public"])
constraint_setting(name = "incompatible_setting")
constraint_value(
    name = "incompatible",
    constraint_setting = ":incompatible_setting",
)
""",
    "os/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
constraint_setting(name = "os")
constraint_value(name = "linux", constraint_setting = ":os")
constraint_value(name = "macos", constraint_setting = ":os")
alias(name = "osx", actual = ":macos")
constraint_value(name = "windows", constraint_setting = ":os")
constraint_value(name = "freebsd", constraint_setting = ":os")
constraint_value(name = "openbsd", constraint_setting = ":os")
constraint_value(name = "netbsd", constraint_setting = ":os")
constraint_value(name = "ios", constraint_setting = ":os")
constraint_value(name = "watchos", constraint_setting = ":os")
constraint_value(name = "tvos", constraint_setting = ":os")
constraint_value(name = "visionos", constraint_setting = ":os")
constraint_value(name = "android", constraint_setting = ":os")
constraint_value(name = "fuchsia", constraint_setting = ":os")
constraint_value(name = "emscripten", constraint_setting = ":os")
constraint_value(name = "qnx", constraint_setting = ":os")
constraint_value(name = "haiku", constraint_setting = ":os")
constraint_value(name = "aix", constraint_setting = ":os")
constraint_value(name = "solaris", constraint_setting = ":os")
constraint_value(name = "chromiumos", constraint_setting = ":os")
constraint_value(name = "nixos", constraint_setting = ":os")
constraint_value(name = "uefi", constraint_setting = ":os")
constraint_value(name = "wasi", constraint_setting = ":os")
constraint_value(name = "none", constraint_setting = ":os")
""",
    "cpu/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
constraint_setting(name = "cpu")
constraint_value(name = "x86_64", constraint_setting = ":cpu")
constraint_value(name = "aarch64", constraint_setting = ":cpu")
alias(name = "arm64", actual = ":aarch64")
constraint_value(name = "arm", constraint_setting = ":cpu")
constraint_value(name = "armv6-m", constraint_setting = ":cpu")
constraint_value(name = "armv7", constraint_setting = ":cpu")
constraint_value(name = "armv7-m", constraint_setting = ":cpu")
constraint_value(name = "armv7e-m", constraint_setting = ":cpu")
constraint_value(name = "armv7e-mf", constraint_setting = ":cpu")
constraint_value(name = "arm64_32", constraint_setting = ":cpu")
constraint_value(name = "arm64e", constraint_setting = ":cpu")
constraint_value(name = "x86_32", constraint_setting = ":cpu")
constraint_value(name = "ppc", constraint_setting = ":cpu")
constraint_value(name = "ppc32", constraint_setting = ":cpu")
constraint_value(name = "ppc64le", constraint_setting = ":cpu")
constraint_value(name = "s390x", constraint_setting = ":cpu")
constraint_value(name = "riscv32", constraint_setting = ":cpu")
constraint_value(name = "riscv64", constraint_setting = ":cpu")
constraint_value(name = "mips64", constraint_setting = ":cpu")
constraint_value(name = "wasm32", constraint_setting = ":cpu")
constraint_value(name = "wasm64", constraint_setting = ":cpu")
""",
    "host/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
load(":constraints.bzl", "HOST_CONSTRAINTS")
platform(name = "host", constraint_values = HOST_CONSTRAINTS)
""",
    "host/constraints.bzl": """HOST_CONSTRAINTS = struo_engine.builtins.HOST_CONSTRAINTS
""",
}

_BAZEL_RULES_CC_FILES = {
    "MODULE.bazel": 'module(name = "rules_cc", version = "0.1.1")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "cc/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\ntoolchain_type(name = "toolchain_type")\n',
    "cc/defs.bzl": """cc_binary = native.cc_binary
cc_import = native.cc_import
cc_library = native.cc_library
cc_shared_library = native.cc_shared_library
cc_test = native.cc_test
cc_toolchain = native.cc_toolchain
cc_toolchain_alias = native.cc_toolchain_alias
CcInfo = struo_engine.builtins.CcInfo
cc_common = struo_engine.builtins.cc_common
""",
    "cc/cc_library.bzl": "cc_library = native.cc_library\n",
    "cc/cc_binary.bzl": "cc_binary = native.cc_binary\n",
    "cc/cc_test.bzl": "cc_test = native.cc_test\n",
    "cc/cc_import.bzl": "cc_import = native.cc_import\n",
    "cc/cc_shared_library.bzl": "cc_shared_library = native.cc_shared_library\n",
    "cc/cc_toolchain.bzl": "cc_toolchain = native.cc_toolchain\n",
    "cc/cc_toolchain_alias.bzl": "cc_toolchain_alias = native.cc_toolchain_alias\n",
    "cc/find_cc_toolchain.bzl": """def find_cc_toolchain(ctx, mandatory = True):
    return ctx.toolchains.get("@@bazel_tools//tools/cpp:toolchain_type")

def use_cc_toolchain(mandatory = True):
    return [config_common.toolchain_type("@@bazel_tools//tools/cpp:toolchain_type", mandatory = mandatory)]
""",
    "cc/common/cc_info.bzl": "CcInfo = struo_engine.builtins.CcInfo\n",
    "cc/common/cc_common.bzl": "cc_common = struo_engine.builtins.cc_common\n",
    "cc/compiler/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
constraint_setting(name = "compiler")
constraint_value(name = "gcc", constraint_setting = ":compiler")
constraint_value(name = "clang", constraint_setting = ":compiler")
constraint_value(name = "clang-cl", constraint_setting = ":compiler")
constraint_value(name = "msvc-cl", constraint_setting = ":compiler")
constraint_value(name = "mingw-gcc", constraint_setting = ":compiler")
constraint_value(name = "emscripten", constraint_setting = ":compiler")
""",
    "cc/toolchains/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\ntoolchain_type(name = "toolchain_type")\n',
}

_BAZEL_RULES_SHELL_FILES = {
    "MODULE.bazel": 'module(name = "rules_shell", version = "0.4.1")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "shell/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\ntoolchain_type(name = "toolchain_type")\n',
    "shell/defs.bzl": "sh_binary = native.sh_binary\nsh_library = native.sh_library\nsh_test = native.sh_test\n",
    "shell/sh_binary.bzl": "sh_binary = native.sh_binary\n",
    "shell/sh_library.bzl": "sh_library = native.sh_library\n",
    "shell/sh_test.bzl": "sh_test = native.sh_test\n",
    "shell/runfiles/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
alias(name = "runfiles", actual = "@@bazel_tools//tools/bash/runfiles:runfiles")
""",
}

_BAZEL_RULES_PYTHON_FILES = {
    "MODULE.bazel": 'module(name = "rules_python", version = "1.0.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "python/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\ntoolchain_type(name = "toolchain_type")\n',
    "python/defs.bzl": "py_binary = native.py_binary\npy_library = native.py_library\npy_test = native.py_test\npy_runtime = native.py_runtime\nPyInfo = struo_engine.builtins.PyInfo\n",
    "python/py_library.bzl": "py_library = native.py_library\n",
    "python/py_binary.bzl": "py_binary = native.py_binary\n",
    "python/py_test.bzl": "py_test = native.py_test\n",
    "python/py_info.bzl": "PyInfo = struo_engine.builtins.PyInfo\n",
    "python/py_runtime_info.bzl": "PyRuntimeInfo = struo_engine.builtins.PyRuntimeInfo\n",
}

_BAZEL_RULES_GO_FILES = {
    "MODULE.bazel": 'module(name = "rules_go", version = "0.52.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "go/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\ntoolchain_type(name = "toolchain")\n',
    "go/def.bzl": """go_library = native.go_library
go_binary = native.go_binary
go_test = native.go_test
go_source = native.go_source
go_embed_data = native.go_embed_data
go_path = native.filegroup
GoInfo = struo_engine.builtins.GoInfo
def go_rules_dependencies():
    pass
def go_register_toolchains(**kwargs):
    pass
""",
    "go/deps.bzl": """def go_rules_dependencies():
    pass
def go_register_toolchains(**kwargs):
    pass
""",
}

_BAZEL_RULES_RUST_FILES = {
    "MODULE.bazel": 'module(name = "rules_rust", version = "0.56.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "rust/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\ntoolchain_type(name = "toolchain")\n',
    "rust/defs.bzl": """rust_library = native.rust_library
rust_binary = native.rust_binary
rust_test = native.rust_test
rust_proc_macro = native.rust_proc_macro
rust_doc_test = native.rust_test
rust_shared_library = native.rust_library
rust_static_library = native.rust_library
CrateInfo = struo_engine.builtins.CrateInfo
""",
    "rust/rust.bzl": """rust_library = native.rust_library
rust_binary = native.rust_binary
rust_test = native.rust_test
rust_proc_macro = native.rust_proc_macro
CrateInfo = struo_engine.builtins.CrateInfo
""",
    "rust/repositories.bzl": """def rules_rust_dependencies():
    pass
def rust_register_toolchains(**kwargs):
    pass
""",
    "cargo/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "cargo/defs.bzl": """cargo_build_script = native.cargo_build_script
BuildScriptInfo = struo_engine.builtins.BuildScriptInfo
""",
    "cargo/private/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "cargo/private/cargo_build_script_wrapper.bzl": """cargo_build_script = native.cargo_build_script
BuildScriptInfo = struo_engine.builtins.BuildScriptInfo
""",
    "rust/settings/BUILD.bazel": """package(default_visibility = ["//visibility:public"])
load(":settings.bzl", "string_list_flag", "string_flag", "bool_flag")
string_list_flag(name = "extra_rustc_flags", build_setting_default = [])
string_list_flag(name = "extra_exec_rustc_flags", build_setting_default = [])
string_flag(name = "error_format", build_setting_default = "human")
bool_flag(name = "pipelined_compilation", build_setting_default = False)
bool_flag(name = "no_std", build_setting_default = False)
""",
    "rust/settings/settings.bzl": """def _flag_impl(ctx):
    return [DefaultInfo()]

string_list_flag = rule(
    implementation = _flag_impl,
    build_setting = config.string_list(flag = True),
)
string_flag = rule(
    implementation = _flag_impl,
    build_setting = config.string(flag = True),
)
bool_flag = rule(
    implementation = _flag_impl,
    build_setting = config.bool(flag = True),
)
""",
}

_BAZEL_APPLE_SUPPORT_FILES = {
    "MODULE.bazel": 'module(name = "apple_support", version = "2.1.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "xcode/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "xcode/xcode_config.bzl": """def _xcode_config_impl(ctx):
    return [DefaultInfo()]

xcode_config = rule(
    implementation = _xcode_config_impl,
    attrs = {
        "default": attr.label(),
        "versions": attr.label_list(),
    },
)
""",
}

_BAZEL_FEATURES_FILES = {
    "MODULE.bazel": 'module(name = "bazel_features", version = "1.25.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "features.bzl": """bazel_features = struct(
    cc = struct(
        find_cc_toolchain_has_mandatory_param = True,
        cc_shared_library_available = True,
        grep_includes_is_optional = True,
    ),
    external_deps = struct(
        is_bzlmod_enabled = True,
        module_extension_has_os_arch_dependent = True,
        repository_ctx_has_watch = True,
    ),
    globals = struct(
        CcInfo = CcInfo,
        PyInfo = PyInfo,
        cc_common = cc_common,
        macro = macro,
        subrule = subrule,
    ),
    rules = struct(
        template_dict_map_each_can_return_list = True,
        has_symbolic_macros = True,
    ),
    toolchains = struct(
        has_optional_toolchains = True,
    ),
    flags = struct(
        allow_unresolved_symlinks = True,
    ),
)
""",
    "version.bzl": """version = struct(
    is_at_least = lambda v: True,
    is_at_most = lambda v: False,
)
""",
}

_BAZEL_RULES_PROTO_FILES = {
    "MODULE.bazel": 'module(name = "rules_proto", version = "7.1.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "proto/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "proto/defs.bzl": """proto_library = native.proto_library
ProtoInfo = struo_engine.builtins.ProtoInfo
""",
    "proto/proto_info.bzl": "ProtoInfo = struo_engine.builtins.ProtoInfo\n",
    "proto/repositories.bzl": """def rules_proto_dependencies():
    pass
def rules_proto_toolchains():
    pass
""",
}

_BAZEL_PROTOBUF_FILES = {
    "MODULE.bazel": 'module(name = "protobuf", version = "29.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "bazel/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "bazel/proto_library.bzl": "proto_library = native.proto_library\n",
    "bazel/cc_proto_library.bzl": "cc_proto_library = native.cc_proto_library\n",
    "bazel/py_proto_library.bzl": "py_proto_library = native.py_proto_library\n",
    "bazel/java_proto_library.bzl": "java_proto_library = native.java_proto_library\n",
    "bazel/common/proto_info.bzl": "ProtoInfo = struo_engine.builtins.ProtoInfo\n",
    "rust/defs.bzl": "rust_proto_library = native.rust_proto_library\n",
}

_BAZEL_RULES_JAVA_FILES = {
    "MODULE.bazel": 'module(name = "rules_java", version = "8.6.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "java/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "java/defs.bzl": """java_library = native.java_library
java_binary = native.java_binary
java_test = native.java_test
java_import = native.java_import
java_plugin = native.java_plugin
java_proto_library = native.java_proto_library
JavaInfo = struo_engine.builtins.JavaInfo
""",
    "java/java_library.bzl": "java_library = native.java_library\n",
    "java/java_binary.bzl": "java_binary = native.java_binary\n",
    "java/java_test.bzl": "java_test = native.java_test\n",
    "java/java_import.bzl": "java_import = native.java_import\n",
    "java/java_plugin.bzl": "java_plugin = native.java_plugin\n",
    "java/common/java_info.bzl": "JavaInfo = struo_engine.builtins.JavaInfo\n",
}

_BAZEL_RULES_SWIFT_FILES = {
    "MODULE.bazel": 'module(name = "rules_swift", version = "2.4.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "swift/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "swift/swift.bzl": """swift_library = native.swift_library
swift_binary = native.swift_binary
swift_test = native.swift_test
SwiftInfo = struo_engine.builtins.SwiftInfo
""",
    "swift/swift_library.bzl": "swift_library = native.swift_library\n",
    "swift/swift_binary.bzl": "swift_binary = native.swift_binary\n",
    "swift/swift_test.bzl": "swift_test = native.swift_test\n",
    "swift/repositories.bzl": """def swift_rules_dependencies():
    pass
""",
    "swift/extras.bzl": """def swift_rules_extra_dependencies():
    pass
""",
}

_BAZEL_RULES_ANDROID_FILES = {
    "MODULE.bazel": 'module(name = "rules_android", version = "0.6.0")\n',
    "BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "android/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "rules/BUILD.bazel": 'package(default_visibility = ["//visibility:public"])\n',
    "android/rules.bzl": """android_library = native.android_library
android_binary = native.android_binary
android_local_test = native.android_local_test
aar_import = native.aar_import
AndroidInfo = struo_engine.builtins.AndroidInfo
""",
    "rules/rules.bzl": """android_library = native.android_library
android_binary = native.android_binary
android_local_test = native.android_local_test
aar_import = native.aar_import
AndroidInfo = struo_engine.builtins.AndroidInfo
""",
}

# Built-in virtual repositories keyed by canonical or well-known module prefix.
_BAZEL_VIRTUAL_REPO_TABLES = {
    "bazel_tools": _BAZEL_TOOLS_FILES,
    "platforms": _BAZEL_PLATFORMS_FILES,
    "rules_cc": _BAZEL_RULES_CC_FILES,
    "rules_shell": _BAZEL_RULES_SHELL_FILES,
    "rules_python": _BAZEL_RULES_PYTHON_FILES,
    "rules_go": _BAZEL_RULES_GO_FILES,
    "io_bazel_rules_go": _BAZEL_RULES_GO_FILES,
    "rules_rust": _BAZEL_RULES_RUST_FILES,
    "rules_proto": _BAZEL_RULES_PROTO_FILES,
    "protobuf": _BAZEL_PROTOBUF_FILES,
    "com_google_protobuf": _BAZEL_PROTOBUF_FILES,
    "rules_java": _BAZEL_RULES_JAVA_FILES,
    "rules_swift": _BAZEL_RULES_SWIFT_FILES,
    "build_bazel_rules_swift": _BAZEL_RULES_SWIFT_FILES,
    "rules_android": _BAZEL_RULES_ANDROID_FILES,
    "build_bazel_rules_android": _BAZEL_RULES_ANDROID_FILES,
    "bazel_features": _BAZEL_FEATURES_FILES,
    "apple_support": _BAZEL_APPLE_SUPPORT_FILES,
}

# Ruleset repos whose upstream .bzl files depend on Bazel-internal @_builtins or
# JVM native bootstrapping, so Struo's Starlark engine supplies their rule shims
# directly while still loading any other real files (e.g., data/constraints).
_BAZEL_SHIM_OVERRIDE_REPOS = [
    "rules_cc",
    "rules_python",
    "rules_go",
    "io_bazel_rules_go",
    "rules_rust",
    "rules_proto",
    "protobuf",
    "com_google_protobuf",
    "rules_java",
    "rules_swift",
    "build_bazel_rules_swift",
    "rules_android",
    "build_bazel_rules_android",
]

def _bazel_virtual_repo_key(canonical_repo):
    if canonical_repo in _BAZEL_VIRTUAL_REPO_TABLES:
        return canonical_repo
    # Canonical Bzlmod names look like "rules_cc+", "rules_cc~", "platforms+"
    for base in _BAZEL_VIRTUAL_REPO_TABLES:
        if canonical_repo == base + "+" or canonical_repo.startswith(base + "+") or canonical_repo.startswith(base + "~"):
            return base
    return None

def _bazel_virtual_file_read(canonical_repo, rel_path):
    key = _bazel_virtual_repo_key(canonical_repo)
    if key == None:
        return None
    table = _BAZEL_VIRTUAL_REPO_TABLES[key]
    if rel_path in table:
        return table[rel_path]
    if rel_path.endswith("/BUILD") or rel_path == "BUILD":
        alt = rel_path + ".bazel"
        if alt in table:
            return table[alt]
    return None

def _bazel_virtual_is_shim_override(canonical_repo, rel_path):
    key = _bazel_virtual_repo_key(canonical_repo)
    if key not in _BAZEL_SHIM_OVERRIDE_REPOS:
        return False
    return _bazel_virtual_file_read(canonical_repo, rel_path) != None
