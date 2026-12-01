"""Screen encoder settings in one pinned ELF; not a CAS benchmark."""

import argparse
import csv
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import time


VARIANTS = {
    "level1": ("--single-thread", "-1"),
    "no-literals": ("--single-thread", "-1", "--no-compress-literals"),
    "fast1": ("--single-thread", "--fast=1"),
    "match6": ("--single-thread", "-1", "--zstd=mml=6"),
    "two-workers": ("-T2", "-B1M", "-1"),
}


def timed(argv):
    start = time.perf_counter_ns()
    subprocess.run(argv, check=True)
    return time.perf_counter_ns() - start


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--job-sizes", action="store_true", help="screen three-worker job sizes at level 1")
    args = parser.parse_args()
    variants = ({size: ("-T3", "-B" + size, "-1") for size in ("512K", "1M", "2M", "4M")}
                if args.job_sizes else VARIANTS)
    with args.source.open("rb") as source:
        print(f"ELF SHA-256: {hashlib.file_digest(source, 'sha256').hexdigest()}", file=sys.stderr)
    print(subprocess.check_output(["zstd", "--version"], text=True).strip(), file=sys.stderr)
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(("round", "variant", "encode_ns", "decode_ns", "encoded_bytes"))
    with tempfile.TemporaryDirectory(dir=args.scratch) as scratch:
        encoded = Path(scratch) / "output.zst"
        decoded = Path(scratch) / "decoded"
        keys = list(variants)
        for round_number in range(25):
            shift = (round_number // 2) % len(keys)
            order = (keys[shift:] + keys[:shift])[::(-1) ** round_number]
            for variant in order:
                encode = timed([
                    "zstd", "-q", "--no-check", "--no-asyncio", *variants[variant],
                    str(args.source), "-o", str(encoded),
                ])
                decode = timed([
                    "zstd", "-qd", "--no-asyncio", "--no-sparse", "--single-thread",
                    str(encoded), "-o", str(decoded),
                ])
                subprocess.run(["cmp", args.source, decoded], check=True)
                if round_number:
                    writer.writerow((round_number, variant, encode, decode, encoded.stat().st_size))
                encoded.unlink()
                decoded.unlink()


if __name__ == "__main__":
    main()
