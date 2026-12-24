# Small allocation and remote free verification

Base 14d8f39 with the new allocator stress probe, mimalloc d47fc76a,
macOS arm64, Rust 1.100.1 stable, default features, release mode.
Run one case per process. All sizes below are bytes with alignment 16.

```sh
MI_PROBE_SIZE=73 MI_PROBE_WORKERS=4 MI_PROBE_CONTIGUOUS=1 MI_PROBE_BATCH=0 MI_PROBE_ROUNDS=8 \
cargo test --locked --release -p rustfs-mimalloc --test allocator_stress -- \
  --ignored --exact page_refill_and_remote_free_probe --nocapture
```

Each round holds 131,072 blocks on one private heap. The owner checks
alignment, non-overlap, distinct payload patterns and whole-heap live
counts before any frees. Pages count occupied mimalloc areas, not OS
pages. A cached thread context alone missed pages in a preliminary walk.
The 63 processes completed 780 rounds (102,236,160 allocations).
No integrity check failed in the whole-heap matrix.

## Original allocation and release baseline

Three processes per size and worker count, eight rounds each. Allocation
times include pointer recording, exclude touching and checking payloads,
and use the four-worker runs. Cold is the median first round, warm is
the median of the other 21 rounds. A remote worker frees every Nth block.
Each free sample times 32 calls including pointer lookup, excluding
thread startup, barrier wait and transfer. Each round has 4096 samples.
Reported p99 is the median of warm round p99s, not a single-call percentile.
The empty timer p99 was about 42 ns, so short batches have limited resolution.

| Size | Pages at first fill | Cold ns/block | Warm ns/block | Local p99 ns | 1 remote p99 ns | 4 remote p99 ns |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 33 | 3.88 | 2.33 | 84 | 500 | 12625 |
| 73 | 161 | 11.57 | 3.23 | 208 | 417 | 3250 |
| 128 | 257 | 18.97 | 4.69 | 334 | 459 | 2500 |
| 512 | 1024 | 26.97 | 5.95 | 500 | 875 | 5833 |

An independent four-worker comparison used three pairs of fresh processes
per size, interleaved first, contiguous second. Contiguous assigns each
worker a range of allocation indices. Actual address adjacency is not
guaranteed. Peak RSS increases come from the first matrix, relative to
the process RSS before the allocation loop.

| Size | Interleaved p99 ns | Contiguous p99 ns | Local peak MiB | 1 remote peak MiB | 4 remote peak MiB |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 10584 | 625 | 2.09 | 2.14 | 2.27 |
| 73 | 8500 | 1209 | 10.17 | 10.22 | 10.39 |
| 128 | 3875 | 1167 | 16.23 | 16.28 | 16.47 |
| 512 | 6291 | 1416 | 95.31 | 95.38 | 95.53 |

The direction held in each pair. Absolute timings varied, especially for
73-byte blocks. Prefer measuring range-based ownership in the application
before changing the allocator. This test cannot separate cache locality
from shared page contention or establish a production speedup.

## Retention

One 100-round process per mode with 512-byte blocks and 64 MiB requested
per round. All figures are MiB above baseline. RSS is sampled after
joining workers. Idle is 250 ms later. Forced collection uses
`heap.collect(true)`. The native macOS current_commit field reports
physical footprint on this host, a separate metric from resident size.

| Remote workers | RSS 1 | RSS 10 | RSS 50 | RSS 100 | Idle RSS | Forced RSS | Live footprint 100 | Forced footprint |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 64.52 | 95.33 | 95.36 | 95.36 | 95.36 | 95.36 | 95.38 | 0.56 |
| 1 | 64.55 | 95.39 | 95.48 | 95.52 | 95.48 | 95.48 | 95.5 | 0.69 |
| 4 | 64.56 | 95.47 | 95.48 | 95.48 | 95.48 | 95.48 | 95.5 | 0.69 |

RSS flattened within this run but remained elevated after collection.
Footprint dropped close to baseline. Neither observation proves leak
freedom or predicts Linux reclamation. Repeat under a sustained mixed
workload and track both memory and tail latency before enabling any
periodic forced collection.

## Follow-up P0 — remote free ownership

Use the same probe command above. MI_PROBE_CONTIGUOUS and MI_PROBE_BATCH
now default to 1. Set both to 0 for the original interleaved scalar free.
The probe partitions indices. The library does not create workers or
reorder application frees. The batch method selects sized or general free
once for the iterator using the native sized-aligned rule.

On macOS arm64 each row ran in the order A B C C B A with four workers.
Pairs below are the two process medians of seven warm round p99s in ns per
32 frees. A is interleaved scalar, B contiguous scalar, C contiguous batch.
These measurements preceded the cached small allocation change.

| Size | A | B | C |
| ---: | ---: | ---: | ---: |
| 16 | 14042 / 17500 | 959 / 917 | 584 / 584 |
| 73 | 8292 / 2792 | 875 / 1250 | 834 / 834 |
| 128 | 4375 / 4083 | 875 / 875 | 875 / 1000 |
| 512 | 6916 / 5333 | 1375 / 1375 | 1375 / 1375 |

Contiguous ranges consistently had lower observed tails. The interleaved
control drifted by more than 5% in all four cases, so no stable percentage
gain is claimed. B versus C shows why the ordering benefit cannot be
attributed solely to the batch API.

## Follow-up P1 — cached small allocations

