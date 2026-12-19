# Standalone profiling boundary

## Motivation

The mimalloc backend proposed in grafana/pyroscope-rs#572 combined a profiler
with a Pyroscope adapter. The existing jemalloc backend obtains encoded
profiles from `jemalloc_pprof`. This companion crate provides the equivalent
separation for mimalloc, without depending on Pyroscope.

## Ownership

| Component | Owner |
| --- | --- |
| Native allocator and FFI | Existing allocator/sys crates |
| `SamplingAllocator<A>`, Poisson sampling, TLS rings and bounded recorder | Profiling crate |
| Pointer lifecycle, realloc rollback, live table and session generations | Profiling crate |
| Stack capture, symbol resolution, mappings, pprof types and encoder | Profiling crate |
| Config, diagnostics and exclusive `Profiler` session | Profiling crate |
| Backend trait, report scheduling, HTTP, auth, tenant and series labels | Pyroscope adapter |
| Allocator regressions, symbol quality and overhead workloads | Profiling crate tests/CI |
| Upload preservation and real-server interval/live queries | Pyroscope tests/CI |

The default dependency direction is Pyroscope -> profiling core. Applications
supply the wrapped `GlobalAlloc` provider separately; profiling's optional
`rustfs-allocator` feature exposes the existing RustFS convenience alias.
The provider is a statically dispatched field, not a trait object. The four
allocation operations always forward pointers/layouts to that same field.
No provider-specific recorder or pprof implementation is introduced.

Applications selecting only the allocator do not depend on the profiler,
backtrace, object parser or protobuf encoder. Tests decode the standard pprof
wire format independently in both repositories; no shared Rust protobuf type
identity is required across the integration boundary.

## Public session API

`Profiler::start(config)` validates configuration, checks that the sampling
allocator has been observed, and claims one process recorder. `report()`
returns owned uncompressed pprof bytes. `stop()` releases ownership and pending
metadata; Drop provides the same cleanup. A stopped owner returns `Inactive`
from `report()` and cannot clear a subsequent session. Errors are typed and
independent of Pyroscope. Existing config, allocator and stats names can be
re-exported by adapters without duplicating state.

## Sampling and bounded recording

Startup preallocates global queues and live maps through fallible reservations.
`MetadataAllocationFailed` propagates through the session owner, whose Drop
disables admission, clears registered TLS rings, releases global queues and
live maps, and relinquishes recorder ownership. Explicit stop uses that same
cleanup order. TLS exit handoffs are synchronized through registered ring
locks before global queues are released. Fixed worker TLS ring storage remains
owned by each thread until its exit.

Live snapshot collection keeps its first shard lock through the common copy
path. A storage-growth or table-rebuild path drops that guard, reserves for
the shard's configured admission bound and reacquires the lock. Rebuilding
copies pending realloc markers along with samples and frees the retired table
after unlocking. This reduces stable-snapshot lock acquisitions from 128 to
64 across the 64 shards. Output-vector growth and table allocation run outside
the shard lock.

Report diagnostics record complete elapsed time after the suppressed report
closure has released its temporary data. The existing pprof-phase timer covers
mapping collection and encoding. The two timers help distinguish earlier drain,
snapshot and symbolization costs from the final encoding phase.

Reports share one sample-output vector across both global-drain passes and TLS
rings. A source lock is returned only when that batch fits the vector's spare
capacity. Growth happens after unlocking, followed by a fresh length check;
concurrent admissions are preserved. Sparse sources reserve for observed
occupancy first, with a bounded-source reservation if arrivals outgrow it.
No output-vector allocation or reallocation runs under a sample-source lock.
Zero TLS budget returns before taking a registry snapshot. Registry snapshots
and live tracking retain their separate ownership and locking rules.

