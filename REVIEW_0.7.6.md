# 0.7.6 zeroed-growth review — 2026-12-01

The v3.7.3 development pin adds native sized zeroing reallocation.
The old size bounds the preserved prefix, and the native implementation
can avoid copying spare bytes from a block that moves. Its aligned path
also zeros up to the native usable size. The Rust `Allocator::grow_zeroed`
path zeros the requested range, while `MiMallocExcess` zeros all capacity
it returns. The new native APIs currently have no usable-size output.
[Upstream review](UPSTREAM_REVIEW.md)

Two macOS arm64 release runs on stable Rust 1.100.1 compared plain native
aligned realloc plus Rust tail zeroing with the new sized native call.
Both paths ran in the same binary against `1ec5a5da` in ABBA order, with
12 timed batches per block. Each operation included allocating and
initializing the old block, growing it and freeing the result. The
untimed control verified movement or reuse, alignment, prefix and zeros.

| Growth and alignment | First run, ns per operation | Repeat, ns per operation |
| --- | ---: | ---: |
| 73 → 79 bytes in place, alignment 8 | 9.00 → 8.84, drift exceeded 5% | 7.88 → 8.76 |
| 73 → 1,025 bytes moved, alignment 8 | 22.43 → 22.32 | 19.82 → 20.94 |
| 129 → 8,193 bytes moved, alignment 4,096 | 173.85 → 110.86, drift exceeded 5% | 132.02 → 117.14, drift exceeded 5% |

The ordinary cases did not show a reproducible gain, and both
over-aligned comparisons failed the drift check. The allocator trait
retains its current dispatch. Callers can use the explicit sized APIs
when they need to control the prefix independently of native capacity.

Follow-up measurements should cover these paths:

1. Isolate reallocation from setup and free with separately prepared
   batches. Collect thread CPU, moved bytes, zeroed bytes and usable
   capacity across class boundaries. Check whether over-aligned moved
   growth consistently benefits before changing trait dispatch.
2. Measure Linux burst allocation and purge cycles after the native
   dirty-bitmap change. Record `current_commit`, RSS, page faults and
   refill p99. Empty steady-state allocations do not exercise these
   accounting transitions.
3. Measure live-profiler shard lock traffic at multiple occupancies
   before changing the membership filter. Report metadata cost and
   dropped samples together with free latency.

macOS arm64 passed release workspace tests with default and all features.
Linux arm64 passed 74 allocator tests and the raw API, 44 option cases,
allocation-count, startup and native pprof checks in both the default and
secure-checked/debug/no-profile builds. The local release archives
contain all 17 new C symbols. Formatting, Clippy, rustdoc, API/ABI checks,
eight ABI controls and the 0.7.6 changelog check passed.

---

# 0.7.6 arena and performance follow-up — 2026-11-30

The native refresh to `317e1514` enables large alignments in exclusive
arenas. The repeated 1 MiB and 4 MiB alignment test checks arena membership,
zero initialization and preservation of data on growth. The aligned
Criterion benchmark now constructs the layout before measurement and checks
allocation success before handing the pointer to deallocation.
[Upstream review](UPSTREAM_REVIEW.md)

## Steady-state benchmark

Stable Rust 1.100.1 release builds on macOS arm64 compared `a7fd4512`
and `317e1514` in baseline/candidate/candidate/baseline order. Each run
collected 12 warmed batches per case, with alternating case order. The
allocation cases allocate and free one 128-byte block through Rust's
`GlobalAlloc`; the JSON case reuses a 64 KiB output buffer with 224 live
fixture allocations across seven sizes.

| Operation | Thread CPU change | Wall-clock change | 5% drift check |
| --- | ---: | ---: | --- |
| Allocation and free, alignment 8 | +0.3% | +0.5% | Passed |
| Allocation and free, alignment 64 | −0.2% | +0.5% | Passed |
| Process info | −1.7% | −1.6% | Passed |
| Process JSON into a caller buffer | +3.4% | +3.5% | Exceeded within-run limit |

The stable cases show similar timings for these workloads. The JSON
case reached 6.8% within-run drift, so the observed change does not
establish a regression. The allocation cases reuse warm pages and
leave fresh-page throughput and fragmented arena behavior unmeasured.

