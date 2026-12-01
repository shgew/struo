# Lazy scoped prelude reuse

Linux optimized release, `0f403a5c` versus the same revision plus the patch
in [raw.tar.gz](raw.tar.gz). The raw archive contains the pinned tool and
binary identities, samples, direct-build logs, untimed GDB call counts,
patch and verification logs. The earlier [nonblocking trial](../2026-11-29-nonblocking-prelude-reuse/)
retains the version with an unconditional mutex attempt.

Both experiments used 20 alternating pairs per scenario. Values are ms,
median / exploratory nearest-rank p95; the last columns compare paired
candidate minus baseline times. Native tools are ShellSpec 0.28.1, `/bin/sh`,
and Ninja 1.13.2 respectively. zlib was pinned at `51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf`.

| Scenario | Baseline | Candidate | Native | Paired median | Wins |
| --- | ---: | ---: | ---: | ---: | ---: |
| ShellSpec no change | 27.94 / 28.98 | 23.91 / 25.69 | 126.40 / 128.09 | −3.973 | 20/20 |
| ShellSpec warm edit | 158.01 / 159.62 | 153.92 / 156.25 | 127.27 / 128.46 | −4.224 | 20/20 |
| Annotated script no change | 7.87 / 8.36 | 7.96 / 8.33 | 0.57 / 0.59 | −0.015 | 10/20 |
| Annotated script warm edit | 8.98 / 9.48 | 8.91 / 9.37 | 0.52 / 0.58 | −0.148 | 13/20 |
| Direct C no change | 3.27 / 3.61 | 3.38 / 3.58 | 0.80 / 0.98 | +0.121 | 6/20 |
| Direct C++ comment edit | 210.94 / 214.07 | 211.59 / 215.26 | 198.58 / 201.45 | +0.216 | 8/20 |
| Direct C semantic edit | 48.73 / 50.35 | 48.58 / 50.23 | 25.78 / 27.11 | +0.331 | 9/20 |

An identical-binary direct C control gave paired median shifts of −0.223,
−1.104 and −0.313 ms, with pair ranges of −0.743 to +0.426, −5.268 to +5.761,
and −2.017 to +2.212 ms, respectively. The candidate shifts are comparable
to this noise, not proof of equivalence. Ninja remained faster in all direct
C lanes, and native ShellSpec remained faster after an edit. All 360 timed
direct builds passed action-count, artifact and linked-output checks across
the candidate and identical-binary runs. The shell harness checked test
reports, logs and script cache outcomes.

One separate edited ShellSpec invocation per binary reduced `compile_prelude`
calls from four to two under GDB. The initial execution compile and the
metadata compile remained; two later execution compiles were omitted. This
was not part of the timed runs. A direct C no-op with a valid receipt avoids
the execution constructor; when the constructor does run without prior
scoped metadata, the new path checks the uninitialized cache and does not
attempt the mutex or compare source bytes.
