# 0.8.0 allocator and profiling review — 2026-12-06

The allocator, sys bindings and profiling library use Rust 2024. This
review covers the v0.7.6 source through the 0.8.0 dev3 refresh. The
upstream's versioned profiler table and targeted detach API require
coordinated changes to the bindings and the owned pprof wrapper.
[Upstream audit](UPSTREAM_REVIEW.md)

## Correctness and API changes

- **Profiler table layout.** `rustfs-mimalloc-sys/src/lib.rs` mirrors the
  upstream `repr(C)` layout, including `version`, `name`, the fixed-rate
  flag and reserved pointers. The C projection checks layout and offsets.
  Downstream literals can use `..mi_profiler_t::default()` to supply the
  version and default fields. A mismatched version is rejected at attachment.
- **Registration ownership.** `rustfs-mimalloc/src/pprof.rs` previously
  passed null when detaching, which would remove every registration under
  the new API. The wrapper passes its owned pointer to the targeted detach
  call. Tests exercise two active profilers and verify one wrapper's
  retarget and drop preserve another registration. Callback quiescence
  remains a caller obligation.
- **Sampling disabled at both entry points.** The native compatibility
  patch guards deferred scheduler checks and the eager start path. This
  preserves explicit snapshots and running-state queries under
  `no_profile`. The regression suite verifies that both attached hooks
  produce zero allocation and free callbacks in that configuration.

The global allocation path continues to dispatch directly by layout. The
native and Rust profiling paths remain independently selectable, and the
existing reusable statistics buffers avoid adding Rust allocations to
frequent scrapes.

## Cross-thread free measurement

The two Linux arm64 release binaries use the same `8dc997f0` pin,
Rust 1.100.1 and `cc` 1.13.0. The control defines `MI_FREE_BATCH=0`; the candidate uses
the upstream default. One pinned producer allocated and touched 65,536
64-byte blocks per epoch. A second pinned thread freed the blocks and
called `mi_collect(false)` to flush pending frees. The timer excludes
allocation, transfer and output. Each off/on/on/off series used 64
measured epochs per binary after eight warmup epochs.

| Series | Free loop, ns/block | Free and collect, ns/block | 5% drift check |
| --- | ---: | ---: | --- |
| First | 11.90 → 4.33 | 11.91 → 4.33 | Exceeded control drift |
| Second | 12.37 → 4.30 | 12.37 → 4.30 | Passed |
| Third | 11.04 → 3.99 | 11.05 → 4.00 | Exceeded control drift |

The passing series measured about 65% less consumer time, including the
flush, for this page-local burst workload. The other two series and all
same-thread controls exceeded the drift threshold. This comparison
isolates the batching mechanism at the same pin. It gives one stable
point for a batch-friendly workload.

## Optimization opportunities

1. **Measure reuse and worker lifecycle costs with batching.**
   `src/alloc/free.c` in the native submodule delays publishing eligible
   frees. Check sparse and shuffled frees with idle consumers, many
   producers, and short-lived workers. Measure time until the owning
   thread reuses freed memory, flush p99, committed bytes and RSS
   alongside throughput. Test main and custom heaps because the fallback
   checks the consumer's thread-local heap context.
2. **Measure profiler slot and metadata costs at realistic sample rates.**
   Compare no profiler, one transient sampler and simultaneous pprof and
   USDT with matching sample rates. Track allocation p99, bytes used for
   sample metadata and accepted samples. The new native overhead depends
   on how often multiple profilers sample the same object.
3. **Measure Rust live-profiler shard contention as occupancy rises.**
   The 64-bit membership filter in
   `rustfs-mimalloc-profiling/src/profiler/live.rs` can approach saturation
   near the default live-sample cap. Compare a larger filter across
   occupancies after measuring lock acquisitions on untracked frees,
   remote-free latency, dropped samples and fixed metadata growth.

## Validation

macOS arm64 default and all-feature release workspace tests passed.
Linux arm64 default and secure-checked/debug/no-profile each passed 74
allocator tests plus the raw API, 44 environment cases, startup,
allocation-count and native pprof checks. Both isolated profiling
providers passed. Formatting, Clippy, rustdoc, the API inventory,
the C ABI projection and eight ABI controls passed. The default Linux
binary contains USDT notes and the `no_profile` binary omits them. The
native amalgamation also compiled with malloc override for wasm32-wasi.
External tracer attachment and WASI runtime behavior remain unverified.