## Optimization opportunities

1. Measure fresh-page allocation under bursts and fragmented exclusive
   arenas. The new arena path temporarily claims extra contiguous slices
   and immediately releases the unaligned ends. A search that directly
   finds an aligned span could reduce bitmap traffic and serve aligned
   holes that cannot fit the temporary padding. First count failed
   allocations and bitmap attempts by alignment and occupancy, and
   measure page refill p99 and committed bytes. On ordinary fresh pages,
   check whether gating the `disallow_os_alloc` read on large-alignment
   requests helps. The stable warm-page control cannot answer that.
2. Measure membership-filter saturation in the live profiler. With the
   default 16,384-sample cap, full shards average 256 samples across 64
   bits, so a uniformly distributed unseen address would hit an occupied
   bit about 98% of the time. A hit takes the shard mutex on the free path.
   Compare a larger exact bitset against the current one at several
   occupancies. Track unnecessary lock acquisitions, remote-free p99,
   metadata bytes and dropped samples.
3. Reuse one process information snapshot across metrics consumers.
   On Linux each call reads procfs, and native JSON also fetches process
   metrics. Measure scrape CPU with shared snapshots and typed field
   extraction before adding another statistics API.

## Validation

The macOS arm64 release workspace suites passed with default and all
features. The new arena regression failed at allocation on the old pin
in a separate build. A standalone probe also returned a 4 MiB-aligned
block from a shared arena after direct OS allocation was disabled.
Linux arm64 passed 74 allocator tests per configuration in
the default and secure-checked/debug/no-profile runs, plus the raw API,
44 isolated environment cases, allocation-count, startup and native
pprof checks. An ARMv7 Linux musl sample linked successfully. The two
Cargo include keys produced the same corrected header directory in a
downstream build. The RustFS-backed profiler and the aligned Criterion
smoke test passed. Formatting, Clippy, API and ABI checks, and the 0.7.6
version and changelog checks passed.

---

# 0.7.6 allocator and performance review — 2026-11-27

The remote project base `d927f57` carries 0.7.5 and one Unreleased section.
The workspace, inherited requirements, lockfile and current installation
examples now use 0.7.6. The pending notes are in a single 0.7.6 section.
The follow-ups moved the native pin from `5424c54c` through `a34616d3`
to `a7fd4512`.
The source and PR comparison is recorded in [UPSTREAM_REVIEW.md](UPSTREAM_REVIEW.md).

## Official Rust API synchronization

The official allocator exposes `Allocator` for `MiMalloc` and borrowed
heaps, with `MiMallocExcess` reporting native usable capacity. A Rust
1.100 stable compile probe and standard `Vec::new_in` tests confirm
availability. This workspace now exposes those three implementations.
Returning requested capacity avoids an extra size query for the ordinary
allocator. Returning usable capacity lets containers use size-class
headroom. The zeroed path explicitly initializes any returned tail beyond
the requested size. Fitting layouts can describe more bytes than the
original request, so trait deallocation uses general native free.

The official lower secure levels and five linked statistics exports are
also available. The strongest unified Cargo secure feature wins.
Source-level differences and the omitted linkless declaration are listed
in the official Rust audit.

The follow-up passed macOS arm64 workspace tests with default features,
`secure_basic`, `secure_checked` and all features. Combined lower-level
features selected level 2. API, ABI, Clippy, rustdoc and local package checks
passed for the unified 0.7.6 version. Cross-built Docker tests on Linux arm64
passed 70 allocator tests in each of the default and combined checked/no_profile
configurations, plus the raw API and 44 option cases in each configuration.

## Owned statistics JSON

Process and heap statistics previously always copied the native buffer into
a Rust `String`. The official-style `MiString` owner lets callers borrow
the result directly. A standalone allocator-count test records zero Rust
allocator calls for owned JSON and a Rust allocation for each `String`
API, including optimized builds. The native JSON buffer is still allocated
by mimalloc. Lifetime tests cover invalid UTF-8, dropping the heap before
reading its snapshot and freeing the buffer on another thread.

