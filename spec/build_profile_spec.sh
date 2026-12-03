#shellcheck shell=bash

Describe 'build profiles'
  BeforeEach 'setup_workspace'
  AfterEach 'cleanup_workspace'

  validate_build_trace() {
    jq -e '
      def timed: (.ts | type == "number" and . >= 0);
      def window: .ph == "X" and timed and (.dur | type == "number" and . >= 0);
      def finishes_at: .ts + .dur;
      def instant: .ph == "i" and timed;
      def metadata:
        .args | .target == "profile_demo"
        and .action_id != null
        and (.kind | type == "string" and length > 0)
        and (.attempt | type == "number" and . >= 1);
      def action($name; $event):
        select(.cat == "action" and .name == $event and .args.identifier == $name);

      .traceEvents as $events
      | if all(["startup", "graph_discovery", "graph_loading", "analysis",
                "receipt_validation", "finalize"][];
          . as $phase | any($events[]; .cat == "phase" and .name == $phase and window))
        then . else error("missing a phase duration") end
      | if all(["producer", "consumer", "independent"][];
          . as $name
          | any($events[] | action($name; "execution");
              . as $execution | window and metadata
              and any($events[] | action($name; "ready");
                instant and .args.action_id == $execution.args.action_id and .ts <= $execution.ts)
              and any($events[] | action($name; "admission");
                instant and .args.action_id == $execution.args.action_id and .ts <= $execution.ts)
              and any($events[] | action($name; "output_capture");
                window and .args.action_id == $execution.args.action_id and .ts >= ($execution | finishes_at))
              and any($events[] | action($name; "completed");
                instant and metadata and .args.cache == "miss"
                and .args.action_id == $execution.args.action_id
                and .ts >= ($execution | finishes_at))))
        then . else error("missing a cold action execution or completion") end
      | first($events[] | action("producer"; "execution")) as $producer
      | first($events[] | action("consumer"; "execution")) as $consumer
      | first($events[] | action("independent"; "execution")) as $independent
      | [$events[] | select(.cat == "dependency" and .args.edge_kind == "input")] as $edges
      | if ([$producer, $consumer, $independent] | map(.args.action_id) | unique | length) != 3
        then error("distinct actions share an action ID") else . end
      | ($producer | finishes_at) <= $consumer.ts
        and any($edges[];
          instant and .args.action_id == $consumer.args.action_id
          and .args.producer_available_at_us >= ($producer | finishes_at)
          and .args.producer_available_at_us <= .ts and .ts <= $consumer.ts
          and (.args.producer_action_ids | type == "array" and index($producer.args.action_id) != null))
        and all($edges[];
          .args.action_id != $independent.args.action_id
          and (.args.producer_action_ids | index($independent.args.action_id) == null))
    ' "$1" >/dev/null
  }

  compare_profiled_and_plain_builds() {
    local fixture="$REPO_ROOT/fixtures/build_profile" plain="$SPEC_ROOT/plain"
    local outputs=.struo/out/profile_demo
    mkdir -p "$plain" "$SPEC_ROOT/plain-cache" || return
    cp -R "$fixture/." "$WORKSPACE/" || return
    cp -R "$fixture/." "$plain/" || return

    STRUO_CACHE_PROVIDER=local struo build profile_demo --profile "$SPEC_ROOT/trace.json" --quiet >/dev/null || return
    STRUO_CACHE_PROVIDER=local XDG_CACHE_HOME="$SPEC_ROOT/plain-cache" \
      "$STRUO_BIN" -C "$plain" build profile_demo --quiet >/dev/null || return

    cmp "$fixture/input.txt" "$WORKSPACE/$outputs/product.txt" || return
    cmp "$plain/$outputs/product.txt" "$WORKSPACE/$outputs/product.txt" || return
    cmp "$plain/$outputs/independent.txt" "$WORKSPACE/$outputs/independent.txt" || return
    validate_build_trace "$SPEC_ROOT/trace.json" || return

    rm -rf "$WORKSPACE/.struo" || return
    STRUO_CACHE_PROVIDER=local struo build profile_demo --profile "$SPEC_ROOT/restored.json" --quiet >/dev/null || return
    cmp "$fixture/input.txt" "$WORKSPACE/$outputs/product.txt" || return
    jq -e 'any(.traceEvents[]; .cat == "action" and .name == "cache_restore"
      and .ph == "X" and .dur >= 0 and .args.cache == "hit")' "$SPEC_ROOT/restored.json" >/dev/null
  }

  profile_multiple_roots() {
    cp -R "$REPO_ROOT/fixtures/build_profile/." "$WORKSPACE" || return
    printf '\n[[target]]\nname = "another_profile_demo"\nkind = "profile_fixture"\n' >>"$WORKSPACE/struo.toml" || return
    STRUO_CACHE_PROVIDER=local struo build --all --profile "$SPEC_ROOT/roots.json" --quiet >/dev/null || return
    jq -e '
      [.traceEvents[]
        | select(.cat == "dependency" and .args.edge_kind == "input")
        | .args.target] | unique == ["another_profile_demo", "profile_demo"]
    ' "$SPEC_ROOT/roots.json" >/dev/null
  }

  It 'exports timed build phases and actual action dependencies without changing products'
    When call compare_profiled_and_plain_builds
    The status should be success
  End

  It 'exports dependency edges for every root in a shared build session'
    When call profile_multiple_roots
    The status should be success
  End
End
