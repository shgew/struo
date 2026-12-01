import datetime
import json
import os
import pathlib
import socket
import subprocess
import sys
import time

root = pathlib.Path('/workspace/amp/repo')
phase = sys.argv[1]
results = root / 'target/perf-evidence' / f'journal-control-{phase}'
results.mkdir()
binary = root / 'target/release/struo'
sock = '/tmp/struo-ct-86bbeef5803f-c64066d7fde83063dd2d50eb.sock'
command = [str(binary), 'build', 'cargo_helix_term_bin_hx', '--quiet']

def run(argv, label):
    with (results / f'{label}.stdout').open('wb') as out, (results / f'{label}.stderr').open('wb') as err:
        start = time.perf_counter()
        subprocess.run(argv, stdout=out, stderr=err, check=True)
        return time.perf_counter() - start

def query(since=None):
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(15)
        client.connect(sock)
        client.sendall((json.dumps({'command': 'barrier', 'since': since}) + '\n').encode())
        client.shutdown(socket.SHUT_WR)
        response = json.loads(client.makefile().readline())
        assert 'error' not in response, response
        return response['snapshot']

run(command, 'seed')
samples = []
for trial in range(1, 4):
    before = query()
    for edit in range(2):
        run(['sh', '-c', "printf '\\n// journal comparison " + phase + ' ' + str(trial) + ' ' + str(edit) + "\\n' >> helix-core/src/lib.rs"], f'edit-{trial}-{edit}')
        run(['cargo', 'build', '--locked', '--quiet', '-p', 'helix-term', '--bin', 'hx'], f'cargo-{trial}-{edit}')
    after = query(before['position'])
    known = after['source_changes'] is not None
    assert known == (phase == 'after'), (phase, trial, known)
    if known:
        assert 'helix-core/src/lib.rs' in after['source_changes']
    seconds = run(command, f'struo-{trial}')
    logs = pathlib.Path(os.environ['XDG_STATE_HOME']) / 'struo/logs'
    log = max(logs.glob('*.log'), key=lambda p: p.stat().st_mtime_ns)
    data = log.read_bytes()
    (results / f'struo-{trial}.log').write_bytes(data)
    reused = b'reused the derived graph' in data
    samples.append({'trial': trial, 'seconds': seconds, 'source_events': after['position']['source_generation'] - before['position']['source_generation'], 'known_paths': len(after['source_changes']) if known else None, 'source_edit_reported': known and 'helix-core/src/lib.rs' in after['source_changes'], 'graph_reused': reused})
    (results / f'snapshot-{trial}.json').write_text(json.dumps({'before': before, 'after': after}, indent=2) + '\n')
    print(phase, samples[-1], flush=True)
(results / 'samples.json').write_text(json.dumps({'phase': phase, 'date': datetime.datetime.now(datetime.timezone.utc).isoformat(), 'samples': samples}, indent=2) + '\n')