Allocation events and live objects share one inclusion-probability estimator:
for requested size S and byte interval R, p = 1 - exp(-S/R), and an included
sample represents 1/p objects and S/p bytes. This is the sampling correction
used by standard heap profiling consumers, including
[Go's pprof exporter](https://go.dev/src/runtime/pprof/protomem.go).
Fractions survive per-stack aggregation and are rounded once during encoding.
This avoids the object-count bias caused by per-event integer division.

Exponential memorylessness permits a fresh interval at the end of each sampled
allocation. Sampling therefore uses one RNG draw per hit, with no loop over
crossed intervals and no deterministic large-allocation fallback. Unsampled
allocations in the current generation update their TLS byte countdown without
entering the recursion guard; resets and captures retain suppression.

A TLS buffer must be registered before it accepts records. Registry contention
rejects the event with an explicit drop count; a later sampling hit can retry.
Thus an idle worker cannot retain accepted records invisible to the reporter.
Reports drain registered buffers directly, so allocation hooks no longer poll
a flush-request generation or participate in a separate handoff protocol.
Unavailable TLS during thread teardown is also counted as a dropped event.

Each worker allocates its fixed-capacity FIFO on the heap at the first sample.
The queue uses a separate allocation from the shared lock so construction
does not put 64 captured stacks on the worker's stack. A partial drain moves
only the records consumed. A full ring uses a single non-blocking handoff
attempt during allocation. Thread exit may visit each global shard once,
holding one shard lock at a time. Each handoff reserves at most the shard's
available space. When both queues are full, event-only hits can skip stack
capture and weighting. Live hits still have an independent admission budget. Fair
report budgets prevent either source from starving. Generation checks,
realloc rollback and reliable cross-thread free handling retain session and
pointer lifecycle correctness under one recorder admission rule.

Each live shard uses a 512-bit membership filter. An untracked free or
reallocation can skip the shard lock after one negative atomic word read.
Byte counters track colliding addresses under the shard lock. A saturated
counter pins its bit until the session is cleared, allowing extra lookups
while preserving removals. The locked map remains authoritative.

When an insertion collides with a TLS drain or a live snapshot, the hook
retries the non-blocking lock up to 32 times with a CPU spin hint. It never
parks waiting to admit a sample. Persistent contention and capacity limits
still count as drops. Removals keep their blocking lock so a tracked free
cannot disappear. A report skips the global shard scan when there are no
reserved slots. Concurrent handoffs remain available to the next drain.

Resolved frames stay on the reporting thread and use `Rc` within one report.
The cross-thread registry still owns TLS rings through `Arc`. During pprof
encoding the generated `Profile` codec writes repeated samples into a single
output buffer. Each stack reuses the previous sample's location IDs, values
and label storage. The final sample is encoded with the metadata tables, so
a single-stack report can allocate its output at the exact encoded size.
Location keys own the inline line lists until deduplication finishes, then
transfer them to their corresponding location IDs. No report-local frame
or scratch buffer survives the call.

Instruction addresses, source metadata and interval/live snapshot semantics
remain unchanged. The pprof sample label `__delta__="false"` identifies interval
samples for compatible consumers without depending on an uploader. Profiler
frame filtering preserves application functions that use profiler types.

## Release and allocator compatibility

All three crates inherit the workspace version and release together.
Dependency versions and release notes are managed in the root `Cargo.toml`
and `CHANGELOG.md`.
The profiling crate uses the allocator's `GlobalAlloc` methods; native
profiling APIs are not registered or used by this wrapper.

The `v<VERSION>` tag triggers `release.yml`. Pre-publication archive tests use
local patches for the not-yet-published dependencies. Publication follows sys,
allocator, then profiling, verifying each official index entry and uploaded
archive checksum before continuing. The normalized profiling archive is then
tested against the exact registry allocator/sys versions without local patches. Its default
resolved graph is checked for absence of allocator packages; each real provider
then runs shared contracts from an isolated consumer Cargo workspace.
Consumers switch from Git only after all three packages are visible.

## Validation

Run formatting, all-target/all-feature Clippy, workspace tests and docs. Run
standalone behavior tests with concurrent allocation, cross-thread frees,
realloc failure, session restart and missing-allocator rejection. Exercise
stripped and source-enabled optimized profiles on Linux/macOS, and preserve
the benchmark diagnostics and strict quality-classifier tests. The Pyroscope consumer must pass
default/all-feature tests, raw HTTP payload/auth/tenant checks, and the pinned v2
server ingestion path. Record local and CI results separately.

## Sampling review evidence

A deterministic population test on the previous implementation (`63b53f2`)
used 500,000 allocations of 768 bytes with a 1 KiB interval. The object estimate
was 394,752 (21.05% low), although the byte estimate was within 0.1%. The unified
estimator returns approximately 499,813 objects for the same population and
seed. Tests cover multiple sizes and intervals, fractional aggregation, actual
allocator-to-pprof population reconstruction, and FIFO wraparound.

A same-binary control followed by frozen-binary A/B/B/A comparisons ran on two
fixed Linux VM CPUs with the same compiler/build configuration and workspace
allocator 0.6. These historical measurements are specific to that workload
and build configuration. The accepted
per-workload comparisons passed 5% drift and 1% record-drop gates:

| Workload | Window | Throughput change |
| --- | ---: | ---: |
| Allocation, 1 MiB interval, one worker | 8 s | +0.23% |
| Allocation, 1 MiB interval, two workers | 8 s | -1.01% |
| Allocation, 1 KiB interval, fixed 64 KiB objects | 8 s | +8.83% |
| Live heap, 1 MiB interval, one worker | 20 s | -0.43% |

The ordinary workloads are near measurement noise; the clear local benefit is
in dense sampling. This does not establish production overhead or universal
optimality. The first shorter control had excessive baseline drift and was
rejected. The final live case also exceeded candidate drift in its 8-second
run; the longer 20-second retry passed. Rejected runs are retained but are not
used for attribution.

`cargo xtask bench-profiling-abba` reproduces the comparison from two frozen
executables, retains raw outputs and hashes locally, and rejects unstable or
lossy comparisons. Run the same executable for both arguments as a control
before comparing different builds. Use `--case` to rerun a failed workload
without repeating valid cases. Configure CPU affinity and resource isolation
outside the driver and use a fresh output directory for every run.
