#!/usr/bin/env python3
"""Summarize sampled user CPU separately from unprofiled elapsed times."""
from collections import Counter
import gzip
import json
from pathlib import Path
import re
import statistics

HERE = Path(__file__).resolve().parent


def cpu(path):
    inclusive = Counter()
    exclusive = Counter()
    total = 0
    stacks = []
    for block in path.read_text().strip().split('\n\n'):
        lines = block.splitlines()
        match = re.search(r':\s+(\d+) cpu-clock:u:', lines[0])
        if not match:
            continue
        period = int(match[1])
        frames = []
        for line in lines[1:]:
            frame = re.match(r'\s+[a-f0-9]+ (.*?)(?:\+0x[a-f0-9]+)? \(.*\)$', line)
            if frame:
                frames.append(re.sub(r'\[[a-f0-9]{8,}\]', '', frame[1]))
        if not frames:
            continue
        total += period
        stacks.append((period, frames))
        exclusive[frames[0]] += period
        for frame in set(frames):
            inclusive[frame] += period
    groups = {
        'apply_expansion': ['::DeferredState>::apply_expansion'],
        'BuildState_new': ['::BuildState>::new'],
        'validate_graph': ['::workspace_validator::validate_graph'],
        'extend_reachable': ['::deferred::extend_reachable'],
        'gather_inputs': ['::deferred_inputs::gather'],
        'evaluate_expansion': ['::deferred_cache::evaluate'],
        'analysis_memo': ['::AnalysisMemo>::read', '::AnalysisMemo>::write'],
        'resource_pool': ['^(?:<)?struo_core::resources::(?:pool|queue)::'],
        'logging': ['tracing_subscriber::', 'tracing_core::', 'tracing::'],
        'canonicalization': ['::canonicalize'],
        'materialization_footprints': ['::materialization::paths::footprint'],
        'decompression': ['ZSTD_', 'HUF_', 'FSE_'],
        'starlark': ['starlark::', 'starlark_map::'],
        'dependency_inputs': ['::BuildState>::dependency_inputs', '::BuildState>::read_dependency'],
        'cached_lookup': ['::lookup_cached'],
        'materialization': ['::materialize_'],
    }
    result = dict(sampled_user_cpu_seconds=total / 1e9, sample_count=len(stacks))
    def matches(frame, key):
        return bool(re.search(key, frame)) if key.startswith('^') else key in frame
    result['inclusive_groups'] = {
        group: dict(seconds=sum(p for p, fs in stacks if any(matches(f, k) for f in fs for k in keys)) / 1e9,
                    percent=100 * sum(p for p, fs in stacks if any(matches(f, k) for f in fs for k in keys)) / total)
        for group, keys in groups.items()
    }
    result['top_inclusive_struo'] = [(f, round(p / 1e9, 4), round(100*p/total, 3))
                                     for f, p in sorted(inclusive.items(), key=lambda item: (-item[1], item[0])) if 'struo' in f][:45]
    result['top_exclusive'] = [(f, round(p / 1e9, 4), round(100*p/total, 3))
                               for f, p in sorted(exclusive.items(), key=lambda item: (-item[1], item[0]))[:25]]
    return result


def events(path):
    counts = Counter()
    waits = []
    messages = Counter()
    for log in path.glob('struo-logs/*.gz'):
        for line in gzip.open(log, 'rt'):
            row = json.loads(line)
            fields = row.get('fields', {})
            message = fields.get('message')
            messages[message] += 1
            if message == 'resource request queued':
                counts[fields['request_memory_bytes']] += 1
            if message == 'resource request acquired':
                waits.append(fields['waited_ms'])
    return dict(reservations=dict(counts), acquired=len(waits), positive_waits=sum(w > 0 for w in waits),
                summed_wait_ms=sum(waits), max_wait_ms=max(waits, default=0),
                materializations=messages['materializing fresh directory snapshot privately'])


if __name__ == '__main__':
    result = dict(timing={}, profiles={})
    for memo in [False, True]:
        name = 'memo' if memo else 'fresh'
        observations = [json.loads(p.read_text()) for p in sorted((HERE / 'raw').glob(f'r*-{name}/sample.json'))]
        elapsed = [o['seconds'] for o in observations]
        combined = [o['seconds'] + o['restore_seconds'] for o in observations]
        result['timing'][name] = dict(n=len(elapsed), seconds=elapsed, median=statistics.median(elapsed),
                                     minimum=min(elapsed), maximum=max(elapsed),
                                     median_restore_plus_build=statistics.median(combined))
        path = HERE / 'raw' / ('profile-v2-' + name)
        result['profiles'][name] = cpu(path / 'demangled-stacks.txt')
        result['profiles'][name]['events'] = events(path)
    path = HERE / 'raw/profile-confirm-memo'
    if (path / 'demangled-stacks.txt').exists():
        result['profiles']['memo_confirmation'] = cpu(path / 'demangled-stacks.txt')
        result['profiles']['memo_confirmation']['events'] = events(path)
    (HERE / 'analysis.json').write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps(result, indent=2))