Default and all-feature macOS workspace tests passed, along with Clippy,
rustdoc, API/ABI and local archive verification. The optimized allocator-count
test passed on macOS and in Linux arm64 Docker. Linux arm64 builds passed
72 allocator tests apiece in the default and secure/debug/no_profile modes.

## Reusable statistics buffers

For repeated collection, `stats_json_into()` uses the existing native
caller-buffer interface. A nonempty buffer selects native fixed-buffer
mode without the allocation and resizing used for owned JSON. The wrapper
returns `None` for empty or insufficient storage. Text statistics use
`stats_print_into()` to overwrite a vector up to its current capacity,
with a truncation result. The callback never grows that vector, preserving
its allocation-free behavior during native output. The original text
`String` helpers still reserve their own fixed buffer.

Allocator-count tests check both process and heap paths for zero Rust
allocations, verify the JSON result borrows the supplied bytes and exercise
short buffers.

The follow-up passed default and all-feature macOS workspace tests, API and
ABI checks, Clippy, rustdoc, provider tests and local archive verification.
Linux arm64 Docker passed 72 allocator tests per configuration and the
allocation-count harness in both default and secure/debug/no_profile builds.

### JSON encoding and caller parsing — 2026-11-28

The release-mode benchmark used stable Rust 1.100.0, mimalloc 3.7.2 and
`serde_json` 1.0.154 with `MiMalloc` as the global allocator. One thread
retained 224 allocations across seven sizes. The process and heap fixtures
each contained about 15 KB of JSON and 52 top-level keys.

The C benchmark timed `mi_stats_as_json` with a pre-captured allocator
snapshot and a reused 64 KiB output buffer. The call still clears the
output buffer and samples process information. The Rust API measurement
timed `stats_json_into()` through return of its borrowed C string. The
parser cases reused fixed JSON bytes and included the cost of dropping
their results. The typed parser extracted the mimalloc version, current
RSS, current commit and page fault count and checked those fields against
the full `serde_json::Value` before timing.

Each run used 12 batches per case with alternating order, after warmup.
The results use median thread CPU time per operation. The drift check
compared the two halves of each run and the two run medians against a 5%
threshold. Linux ran in a Debian arm64 Docker container pinned to one
virtual CPU.

| Environment and scope | Native JSON encoding | Rust `stats_json_into()` | Full `Value` parse | Typed parse |
| --- | ---: | ---: | ---: | ---: |
| macOS arm64, process | 37.26 | 38.67 | 32.00 | 12.99 |
| macOS arm64, heap | 37.06 | 37.51 | 32.42 | 12.96 |
| Linux arm64 Docker, process | 40.61 | 42.70 | 33.27 | 13.13 |
| Linux arm64 Docker, heap (observed range) | 40.46–43.60 | 41.03–44.26 | 33.30–37.77 | 12.93–14.34 |

Values are in µs per operation. The point estimates pool the two initial
runs. The Linux heap row gives the range of per-run medians across all six
runs. The full heap parse exceeded the 5% drift threshold in each Linux
pair, and the other heap stages exceeded it in at least one pair. The
initial macOS process snapshot timing also exceeded the threshold. A
standalone heap snapshot took 0.23 µs on macOS and 0.20 µs in the two
Linux repeat pairs. The standalone Linux process snapshot took 1.01–1.02 µs.

Where the encoding and both parse timings passed the drift check across
the available pairs, typed parsing reduced parse CPU time by 59–61%.
Native encoding was 2.9–3.1 times as expensive as typed parsing. Reducing
the buffer from 64 KiB to 16 KiB changed the stable encoding point estimates
by at most 1.6% in this fixture.

The local benchmark source, binary hashes, per-batch CPU and wall times,
and drift summaries are under `target/stats-json-cost/`.

### Native JSON append cost — 2026-11-28

The follow-up used the same fixture and 5% drift check. Each optimized
binary timed the installed native entry point and five builds of the same
serializer in alternating order. The variants used the original code,
omitted the buffer clear, replayed process information, replayed the
preformatted malloc and page bin rows, or replaced byte-wise appends of
fitting fragments with a bulk copy. The replay variants attribute cost
for a fixed snapshot. The bulk-copy variant keeps the existing path for
fragments that trigger truncation or buffer growth.

