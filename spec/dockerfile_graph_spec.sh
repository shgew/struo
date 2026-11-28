#shellcheck shell=bash

Describe 'Dockerfile native project'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  discover_image_without_manifest() {
    cp "$REPO_ROOT/crates/struo-frontend/prelude/examples/dockerfile-image-instructions/Dockerfile" "$WORKSPACE/Dockerfile"
    cp "$REPO_ROOT/crates/struo-frontend/prelude/examples/dockerfile-image-instructions/message.txt" "$WORKSPACE/message.txt"
    test ! -e "$WORKSPACE/struo.toml" || return
    struo --format json query targets | jq -e 'any(.[]; .kind == "dockerfile_image" and .id == "image")' || return
    struo --format json query target image | jq -e '.kind == "dockerfile_image"' || return
    struo --format json lint image | jq -e '.status == "completed"' || return
  }

  It 'discovers and lints an image with no struo.toml'
    When call discover_image_without_manifest
    The status should be success
    The stdout should include 'true'
  End

  discover_lowercase_dockerfiles() {
    mkdir -p "$WORKSPACE/docker" "$WORKSPACE/both" "$WORKSPACE/named"
    printf 'FROM scratch\n' > "$WORKSPACE/docker/dockerfile"
    printf 'FROM scratch\n' > "$WORKSPACE/docker/builder-go.dockerfile"
    printf 'FROM scratch\n' > "$WORKSPACE/docker/dockerfile.dev"
    printf 'irrelevant\n' > "$WORKSPACE/docker/dockerfile.dev.dockerignore"
    printf 'FROM scratch\n' > "$WORKSPACE/both/Dockerfile"
    if [ ! -e "$WORKSPACE/both/dockerfile" ]; then
      printf 'FROM alpine\n' > "$WORKSPACE/both/dockerfile"
    fi
    printf 'FROM alpine\n' > "$WORKSPACE/named/dev.Dockerfile"
    printf 'FROM scratch\n' > "$WORKSPACE/named/dockerfile.dev"
    printf 'FROM scratch\n' > "$WORKSPACE/named/dockerfile.Dockerfile"
    local targets replay recipe
    targets=$(struo --format json query targets) || return
    jq -c '[.[] | select(.kind == "dockerfile_image") | .id] | sort' <<< "$targets" || return
    struo --format json query graph-repro --output "$SPEC_ROOT/repro" >/dev/null || return
    for recipe in docker/dockerfile docker/builder-go.dockerfile docker/dockerfile.dev docker/dockerfile.dev.dockerignore; do
      cmp "$WORKSPACE/$recipe" "$SPEC_ROOT/repro/workspace/$recipe" || return
    done
    replay=$("$STRUO_BIN" -C "$SPEC_ROOT/repro/workspace" --format json query targets) || return
    test "$replay" = "$targets" || return
    for pair in 'both/image Dockerfile' 'docker/builder-go_image builder-go.dockerfile' 'docker/dev_image dockerfile.dev' 'docker/image dockerfile' 'named/dev_image dev.Dockerfile' 'named/dockerfile_image dockerfile.Dockerfile'; do
      target=${pair% *}
      recipe=${pair#* }
      result=$(struo --format json query target "$target") || return
      jq -e --arg recipe "$recipe" '.srcs == [$recipe]' <<< "$result" >/dev/null || return
    done
  }

  It 'discovers lowercase recipes and prefers Dockerfile when both default names exist'
    When call discover_lowercase_dockerfiles
    The status should be success
    The stdout should equal '["both/image","docker/builder-go_image","docker/dev_image","docker/image","named/dev_image","named/dockerfile_image"]'
  End

  lint_disposable_context() {
    mkdir -p "$WORKSPACE/.struo-scratch-abandoned"
    printf 'not a context input\n' > "$WORKSPACE/.struo-scratch-abandoned/output"
    printf 'FROM scratch\nCOPY .struo-scratch-abandoned/output /output\n' > "$WORKSPACE/Dockerfile"
    struo --format json lint image | jq -c '[.findings[].rule_id]'
  }

  It 'keeps disposable runtime output out of the discovered build context'
    When call lint_disposable_context
    The status should be success
    The stdout should include '"missing_copy_source"'
  End

  lint_explicit_disposable_context() {
    mkdir -p "$WORKSPACE/.struo-scratch-abandoned/nested"
    printf 'not a context input\n' > "$WORKSPACE/.struo-scratch-abandoned/nested/output"
    printf 'FROM scratch\nCOPY output /output\n' > "$WORKSPACE/Dockerfile"
    cat > "$WORKSPACE/struo.toml" <<'EOF'
[[target]]
name = "image"
kind = "dockerfile_image"
[target.attrs]
context = ".struo-scratch-abandoned/nested"
EOF
    struo --format json lint image | jq -c '[.findings[].rule_id]'
  }

  It 'excludes disposable runtime output from explicitly rooted walks'
    When call lint_explicit_disposable_context
    The status should be success
    The stdout should include '"missing_copy_source"'
  End

  discover_named_dockerfiles() {
    mkdir -p "$WORKSPACE/apps/web" "$WORKSPACE/apps/api"
    printf 'web\n' > "$WORKSPACE/apps/web/index.txt"
    printf 'api\n' > "$WORKSPACE/apps/api/index.txt"
    printf 'FROM alpine:3.20\nCOPY apps/web /app\n' > "$WORKSPACE/Dockerfile.web"
    printf 'apps/api\n' > "$WORKSPACE/Dockerfile.web.dockerignore"
    printf 'FROM alpine:3.20\nCOPY apps/api /app\nCOPY apps/web /web\n' > "$WORKSPACE/api.Dockerfile"
    printf 'apps/web\n' > "$WORKSPACE/api.Dockerfile.dockerignore"
    printf 'FROM alpine:3.20\nCOPY apps /apps\n' > "$WORKSPACE/Dockerfile"
    printf '*.tmp\n' > "$WORKSPACE/Dockerfile.dockerignore"
    struo --format json query targets | jq -c '[.[] | .id] | sort' || return
    for target in image web_image api_image; do
      struo --format json lint "$target" |
        jq -c --arg target "$target" '[$target, .status, ([.findings[].location.path] | unique), [.findings[] | select(.rule_id == "missing_copy_source") | .location.line]]' || return
    done
  }

  lint_changing_package_sources() {
    cat > "$WORKSPACE/Dockerfile" <<'EOF_RECIPE'
FROM alpine:3.24.2@sha256:294b683cb724975bec92580e1e685676bd4b50bda910ddb8c51d4cabeaec77e6
RUN apt-get --update install --yes curl
RUN go install github.com/go-delve/delve/cmd/dlv@latest
RUN go install github.com/go-delve/delve/cmd/dlv@v1.25.0
RUN apt update && apt install --yes curl
RUN apt-get install --yes rsync && rsync --update -a /a /b
RUN apt-get -qq update
RUN ["npm", "install", "-g", "pnpm@latest"]
EOF_RECIPE
    struo --format json lint image |
      jq -c '[.findings[] | select(.rule_id == "mutable_package_repository") | .location.line]'
  }

  It 'reports package sources that can change under the newer apt syntax and @latest installs'
    When call lint_changing_package_sources
    The status should be success
    The stdout should equal '[2,3,5,7,8]'
  End

  It 'discovers one image per Dockerfile.<name> and <name>.Dockerfile, with its own .dockerignore'
    When call discover_named_dockerfiles
    The status should be success
    The line 1 of stdout should equal '["api_image","image","web_image"]'
    The line 2 of stdout should equal '["image","completed",["Dockerfile"],[]]'
    The line 3 of stdout should equal '["web_image","completed",["Dockerfile.web"],[]]'
    The line 4 of stdout should equal '["api_image","completed",["api.Dockerfile"],[3]]'
  End

  lint_context_with_negation() {
    mkdir -p "$WORKSPACE/dist/linux/amd64" "$WORKSPACE/site" "$WORKSPACE/site "
    printf 'binary\n' > "$WORKSPACE/dist/linux/amd64/traefik"
    printf 'site\n' > "$WORKSPACE/site/index.html"
    printf 'site with a trailing space\n' > "$WORKSPACE/site /index.html"
    printf 'dist/\n!dist/**/traefik\nsite/\nsite /\nC:/not-context\n' > "$WORKSPACE/.dockerignore"
    printf '# syntax=docker/dockerfile:1\nFROM scratch\nCOPY ./dist/linux/amd64/traefik /\nCOPY site/index.html /\nCOPY ["site /index.html", "/index.html"]\n' > "$WORKSPACE/Dockerfile"
    struo --format json lint image |
      jq -c '[.findings[] | select(.rule_id == "missing_copy_source") | .location.line]' || return
    for exception in '!**/index.html' './!site/index.html' '!site /' '!^site/**/index.html'; do
      printf 'dist/\n!dist/**/traefik\nsite/\n%s\n' "$exception" > "$WORKSPACE/.dockerignore"
      struo --format json lint image |
        jq -c '[.findings[] | select(.rule_id == "missing_copy_source") | .location.line]' || return
    done
  }

  It 'keeps a generated binary re-included without staging unrelated ignored directories'
    When call lint_context_with_negation
    The status should be success
    The line 1 of stdout should equal '[4]'
    The line 2 of stdout should equal '[]'
    The line 3 of stdout should equal '[]'
    The line 4 of stdout should equal '[]'
    The line 5 of stdout should equal '[]'
  End
End

Describe 'Dockerfile default builder'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  docker_unavailable() {
    ! command -v docker >/dev/null 2>&1 || ! docker info >/dev/null 2>&1
  }

  build_native_image_with_default_builder() {
    cp "$REPO_ROOT/crates/struo-frontend/prelude/examples/dockerfile-image-instructions/Dockerfile" "$WORKSPACE/Dockerfile"
    cp "$REPO_ROOT/crates/struo-frontend/prelude/examples/dockerfile-image-instructions/message.txt" "$WORKSPACE/message.txt"
    export DOCKER_CONFIG="${DOCKER_CONFIG:-$SPEC_ORIGINAL_HOME/.docker}"
    unset BUILDX_BUILDER
    test ! -e "$WORKSPACE/struo.toml" || return
    struo --format json build image | jq -e '.status == "completed"' || return
    test -s "$WORKSPACE/.struo/out/image/image.docker.tar"
  }

  It 'builds a discovered image without configuring a builder'
    Skip if 'Docker is unavailable' docker_unavailable
    When call build_native_image_with_default_builder
    The status should be success
    The stdout should include 'true'
  End
End

Describe 'Dockerfile image layer caches'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  docker_builder_unconfigured() {
    [ -z "${STRUO_DOCKER_TEST_BUILDER:-}" ]
  }

  build_image_expect_cache() {
    result="$(struo --format json build image)" || return
    printf '%s\n' "$result"
    [ "$(printf '%s' "$result" | jq -r '.cache')" = "$1" ]
  }

  build_and_restore_images() {
    cp -R "$REPO_ROOT/crates/struo-frontend/prelude/examples/dockerfile-image-layer-cache/." "$WORKSPACE/"
    export DOCKER_CONFIG="${DOCKER_CONFIG:-$SPEC_ORIGINAL_HOME/.docker}"
    cat > "$WORKSPACE/struo.toml" <<EOF_MANIFEST
[[target]]
name = "base_image"
kind = "dockerfile_image"
srcs = ["Dockerfile", "message.txt"]
[target.attrs]
execution_mode = "buildkit"
builder = "$STRUO_DOCKER_TEST_BUILDER"
cacheable = true
platform = "linux/arm64"
export_cache = true
pull = false
network = "none"

[[target]]
name = "image"
kind = "dockerfile_image"
srcs = ["context.Dockerfile", "message.txt"]
[target.dependencies]
caches = ["base_image"]
[target.attrs]
execution_mode = "buildkit"
dockerfile = "context.Dockerfile"
builder = "$STRUO_DOCKER_TEST_BUILDER"
cacheable = true
platform = "linux/arm64"
pull = false
network = "none"
EOF_MANIFEST
    build_image_expect_cache miss || return
    test -s "$WORKSPACE/.struo/out/base_image/layer-cache/index.json" || return
    test -s "$WORKSPACE/.struo/out/image/image.docker.tar" || return
    rm -rf "$WORKSPACE/.struo/out"
    build_image_expect_cache hit || return
    test -s "$WORKSPACE/.struo/out/base_image/layer-cache/index.json" || return
    test -s "$WORKSPACE/.struo/out/image/image.docker.tar" || return
    printf 'changed source\n' > "$WORKSPACE/message.txt"
    build_image_expect_cache miss || return
    layers="$(tar -xOf "$WORKSPACE/.struo/out/image/image.docker.tar" manifest.json | jq -r '.[0].Layers[]')" || return
    for layer in $layers; do
      members="$(tar -xOf "$WORKSPACE/.struo/out/image/image.docker.tar" "$layer" | tar -tf -)" || return
      if printf '%s\n' "$members" | grep -E '(^|/)\.struo(/|$)'; then
        return 1
      fi
    done
  }

  It 'imports declared layers and restores the archive and cache after output deletion'
    Skip if 'set STRUO_DOCKER_TEST_BUILDER to a container or remote builder' docker_builder_unconfigured
    When call build_and_restore_images
    The status should be success
    The stdout should include '"cache":"miss"'
    The stdout should include '"cache":"hit"'
  End
End

Describe 'Dockerfile instruction actions'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  instruction_builder_unconfigured() {
    [ -z "${STRUO_DOCKER_TEST_BUILDER:-}" ]
  }

  build_instruction_image() {
    result="$(struo --format json build image)" || return
    printf '%s\n' "$result"
    [ "$(printf '%s' "$result" | jq -r '.cache')" = "$1" ]
  }

  restore_and_invalidate_instructions() {
    export PATH="/usr/bin:$PATH"
    export DOCKER_CONFIG="${DOCKER_CONFIG:-$SPEC_ORIGINAL_HOME/.docker}"
    cat > "$WORKSPACE/Dockerfile" <<'EOF_RECIPE'
FROM alpine:3.24.2@sha256:294b683cb724975bec92580e1e685676bd4b50bda910ddb8c51d4cabeaec77e6 AS base
WORKDIR /app
COPY early.txt /app/early.txt
RUN cat early.txt > built.txt
FROM base AS fork
COPY late.txt /app/late.txt
RUN test "$(stat -c %Y built.txt)" -gt 0 && cat built.txt late.txt > result.txt
FROM scratch
COPY --from=fork /app/result.txt /result.txt
CMD ["/result.txt"]
EOF_RECIPE
    printf 'early\n' > "$WORKSPACE/early.txt"
    printf 'late\n' > "$WORKSPACE/late.txt"
    cat > "$WORKSPACE/struo.toml" <<EOF_MANIFEST
[[target]]
name = "image"
kind = "dockerfile_image"
srcs = ["Dockerfile", "early.txt", "late.txt"]
[target.attrs]
builder = "$STRUO_DOCKER_TEST_BUILDER"
platform = "linux/arm64"
cacheable = true
pull = false
network = "none"
EOF_MANIFEST
    build_instruction_image miss || return
    test -s "$WORKSPACE/.struo/out/image/instructions/4/image/index.json" || return
    rm -rf "$WORKSPACE/.struo/out"
    build_instruction_image hit || return
    test -s "$WORKSPACE/.struo/out/image/instructions/4/image/index.json" || return
    printf 'changed late source\n' > "$WORKSPACE/late.txt"
    build_instruction_image miss || return
    latest_log="$(ls -t "$(struo_log_dir)"/*.log | head -1)"
    jq -s -e 'any(.[]; .fields.identifier == "image:4:run" and .fields.cache == "hit")' "$latest_log" >/dev/null || return
    jq -s -e 'any(.[]; .fields.identifier == "image:6:copy" and .fields.cache == "miss")' "$latest_log" >/dev/null || return
    layer="$(tar -xOf "$WORKSPACE/.struo/out/image/image.docker.tar" manifest.json | jq -r '.[0].Layers[-1]')" || return
    content="$(tar -xOf "$WORKSPACE/.struo/out/image/image.docker.tar" "$layer" | tar -xOf - result.txt)" || return
    [ "$content" = "$(printf 'early\nchanged late source')" ] || return
    struo --format json lint image || return
  }

  It 'restores instruction snapshots and reuses the prefix when a later source changes'
    Skip if 'set STRUO_DOCKER_TEST_BUILDER to a container or remote builder' instruction_builder_unconfigured
    When call restore_and_invalidate_instructions
    The status should be success
    The stdout should include '"cache":"hit"'
    The stdout should include '"status":"completed"'
  End

  dockerignore_edit_keeps_context_free_steps() {
    export PATH="/usr/bin:$PATH"
    export DOCKER_CONFIG="${DOCKER_CONFIG:-$SPEC_ORIGINAL_HOME/.docker}"
    cat > "$WORKSPACE/Dockerfile" <<'EOF_RECIPE'
FROM alpine:3.24.2@sha256:294b683cb724975bec92580e1e685676bd4b50bda910ddb8c51d4cabeaec77e6
RUN echo built > /built.txt
COPY early.txt /early.txt
EOF_RECIPE
    printf 'early\n' > "$WORKSPACE/early.txt"
    printf 'README.md\n' > "$WORKSPACE/.dockerignore"
    cat > "$WORKSPACE/struo.toml" <<EOF_MANIFEST
[[target]]
name = "cached_image"
kind = "dockerfile_image"
[target.attrs]
builder = "$STRUO_DOCKER_TEST_BUILDER"
platform = "$(docker buildx inspect "$STRUO_DOCKER_TEST_BUILDER" | awk -F': *' '/^Platforms:/ { split($2, p, ","); sub(/\*$/, "", p[1]); print p[1]; exit }')"
cacheable = true
pull = false
network = "none"
EOF_MANIFEST
    struo --format json build cached_image >/dev/null || return
    printf 'docs/\n' >> "$WORKSPACE/.dockerignore"
    struo --format json build cached_image >/dev/null || return
    latest_log="$(ls -t "$(struo_log_dir)"/*.log | head -1)"
    jq -s -c '[.[] | select((.fields.identifier // "") | test("^cached_image:[0-9]+:")) | [.fields.identifier, .fields.cache]] | sort' "$latest_log"
  }

  It 'keeps instructions that read no context files cached when .dockerignore changes'
    Skip if 'set STRUO_DOCKER_TEST_BUILDER to a container or remote builder' instruction_builder_unconfigured
    When call dockerignore_edit_keeps_context_free_steps
    The status should be success
    The stdout should include '["cached_image:1:from","hit"]'
    The stdout should include '["cached_image:2:run","hit"]'
    The stdout should include '["cached_image:3:copy","miss"]'
  End
End
