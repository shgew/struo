import json
import os
import platform
import random
import subprocess
import sys
import time


def get(*argv):
    return subprocess.check_output(argv, text=True).strip()


base, = sys.argv[1:]
dev = get("xcode-select", "-p")
compiler = get("xcrun", "--sdk", "macosx", "--find", "swiftc")
sdk = get("xcrun", "--sdk", "macosx", "--show-sdk-path")
link_path = os.path.dirname(get("xcrun", "--find", "ld")) + ":/usr/bin:/bin"
print(json.dumps(dict(base=base, xcode=get("xcodebuild", "-version"),
                      host=platform.platform(), compiler=compiler, sdk=sdk,
                      link_path=link_path, seed=147)))
rng = random.Random(147)
for explicit in (False, True):
    selected = dev + "/Toolchains/XcodeDefault.xctoolchain/usr/bin/swiftc" if explicit else compiler
    for ambient_sdk in (None, sdk, "/nonexistent-sdk"):
        identity = dict(os.environ, SWIFT_DETERMINISTIC_HASHING="1")
        identity.pop("DEVELOPER_DIR", None)
        identity.pop("SDKROOT", None)
        if explicit:
            identity["DEVELOPER_DIR"] = dev
        if ambient_sdk:
            identity["SDKROOT"] = ambient_sdk
        adapter = dict(identity, SDKROOT=sdk, PATH=link_path)
        for round_number in range(21):
            order = ["identity", "adapter"]
            rng.shuffle(order)
            pair = {}
            for arm in order:
                start = time.perf_counter_ns()
                result = subprocess.run([selected, "--version"], capture_output=True,
                                        env={"identity": identity, "adapter": adapter}[arm])
                elapsed = time.perf_counter_ns() - start
                pair[arm] = dict(ns=elapsed, status=result.returncode,
                                 stdout=result.stdout.decode(), stderr=result.stderr.decode())
            if round_number:
                print(json.dumps(dict(explicit=explicit, ambient_sdk=ambient_sdk,
                                      round=round_number, order=order, **pair)))