The standalone controls put the 64 KiB clear below 0.4 µs and
`MiMalloc::process_info()` at about 0.8 µs on macOS and 0.2 µs on Linux.
On macOS, replaying the preformatted bins removed about 10 µs of the
standalone serialization cost, including the avoided bin metadata lookups.
The standalone Linux reference was materially faster than the crate-linked
serializer, so the candidate was also tested through two complete crate
builds in original/candidate/candidate/original order.

| Linux arm64 Docker | Original CPU µs/op | Bulk copy CPU µs/op | Reduction |
| --- | ---: | ---: | ---: |
| Process native encoding | 42.20 | 18.09 | 57.1% |
| Heap native encoding | 40.82 | 17.85 | 56.3% |
| Process `stats_json_into()` | 42.94 | 19.52 | 54.5% |
| Heap `stats_json_into()` | 41.30 | 18.89 | 54.3% |

These four Linux cases passed the 5% drift check for both thread CPU and
wall time. The point estimates pool the two runs of each build. On macOS,
the initial same-binary attribution passed and the standalone append
variant went from about 37 µs to 19 µs. Both macOS complete-build attempts
exceeded the drift threshold. They retain the same direction of change
and are excluded from the complete-build reduction figures.

The correctness check froze both the allocator snapshot and process
metrics before comparing the original and bulk-copy paths. It compared
bytes and the return value for exact-fit, one-byte-short, and smaller
buffers, checked the guard bytes and NUL terminators, and verified the
owned result after growing its initial buffer. The patched checkout also
passed the release allocator and sys crate suites on macOS under default
features and with `secure_checked,debug,no_profile`.

The candidate patch was initially tested against an isolated copy of the
pinned mimalloc commit. The sys crate now generates the same statistics
source under Cargo's output directory alongside the existing platform
and feature patches. The sys crate archive includes the source generator
and the pinned input.

The generated source matched the prototype byte for byte. Repeating the
complete-build comparison in Linux arm64 Docker confirmed the following
thread CPU medians in µs per operation.

| Integrated path | Original | Bulk copy | Reduction |
| --- | ---: | ---: | ---: |
| Process native encoding | 41.44 | 18.15 | 56.2% |
| Process `stats_json_into()` | 42.74 | 18.80 | 56.0% |
| Heap `stats_json_into()` | 42.06 | 17.99 | 57.2% |

The integrated native heap encoding result exceeded the 5% drift threshold.
The integrated build passed default and all-feature release workspace
tests on macOS. The allocator, raw API, and buffer tests passed in Docker
with default and `secure_checked,debug,no_profile` features. Clippy, public
API and ABI checks, and offline sys archive verification passed.

The prototype and integrated measurements are under
`target/stats-json-attribution/` and `target/stats-json-integrated/`.

## Usable-capacity reallocation

`MiMalloc::realloc_aligned_with_usable_size` previously always used
`mi_urealloc_aligned`, which looks up the result's size after reallocation.
For alignment at most one machine word, the native implementation already
redirects aligned reallocations to ordinary reallocation if the original
address meets the requested alignment. The Rust wrapper now applies the
same guard and uses `mi_urealloc` to return size from that operation.
Offset pointers that fail the guard and over-aligned requests still use the
aligned entry point. Tests exercise null input, retained data, output
alignment, capacity reporting and preserved allocations after failed growth.
No workload-level speedup was measured.

## Further measurements

### dev3 pin comparison — 2026-11-28

Two complete release builds compared `5424c54c` and `a34616d3` in
Linux arm64 Docker on one virtual CPU. The benchmark allocated and freed
64-byte or 4096-byte blocks using `GlobalAlloc`, repeated heap lookup, or
cached `ThreadHeap` handles. The heap cases alternated between two heaps.
The original/current/current/original sequence used 12 batches per case
with alternating case order. The first run series exceeded the 5%
drift threshold.

Five cases passed the CPU and wall-time drift check in the longer repeat.
Their thread CPU medians changed by -2.7% to +1.4% between pins. The
64-byte repeated-lookup baseline still drifted by 7.4% and is excluded
from the comparison. In the current 4096-byte case, cached handles used
about 16 ns per allocation/free pair, compared with about 25 ns when
looking up the heap on every allocation. The benchmark keeps objects on
one thread. Raw results are under `target/upstream-refresh-076/`.

