#!/usr/bin/env python3
"""Describe retained graph payloads after profiling without exporting their values."""
import collections
import hashlib
import json
from pathlib import Path

OUT = Path(__file__).resolve().parent
WORK = Path('/home/user/helix-benchmark-state/work')
result = {}
encode = lambda value: json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()
for name in ['resolution.json', 'deferred-graph.json']:
    path = WORK / '.struo' / name
    data = path.read_bytes()
    value = json.loads(data)
    attrs, fields = collections.Counter(), collections.Counter()
    for target in value['graph']:
        for key, field in target.items():
            fields[key] += len(encode(field))
        for key, attr in target.get('attrs', {}).items():
            attrs[key] += len(encode(attr))
    result[name] = dict(
        bytes=len(data), sha256=hashlib.sha256(data).hexdigest(),
        targets=len(value['graph']),
        reencoded_part_bytes={key: len(encode(part)) for key, part in value.items()},
        reencoded_target_field_bytes=dict(fields.most_common()),
        reencoded_attribute_value_bytes=dict(attrs.most_common(15)))
    repeated = {}
    for field in ['deferred', 'definition_deps']:
        values = [target[field] for target in value['graph'] if field in target]
        encoded = collections.Counter(encode(field_value) for field_value in values)
        repeated[field] = dict(occurrences=len(values), unique_values=len(encoded),
                               total_bytes=sum(len(payload) * count for payload, count in encoded.items()),
                               unique_payload_bytes=sum(map(len, encoded)))
    result[name]['equal_payload_inventory'] = repeated
result['scope'] = 'Post-revert cache inventory, not per-round snapshots; reencoded sizes use compact Python JSON, not Rust allocation measurements'
(OUT / 'graph-inventory.json').write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result, indent=2))
