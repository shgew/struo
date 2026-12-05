
def _seed(ctx):
    return {"attrs": {"_default_test_roots": ["ready"]}, "deferred": [defer_graph(key = "ready", after = [], implementation = "discover", promises = {"ready": "catalog"})]}

def discover(ctx):
    return {"targets": [
        {"name": "ready", "kind": "catalog", "attrs": {"_default_test_roots": ["first", "second"]}},
        {"name": "first", "kind": "suite", "attrs": {"payload": "x" * 1048576}},
        {"name": "second", "kind": "suite", "attrs": {"payload": "y" * 1048576}},
    ]}

def _test(ctx):
    run_action(argv = ["/bin/sh", "-c", "printf ran >> executed"], cacheable = False)
    return {}

suite = target_kind(attrs = [attr("payload", "string")], capabilities = [capability("test", ["default"])], impl = _test)
catalog = target_kind(attrs = [attr("_default_test_roots", "list<string>", configurable = False)])
project = target_kind(attrs = [attr("_default_test_roots", "list<string>", configurable = False)], resolver = _seed)