### Worker exit, remote free and heap contention p99 — 2026-11-28

Two stable Rust 1.100.0 release builds compared the same dev3 pins in
Linux arm64 Docker. Each series ran original/current/current/original
in one container. Four warmed epochs per run recorded individual
wall-clock latencies. The container exposed 16 virtual CPUs despite the
requested six-CPU set. Both follow-up series used explicit per-thread
affinity on vCPUs 0–3, with each short-lived worker inheriting its lane's
affinity.

- Worker churn used four concurrent lanes sharing one heap. Each short-lived
  worker allocated and freed 64 blocks. Exit-to-join starts immediately
  before the worker returns and includes allocator TLS teardown and join
  wakeup. Spawn-to-join also includes worker startup and its allocation work.
- Two producer/consumer pairs passed batches of 256 live 64-byte blocks
  across threads. Consumer free time covers the batch after receipt.
  Round-trip time includes allocation, handoff and acknowledgement.
- One or four readers repeatedly called `Heap::visit_blocks(false)` on
  the same prepopulated heap. Each operation measures the whole area walk,
  including acquisition and release of the shared heap lock.

The table gives the range of per-run p99 values in µs across the two
explicit-affinity series, with four runs per pin.

| Timed operation | Samples per run | `5424c54c` p99 | `a34616d3` p99 |
| --- | ---: | ---: | ---: |
| Worker exit to join | 6,144 | 112.46–144.58 | 128.71–150.33 |
| Worker spawn to join | 6,144 | 158.13–181.04 | 155.54–225.13 |
| Consumer free of 256 blocks | 8,192 | 3.58–5.58 | 4.13–5.46 |
| Producer-to-consumer round trip | 8,192 | 31.29–35.83 | 32.17–35.38 |
| One visitor | 16,384 | 0.166–0.167 | 0.167–0.208 |
| Four concurrent visitors | 65,536 | 18.50–19.29 | 20.33–20.96 |

The four-visitor case passed the 5% p99 drift check in both
explicit-affinity series. The per-series increases were 7.0% and 10.8%.
Pooling the samples per pin gives 19.00 to 20.71 µs (+9.0%). The other
cases exceeded the p99 drift threshold and the table retains their
observed ranges. The test measures the full visit, so attributing the
increase to lock wait or protected traversal requires separate timings.
Raw samples, source, binary hashes and drift summaries are under
`target/worker-p99-076/`.

### Heap lock timing breakdown — 2026-11-28

Two follow-up ABBA series kept the four CPU-pinned area readers. Temporary
native builds measured the interval up to lock acquisition, the protected
walk, and release with an AArch64 counter at 24 MHz (41.7 ns per tick).
One in sixteen visits was selected, with 16,435 samples per build run.
Each run alternated sampling epochs with uninstrumented epochs. The
overall p99 changed by -3.5% to +4.1% between those modes across the eight
runs. No production source was instrumented.

| Native interval | First series p99, original → current (µs) | Repeat p99, original → current (µs) |
| --- | ---: | ---: |
| Acquire the heap lock | 17.250 → 17.792 | 16.167 → 17.958 |
| Traverse while holding the lock | 0.542 → 0.667 | 0.542 → 0.667 |
| Release the lock | 4.167 → 4.042 | 3.875 → 4.167 |

Per-run protected-walk p99s agreed in both series. One first-series
half-run comparison exceeded 5% drift. The repeat passed all protected-walk
drift checks and showed a 125 ns increase, or three counter ticks. Its
mixed-mode whole-call p99 passed the drift check at 19.50 to 21.92 µs.
The uninstrumented epochs and the acquisition and release intervals
exceeded the 5% drift gate. Acquisition accounted for 79–85% of the
mean native time among the slowest 1% of visits across both pins and
series. Those shares use the same calls for all components. The marginal
p99s describe their own distributions, so they cannot be added or
subtracted to apportion the change in whole-call p99.

The current area walk obtains a page reference before the callback even
when block visitation is disabled. Source, samples and drift summaries
are under `target/heap-lock-attribution-076/`.

### Area-only page lookup experiment — 2026-11-28