The specialized path checks normal alignment and the native size limit.
Large and over-aligned layouts retain separate fallbacks. The zeroed
variant uses the corresponding native zeroed function. In a local ABBA
run, A was the previous cached allocation path and B the small path.
Each process used 24 rounds with owner frees. Values are the lower median
of the last 20 allocation loops, ns/block including address storage.

| Size | A1 | B1 | B2 | A2 |
| ---: | ---: | ---: | ---: | ---: |
| 16 | 1.72 | 1.38 | 1.65 | 2.14 |
| 73 | 2.64 | 2.52 | 2.16 | 2.65 |
| 128 | 3.92 | 4.04 | 3.80 | 4.10 |
| 512 | 6.31 | 5.82 | 6.15 | 6.39 |

The 16-byte control failed the 5% drift check. The 128-byte samples
overlap. The other two sizes warrant a longer isolated run. These
figures do not measure zeroing or imply a universal throughput gain.

Local Linux arm64 container runs used the same stable Rust 1.100.1,
offline dependencies and default release features. With 512-byte blocks,
100 rounds and 0, 1 or 4 remote workers, each last fill occupied 1024
mimalloc pages. After forced heap collection RSS above baseline was
0.02, 0.21 and 0.29 MiB respectively. This does not validate AMD EPYC.

## Follow-up P2 — idle collection

Set MI_PROBE_SIZE=512, MI_PROBE_WORKERS=4, MI_PROBE_ROUNDS=12 and
MI_PROBE_COLLECT to none, normal or force (default). The owner waits
250 ms after the final join, collects on its cached context and refills
and writes 64 MiB. Medians of three fresh processes per mode follow.
RSS and macOS footprint are increments over the measuring baseline.
Collection and refill times are separate. The peak reading precedes refill.

| Platform | Mode | RSS MiB | Footprint MiB | Collect us | Refill us |
| --- | --- | ---: | ---: | ---: | ---: |
| Linux arm64 | none | 94.30 | n/a | 0 | 8912 |
| Linux arm64 | normal | 94.29 | n/a | 45 | 9527 |
| Linux arm64 | force | 0.30 | n/a | 260 | 8334 |
| macOS arm64 | none | 95.47 | 95.48 | 0 | 6163 |
| macOS arm64 | normal | 95.47 | 95.48 | 29 | 6289 |
| macOS arm64 | force | 95.47 | 0.67 | 2226 | 7173 |

Normal collection did not materially reduce RSS here. Forced collection
reduced Linux RSS and macOS footprint. Refill samples vary, so these
short runs do not establish a refill speedup. Keep collection explicit
at idle boundaries and out of per-allocation paths.

## Final code review

The batch path keeps the native sized free when the allocation size
covers its alignment. Larger alignments use general free. With either
debug feature enabled, each call retains the native sized-aligned
diagnostics. No path assumes that the freeing thread owns the page.

Two alternative non-null dispatches were discarded. In the four-worker
73-byte run, per-item dispatch gave 1083 and 1042 ns versus 833 ns in
both controls. Selecting a small-only non-null free before the loop did
not show a consistent benefit either. A further size cutoff produced
2250 and 2500 ns for 512 bytes against controls of 1375 and 1417 ns.
The retained implementation repeated the 512-byte comparison over 48
rounds per process, yielding 1416, 1375, 1375 and 1750 ns in ABBA order.
These are medians of warm round p99s per 32 frees. Control drift exceeds
5%, so the longer run cannot establish a speedup.

The probe rejects invalid batch and partition flags. It verifies refill
contents and counts residual live blocks after measurement to avoid
draining remote frees during the retention interval. Unit tests also
exercise empty input, interrupted iteration, partial batches and
surviving blocks around both collection modes.

## Local repeat at 247bba4 with the 3.7.3 profiling fixture

Run `bash scripts/allocator_probe.sh [output-directory]` with Bash, Cargo and
jq. The default is 12 rounds in each of 18 fresh processes. Each invocation
builds the release test once. Use separate output directories for repeats.
The daily CI job archives these logs. The isolated official provider tests
use mimalloc and libmimalloc-sys 3.7.3. The probe itself continues to
exercise RustFS with its pinned native cce0fb43.

On macOS arm64, three matrix repeats completed 648 rounds. Each fill held
131,072 blocks aligned to 16 bytes. Values below are medians of 33 warm
rounds per case, with each p99 timing a group of 32 frees. Columns for
page count and allocation use the four-worker contiguous case. Interleaved
and contiguous runs both use batch free. Their difference measures how
workers share the work. It does not establish an allocator version speedup.

| Bytes | First fill pages | Warm ns/block | Local p99 ns | One remote p99 ns | Four interleaved p99 ns | Four contiguous p99 ns |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 33 | 1.51 | 84 | 375 | 11291 | 625 |
| 73 | 161 | 2.39 | 125 | 375 | 8583 | 875 |
| 128 | 257 | 4.76 | 250 | 417 | 3959 | 917 |
| 512 | 1024 | 7.99 | 459 | 875 | 6250 | 1416 |

Additional 100-round runs used 512-byte blocks, contiguous ownership and
0, 1 or 4 remote workers on each OS. Linux arm64 ran in a local offline
Debian container using a cargo portable release build. All six processes
passed the payload, alignment, overlap and live-count checks. The
four-worker RSS increases above baseline at rounds 10, 50 and 100 were
95.44, 95.50 and 95.50 MiB on macOS and 94.29 MiB at all three points
on Linux. After forced collection, Linux RSS was 0.29 MiB above baseline.
macOS RSS remained 95.47 MiB above baseline while physical footprint was
only 0.67 MiB above baseline. These are bounded observations on ARM64.
