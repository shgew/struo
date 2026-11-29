# Reproduce the adapter subprocess trial

Use Python 3.12.3 and the pinned packages from the parent benchmark. Start
with the adapter at revision `667fb3c5a03e3dbc88f11ef3194fa9ccc215561d`.
Extract the Python script between the triple-quote delimiters into `before.py`
next to `run.py`. Apply `candidate.patch.gz` to a checkout of that revision
and extract the same function into `after.py`. Run `taskset -c 0-7 python run.py`
in a disposable copy of this directory; the script overwrites `stage-samples.jsonl`.

Exact extracted script SHA-256s:

- Before: `0dc2d6d560406cca795d3e4d6820c5eec333b3dd3af57ce14fac765078d2a55f`
- After: `7a955a43174f91e62f13b21838c36f54c26eb49b88c7b7260280aa14d938e67a`