The candidate changes one line in `mi_heap_visit_page` at `a34616d3`.
It passes a null page to `mi_page_ref` during area-only walks, skipping the
page map lookup. Block walks still capture the reference before invoking
the callback and validate it before accessing blocks. The separate
OS page-list traversal still validates its next-page references.

Both builds passed Linux arm64 Docker checks for matching area callbacks
in both modes, all 192 live blocks, early stop, and allocation and free
inside an area callback. The checks also passed with arena allocation
disabled.

- With four concurrent readers, both ABBA series put held-walk p99 at
  0.667 → 0.625 µs. The change was one 41.7 ns counter tick, and
  within-run drift was 6.3% and 6.7%, above the 5% gate.
- Uninstrumented whole-walk p99 reached 21.42 → 20.83 µs in the second
  series, which passed the drift gate. The first series exceeded the gate.
- A CPU-pinned single-reader control timed 256 full calls per batch.
  Median time per area-only call changed from 131.02 to 129.72 ns and
  from 130.53 to 125.16 ns. Both series passed the median drift gate.
  The block-walk control also moved by 1.4% in the passing series, so
  the small area-only differences include build and run variation.

The candidate has a repeatable small area-only timing improvement in
the batch control. The concurrent measurements leave its contribution
to the earlier 125 ns held-walk p99 increase unresolved. The isolated
patch, correctness checks, and data are under `target/page-ref-076/`.

### Alignment and process accounting refresh — 2026-11-29

Release builds compared `a34616d3` with `a7fd4512` in ABBA order on
macOS arm64 and Linux arm64 Docker. The allocation cases allocated and
freed a 128-byte block through Rust's `GlobalAlloc` with alignment 8 or
64. The process measurement reused a fixture with 224 live allocations
and a 64 KiB buffer for `stats_json_into()`.

On macOS the 64-byte aligned case moved from 4.22 to 3.66 ns per
allocation/free pair (-13.4%). The alignment-8 control was 3.69 to
3.68 ns. Both passed the 5% drift gate. The fixed-buffer JSON call
went from 19.98 to 19.45 µs. The macOS process-info measurement
exceeded the drift gate.

Across the Linux runs, `process_info()` per-run CPU medians moved from
0.179–0.198 µs to 1.065–1.092 µs. The new implementation opens, reads
and closes `/proc/self/statm` to obtain current RSS. Linux comparisons
exceeded the 5% drift gate in both series, so these are observed
ranges. Process and heap JSON also collect process information.
For high-frequency monitoring, measure sampling cadence and reuse a
single process snapshot across metrics consumers. Benchmark allocator
performance separately from process accounting.

The native heap visitor was unchanged in this update. The earlier
area-only lookup experiment remains a follow-up and still needs a
repeatable concurrent tail-latency result. Raw results are under
`target/upstream-refresh-076-nov29/`.

### Workloads to measure next

1. Compare usable-capacity reallocations for in-place shrink and moved
   growth, using ordinary, secure and over-aligned layouts. Track usable
   capacity and bytes copied alongside latency, with same-binary controls.
2. Compare cached ThreadHeap handles against repeated lookup under worker
   churn, including remote frees and idle-thread arena collection. Track
   heap retirement time, RSS and p99 allocation and purge latency.
   Profile time acquiring the reentrant heap locks separately from time
   spent in visitor callbacks, particularly on directly OS-backed pages.
3. Attribute the remaining profiling report costs to symbol resolution,
   serialization and live-map contention. Use the existing profiling
   diagnostics and verify sample counts and drops before drawing throughput
   conclusions.

The release workflow checks the official index before uploading and waits
60 seconds before fetching and verifying the published versions. That
workflow is included in the source preparation notes. This review covers
the source and local validation for 0.7.6.

## Validation

Stable Rust 1.100.0 on macOS arm64 passed default, secure/debug and
all-feature workspace tests, both isolated providers, the normalized
profiling archive, Clippy, rustdoc, release consistency and release-note
generation. The public API inventory, C ABI projection and eight controls
passed. Linux arm64 allocator test binaries were cross-built and run in
Docker, with 67 tests passing in each of the release default and
secure/debug/no_profile configurations.
