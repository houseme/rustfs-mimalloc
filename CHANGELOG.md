# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

This is the shared changelog for `rustfs-mimalloc-sys`, `rustfs-mimalloc`,
and `rustfs-mimalloc-profiling`, which share one release version.

## [0.8.2] - 2026-12-24

### Breaking changes

- Match the experimental `mi_profiler_sample_data_t` declaration in
  mimalloc dev3. The inline array now declares the 1024-byte upper bound
  in pointer-sized slots. Rebuild raw consumers. Only the prefix described
  by `user_data_size` is present in a callback record. Use
  `mi_profiler_sample_data_t::payload` without borrowing the entire struct.
  The hook table version remains 2.

### Added

- Add unsafe `Heap::dealloc_batch` for same-layout runs and unsafe
  `ThreadHeap::collect` for owner-directed idle collection. Exercise
  remote frees, partial batches, live survivors and post-collection reuse.
  Route eligible cached layout allocations through native small entry points.
- Add unsafe `ThreadHeap::alloc` and `ThreadHeap::alloc_zeroed` for cached
  worker contexts. Use ordinary allocation when it satisfies the layout.
  Exercise page refills and benchmark against explicit aligned allocation.
- Expose 36 additional raw bindings from the official Rust sys surface,
  including the newly implemented legacy `mi_stats_merge` symbol, arena
  diagnostics, external memory callbacks, checked array resizing, heap
  strings, guarded sampling controls and explicit runtime lifecycle calls.
  Keep `mi_realpath` and `mi_heap_realpath` off WASI.
- Add `Heap::alloc`, `Heap::alloc_zeroed`, `Heap::dealloc`,
  `Heap::merge_stats_to_subproc` and `ArenaId::as_raw`. Small ordinary heap
  requests can use the native small-object path.
- Compare official Rust link targets in `cargo xtask check-api`. Extend
  ABI checks to cover the profiler data limit and the commit callback.
- Add grow/shrink benchmarks for all three allocator modes, heap layout
  benchmarks, mixed remote resize and free stress tests, and profiling
  pressure checks that reconcile reported and dropped events.

### Fixed

- Search other arena size bins before falling back to the OS. Reserve the
  tail of multi-chunk allocations for last-resort reuse by small pages.
- Hold process locks across fork and avoid locks belonging to vanished
  threads in the child. Reject null arena handles at both Rust constructors.
- Preserve natural alignment when spacing small blocks across cache lines.
  Use direct Linux libc forwarding for embedded musl builds.
- Update mimalloc dev3 from [`dc306530` to `cce0fb43`](https://github.com/microsoft/mimalloc/compare/dc306530b57b12e3ab93d10bc176c8a2d2d2fc79...cce0fb43b0a35b3e43b60fe3b0252999e9206766)
  (v3.7.4 development snapshot, C version 30704). Sampled allocations now report the usable extent
  of the returned pointer. Native pprof and shared statistics snapshots
  synchronize with concurrent updates.
- Inherit fixes for heap visitation during page reuse, sampled frees during
  heap deletion, subprocess arena teardown, macOS fork handling and purge
  timeouts. Deleting or destroying a heap from a profiler callback is invalid.
- Avoid redundant address and power-of-two checks on word-aligned allocator
  resizes while preserving the raw API's checks for offset blocks.
- Validate Linux native profiling frames in optimized builds without line
  tables. Debug and source-enabled runs still require source file and line data.
- On worker exit, use available capacity across recorder shards before
  discarding pending samples. Count only the remaining overflow as dropped.

### Changed

- Test the isolated profiling consumer against official `mimalloc` 3.7.3.
  The default profiler remains allocator-neutral. Record page counts,
  remote free batch latency and idle memory in scheduled CI.
- Match upstream Rust's non-null arena representation. An optional
  `ArenaId` now fits in one pointer. Public function signatures are unchanged.
- Randomize the second free-list extension instead of the first and
  limit the page metadata index multiplier of five to Apple arm64.
- Collecting an unused heap no longer creates a thread-local heap context.
  Native delayed reuse and randomized hold-back now require `secure`
  (level 4) with the upstream defaults.
- Allow `MiMalloc` to reuse spare capacity in small over-aligned blocks on
  resize, retaining native heap and profiling checks.
- Reuse one sample buffer when encoding pprof reports and move interned
  line lists into the output. Borrow input frames during encoding and use
  non-atomic reference counts for sharing within each report.
- Retry brief sample admission conflicts without parking allocator threads,
  and skip global recorder locks on empty drains.
- Dispatch standard allocator resizes to ordinary mimalloc entry points
  when the original address and any replacement satisfy the new alignment.
- Keep worker sample storage off the stack, skip unnecessary stack captures
  under queue saturation and widen the live-pointer filter to 512 bits per shard.

## [0.8.1] - 2026-12-08

### Breaking changes

- The experimental `mi_profiler_t` replaces the unused `on_realloc_inplace`
  field with `reserved1` and uses the former `reserved2` slot for `on_page`.
  Rebuild hook tables from `mi_profiler_t::default()`. Allocation hooks account
  for in-place reallocation as a free and an allocation when sampled.
- Native reallocation requires the original heap. A request through a
  different heap returns null and preserves the original block.

### Added

- Export the bundled C header's `MI_MALLOC_VERSION`, plus
  `MI_BIN_SINGLETON` and its compatibility alias `MI_BIN_HUGE` in
  `rustfs-mimalloc-sys`.
- Expose `MI_STAT_VERSION` for checking the native JSON schema and bind the
  deprecated `mi_is_in_heap_region` alongside `mi_any_heap_contains`.
- Bind the four native reserve-allocation functions and expose
  `malloc_reserve` and `zalloc_reserve` on `MiMalloc` and `Heap`. The
  best-effort reservation can reduce copying during later growth.
- Expose native page-accounting events and the `remap_threshold` and
  `os_extend` options. Page hooks observe committed acquisitions and
  releases and can veto a fresh page.

### Changed

- Track live samples with one hash-table lookup per successful insertion.
  Update the atomic membership bit only when its first pointer is added.
- Refresh workspace dependencies, including `cc`, `rustls`, and `tar`.

- Pin mimalloc dev3 to `dc306530` (C version 30703). Inherit the full-page
  policy for small over-aligned singleton allocations and simplified native
  tracking of huge OS pages. Eligible single-block pages can grow in place,
  and supported OS-backed reallocations can remap pages. Statistics format 7
  records OS page extensions and remaps.
- Accept byte-unit suffixes for the guarded allocation size bounds and
  sampling interval. Use pthread keys for allocator thread-local state with
  the fixed TLS model when embedding in a pthread-based libc.
- Refresh the dependency lockfile and raise the release tool's `serde_json`
  requirement to 1.0.157.
- Remove a redundant hash-table lookup under the Rust profiler's shard lock
  when a tracked allocation moves during reallocation.
- Route `Allocator::grow_zeroed` from an empty allocation through the native
  zeroed allocation path to avoid eagerly writing to fresh OS pages.

### Fixed

- Keep pprof addresses mapped when a shorter overlapping code segment ends
  inside a longer segment.

- Publish delayed arena purge requests after making the range available,
  so a concurrent purger can claim the freed slices.
- Native profiling reports the user-facing pointer and requested size for
  offset-aligned, promoted size-class and over-aligned singleton allocations.
  Allocation and free callbacks use the same pointer.
- Use native Win32 TLS for allocator thread-local state so thread detach
  can access it after teardown of MinGW's emulated TLS runtime.
- Enable native pprof stack capture on Linux musl with the compiler unwinder.
- Preserve usable-size metadata for custom free hooks in release builds.
- Keep internal Cargo metadata out of the native environment option scan.

### Validation

- Document reserved-buffer growth with native sized zeroing and record
  the nonempty in-place and copied-growth latency, page fault and RSS results.
- Check C and Rust statistics constants, linked version parity, and native
  aligned profiling with sampling enabled and disabled.
- Account for page-refill sampling in the aligned profiling regression
  when `override` populates the main heap before the test starts.
- Exercise small singleton allocations in the aligned allocation benchmark
  with a 24-byte request and 4 MiB alignment.
- Exercise worker exit with live allocations from the default and a shared
  custom heap. Run the sys integration suite on Windows GNU in CI.
- Exercise page-veto rollback, balanced page accounting on heap destruction,
  reserve growth, and cross-heap rejection. Validate page hooks with native
  allocation sampling enabled and disabled.

## [0.8.0] - 2026-12-06

### Breaking changes

- **Native profiler ABI v2.** The public `mi_profiler_t` layout changes in
  `rustfs-mimalloc-sys`. Rust callers constructing a hook table should
  start with `..mi_profiler_t::default()` when setting callback fields.
  Rebuild C hook tables against the new `mimalloc-profile.h` and initialize
  the `version` field to `MI_PROFILE_VERSION`.
- Passing null to the native attach or detach functions detaches every
  profiler in the target scope. To detach an individual profiler, call
  `mi_heap_profile_detach`, `mi_subproc_profile_detach` or
  `mi_profile_detach` with that profiler's pointer.
- Applications that need the old profiler layout can use the
  [v0.7.7 compatibility release](https://github.com/houseme/rustfs-mimalloc/releases/tag/v0.7.7).

### Changed

- Pin mimalloc dev3 to `8dc997f0` (C version 30703). Inherit batched
  cross-thread frees, a smaller native page metadata layout on arm64,
  Linux lightweight guard support where available, and WASI, Emscripten
  and compiler portability fixes.
- Detach only the owned registration when a native `PprofProfiler`
  changes subprocess or drops. Upstream supports four profilers by default
  per heap or subprocess.
- Keep `no_profile` effective with the new multi-profiler sampler while
  retaining explicit snapshots and raw control symbols.
- Refresh build and release dependencies, including `cc` 1.13.0,
  `sha2` 0.11.3, `ureq` 3.6.0 and `action-gh-release` 3.0.5.
  The registry verifier explicitly selects the same `ring` TLS provider.

### Added

- Bind `mi_heap_profile_detach`, `mi_subproc_profile_detach`,
  `mi_profile_detach`, and `mi_usdt_profiler_{new,delete}`.

### Validation

- Verify the profiler layout and symbols against upstream headers. Exercise
  version rejection, two active profilers, independent detachment, pprof
  ownership and the disabled-sampling path.

## [0.7.6] - 2026-12-01

### Added

- Expose the official-style `MiString` owner. Process and heap
  `stats_json_owned()` return native JSON buffers without copying them
  into a Rust `String`.
- Write process and heap statistics into reusable caller buffers with
  `stats_json_into()` and `stats_print_into()`. JSON borrows the native
  output from the supplied slice, and text reports capacity truncation.
- Implement the stable Rust 1.100 `Allocator` API for `MiMalloc` and
  borrowed `Heap` handles, and add `MiMallocExcess` to report usable
  capacity. Handle zero-sized layouts, realignment and zeroed growth.
- Add `secure_basic` and `secure_checked`, corresponding to native
  `MI_SECURE=1` and `MI_SECURE=2`. The highest enabled level applies.
- Bind upstream subprocess JSON and text statistics, per-heap
  subprocess statistics, heap-to-subprocess merge and bin-size lookup.
- Export `DEP_MIMALLOC_INCLUDE_DIR` alongside `DEP_MIMALLOC_INCLUDE` for
  downstream build scripts. Support `MIMALLOC_ATOMIC_LIB` on targets that
  require a separate atomics library.
- Expose sized zeroing reallocation and array reallocation in the sys
  crate, including aligned, offset-aligned and supported thread-heap variants.
  Add `rezalloc_sized` and `rezalloc_aligned_sized` to `MiMalloc`, `Heap` and
  `ThreadHeap`. The old size specifies the prefix to preserve, so inputs
  can come from ordinary allocations. Existing Rust signatures still
  link to the original C symbols.
- Bind `mi_heap_get_theap`, `mi_theap_get_heap` and `mi_free_sized_aligned`.

### Changed

- Pin mimalloc dev3 to `1ec5a5da` (C version 30703). Inherit v3.7.2 and
  subsequent MSVC atomic barriers, purge accounting and allocation
  error reporting fixes. The pin also includes
  large-alignment support in exclusive arenas and when direct OS allocation
  is disabled, FreeBSD large-page detection, aligned-allocation inlining,
  OS memory reclamation updates, and typed malloc interposition for macOS
  override builds.
- Keep layout construction outside the timed aligned-allocation benchmark
  and check allocation success before freeing.
- Report Linux current RSS from procfs and macOS commit as the physical
  footprint when available. Each reported peak covers its current value.
- Sync the heap visitor contracts for allocation and free inside callbacks,
  and document the null visitor return for thread-heap walks.
- Copy fitting native statistics JSON fragments in bulk. Keep the existing
  buffer-growth and truncation behavior.
- Return usable capacity directly from native reallocation for blocks
  that satisfy the requested alignment within a machine word. Preserve
  aligned reallocation for offset and over-aligned allocations.
- Refresh workspace dependencies and the lockfile, including `cc` 1.12.0,
  `anyhow` 1.0.105, `sha2` 0.11.2 and `toml` 1.2.3.
- Run CI and release validation on stable Rust across Linux, macOS and Windows.
- Skip uploads for exact crate versions already in the official crates.io
  index. Wait 60 seconds after the upload loop before fetching and verifying
  the published versions and running the registry-backed profiling tests.

### Validation

- Confirm that owned process and heap stats JSON use zero Rust allocator
  calls. Test invalid UTF-8, heap teardown and cross-thread drop.
- Verify borrowed JSON stays in the supplied slice, text statistics do
  not grow the caller buffer, and undersized buffers report truncation.
- Compare the official `main3/contrib/rust` implementation and exercise
  Rust collections, fitting layouts, zeroed growth, and native statistics
  linkage. Validate the additional secure levels independently.
- Audit the public C headers and official Rust surface at `1ec5a5da`.
  Check sized zeroing, prefix preservation, overflow, offset alignment
  and thread-heap parent lookup.
  Verify that exclusive arenas retain 1 MiB and 4 MiB alignment across growth.
  Exercise visitor allocation and free in both heap and thread-heap walks,
  and usable-capacity reallocation with ordinary and offset pointers.

## [0.7.5] - 2026-11-27

### Changed

- Use the original layout's alignment for `GlobalAlloc::realloc` dispatch,
  removing a redundant alignment check on the live allocation.
- Add a Criterion benchmark for combined usable-capacity allocation and
  separate capacity lookup, including zeroed and over-aligned cases.
- Pin mimalloc to the v3.7.2 development snapshot `5424c54c` (C version
  30702), including v3.7.1 and subsequent thread-heap teardown and statistics
  fixes.
- Refresh internal requirements and the lockfile: `cc` 1.11.3, `regex` 1.13.2,
  `toml` 1.2.2 plus transitive lockfile patches (`hashbrown` 0.17.2 in the
  November 22 refresh). No semver-incompatible upgrades were available; the
  published allocator graphs are unaffected (validated across the full
  workspace suite, API/ABI projection and the isolated provider workspaces).
- Reuse Rust profiling report buffers across successive drains and live
  snapshots. Retain up to 4 MiB per buffer between reports and release both on
  stop. Aggregate by borrowed stack keys to reduce copies during table growth.
- Tighten the profiling allocation hooks: `SamplingAllocator`'s `GlobalAlloc`
  methods, the allocator-seen marker and the sampler countdown now inline into
  caller allocation sites, interval expiry and sample capture moved to a cold
  non-inlined tail, the deallocation live-table removal drops its redundant
  recursion-suppression guard (`live::remove` never allocates, captures or
  records), and stack capture happens before taking the TLS sample ring lock
  so a concurrent report drain no longer waits for the unwinder.
- Speed up report generation: `StackKey` carries a capture-time hash of its
  captured prefix, so aggregating large drains hashes one u64 per sample
  instead of every captured frame, and Linux ELF segment file offsets are
  cached per image identity across reports instead of re-opening and
  re-parsing each involved binary on every report.
- Inherit lazy abandoned-bin bitmap initialization, corrected THP advice
  eligibility, huge-block purge fixes and earlier reuse of full pages after
  cross-thread frees. Retain the guarded QSBR header, profiling opt-out and
  Windows static CRT source checks.
- Synchronize the allocator, sys and profiling crates, lockfile, internal
  requirements and installation examples at 0.7.5. Consolidate this work into
  one shared version section.
- Inherit native aligned-allocation fast paths, bounded huge-allocation search,
  reduced bitmap writes, one-pass environment parsing and revised realloc
  shrinking/tail reset behavior. Throughput and RSS effects require workload
  measurements.
- Inherit v3.7.0 native improvements: lock-free atomic updates for common
  bitmap operations, free-list extension that stops touching beyond the
  requested size, cache offsets for exact-fitting blocks, a dedicated maximum
  medium-object bin, doubled page retire cycles (16 to 32), large pages
  disabled by default, and atomic option state so options can be set
  concurrently with readers (upstream issues #1494/#1495).
- Callback registration (`mi_register_deferred_free`, `mi_register_output`,
  `mi_register_error`) is now concurrent-safe upstream; signatures are
  unchanged but re-registration may briefly route other threads to the
  previously registered callback, which raw-API consumers must tolerate.
- Inherit `MI_SECURE_ENV=1` for secure builds, restricting environment options
  to show_errors, show_stats, verbose and allow_thp, with programmatic option APIs available.
  Document target-CFLAGS controls and automatic native profiler restrictions.

### Added

- Bind the `mi_u*` allocation family and `mi_allocated_size`. Expose
  `MiMalloc` helpers for usable capacity on allocation and aligned
  reallocation, plus total block size for diagnostics. Four word-size
  helpers that Rust already binds are now C exports.
- RAII `rustfs_mimalloc::pprof::PprofProfiler` over the native pprof
  profiler (`mi_pprof_profiler_new`/`start`/`stop`/`snapshot`/`delete`):
  C-side sampled pprof snapshots at a fraction of the Rust unwinder cost,
  with `PprofConfig` (Poisson threshold and periodic snapshot intervals,
  zero disables) and drop ordering that stops sampling and detaches before
  deleting. Attachment is unsafe and requires callback quiescence before
  Drop. Covered by a dedicated integration test binary.
- Safe process-wide callback registration in the new `rustfs_mimalloc::callback`
  module and crate-root re-exports: `register_error`/`clear_error`,
  `register_output`/`clear_output` and
  `register_deferred_free`/`clear_deferred_free` accept `&'static` closures
  instead of bare function pointer plus `arg` pairs. The trampolines keep the
  registration lock alive for the whole C call so re-registration can never
  race an in-flight invocation, contain panics with a loud abort instead of
  unwinding into C, and route concurrent calls correctly under upstream's
  v3.7.0 re-registration semantics. Registration entry points detect and
  refuse re-entrant calls from inside a callback (a clear panic-turned-abort
  instead of a registration-lock deadlock) with a dedicated regression test.
- The five remaining upstream legacy option spellings
  (`mi_option_large_os_pages`, `mi_option_eager_region_commit`,
  `mi_option_reset_decommits`, `mi_option_reset_delay`,
  `mi_option_limit_os_alloc`) as aliases beside the existing
  `mi_option_minimal_purge_size`, completing C-side option-name portability.
- Bind the offset-aligned allocation families for payload-after-header
  layouts (`mi_{malloc,zalloc,calloc,realloc,rezalloc,recalloc}_aligned_at`
  global and heap variants), the subprocess lifecycle and heap visiting
  (`mi_subproc_{main,current,new,destroy,add_current_thread,visit_heaps}`),
  and the heap block visitors (`mi_heap_visit_blocks`,
  `mi_heap_visit_abandoned_blocks`, `mi_theap_visit_blocks`), completing the
  previously unreachable `mi_subproc_profile` and `mi_block_visit_fun` FFI.
  The safe `Heap` wrapper gains the matching `*_aligned_at` methods; cached
  `ThreadHeap` contexts use the same entry points through their parent heap.
  Binding inventory grows to 159 bound functions and 150 FFI signatures.
- Global-allocator fast-path dispatch in `MiMalloc`: ordinary allocation,
  zeroed allocation and reallocation route to the native `mi_malloc`,
  `mi_zalloc` and `mi_realloc` entry points when the layout fits mimalloc's
  native guarantees (alignment within `MI_MAX_ALIGN_SIZE` and at least the
  requested size), mirroring upstream's own guards. The aligned APIs remain
  for genuinely over-aligned layouts, which previously also paid an extra
  call chain on every allocation.
- Sized free in the global `dealloc`: route through `mi_free_size_aligned`
  so small frees take mimalloc's page-metadata fast path and over-aligned
  small frees degrade safely to plain `mi_free`.
- Measured the dispatch and sized-free changes against the previous
  unconditional-aligned build (same v3.7.0 native, criterion, 25 samples,
  Apple Silicon macOS host): alloc+dealloc round trips via the
  `GlobalAlloc` path improved 13–23% for layouts up to 1 KiB
  (p < 0.05, two independent runs), 2–8% at 4–64 KiB, with one mid-size
  point inside noise. Unchanged helper microbenchmarks moved within
  code-layout variance; treat cross-build deltas below ~10% with caution.
- Closure-based heap introspection over the previously raw-only visitor
  FFI: `Heap::visit_blocks` / `Heap::visit_abandoned_blocks` and
  `ThreadHeap::visit_blocks` accept a `BlockVisitor` closure (page area,
  optional live block pointer, block size; return `false` to stop) instead
  of a bare `mi_block_visit_fun` plus `*mut c_void` arg. The trampoline
  keeps the caller state alive for the walk and contains panics with a
  loud abort instead of unwinding into C. Area-level visits report
  `block == None` per the upstream convention. The quiescence requirement
  (no concurrent allocation into or free from the heap during the walk)
  keeps the entry points `unsafe`.
- Safe `ThreadHeap::merge_stats_to_parent()` over
  `mi_theap_stats_merge_to_heap`, making long-lived cached worker contexts
  visible in `Heap::stats_json()` / `Heap::stats_print()` without waiting
  for thread exit or collection.
- `PprofProfiler::attach_subproc` over `mi_subproc_profile`, extending the
  native profiler to custom subprocesses created through
  `mi_subproc_new` and completing the reachability of the subprocess
  profiler FFI. The profiling crate's documentation now explains when to
  choose it versus the native pprof path (`rustfs_mimalloc::pprof`) and
  the heap-ABBA harness documents that its A/B contrast is the workload,
  not a build difference.
- Raw `mi_thread_heap_release` and unsafe `Heap::release_current_thread()`.
  Workers can release contexts before heap deletion while live blocks remain
  valid for frees. Further allocations from that heap on the releasing thread
  return null. Cached thread-heap aliases must be discarded before release.
- `mi_option_deprecated_unsafe_guarded_precise` at ID 31, preserving older Rust
  spellings. Precise placement uses the native MI_UNSAFE_GUARDED_PRECISE build
  control and requires alignment-contract care.

### Fixed

- Second full-project audit round (November 22): correct `HeapArea::used`
  documentation — upstream reports a live-block **count**, not bytes; document
  the heap-visit closure deadlock constraint (upstream holds the heap's
  context lock for the whole walk, so `Heap::thread_local`, `delete`,
  `destroy` or a nested visit of the same heap from inside the closure hangs);
  restore the native callback handler before clearing the Rust registration
  in `clear_error`/`clear_output`/`clear_deferred_free` so no message falls
  into a handlerless window; record the current session generation after a
  stale-generation ring clear during TLS flushes; stop charging
  `dropped_samples` on registry-lock contention (drains defer, nothing is
  lost); and strengthen the pprof ownership test to prove a failed retarget
  preserves the profiler's main attachment.
- Cache all build-ID-verified ELF segment offsets on Linux. Later reports can
  resolve segments absent from the first report, and cache hits avoid cloning
  the offset table.
- Make native pprof attachment explicitly unsafe to carry its callback
  lifetime contract. Track the attached subprocess so detach/Drop releases
  the correct registration. Stop sampling on detach, release the previous
  target before retargeting, and preserve ownership across repeated attach.
  Registrations are independent per subprocess and occupied slots reject
  competing profilers.
- Adapt the Windows static-CRT source transformation to numeric native
  startup controls, and update parser/THP probes for native macro and mmap
  changes. Check aligned-range eligibility and THP advice independently of
  explicit huge-page permission.
- Review-hardening fixes from the November 18 full-project audit: document
  that `mi_subproc_visit_heaps` and `mi_theap_visit_blocks` dereference their
  visitor unconditionally (unlike `mi_heap_visit_blocks`, `None` crashes),
  move the pprof profiler state-machine test out of the lib test binary so
  its profiler drop honors the callback-quiescence contract under parallel
  test runs, and refresh the one stale native pin reference in the overview.
- Correct `PprofProfiler` state and contract documentation: attaching stops a
  running profiler (the wrapper flag now mirrors that), sampling resumes via
  `start` alone after `stop`, and `base_file_name` documents native extension
  stripping plus the 1024-byte truncation. `mi_profiler_start`'s return value
  (already-running flag, not success) is documented on the sys declaration,
  and the `free_small_local` comment now states upstream's actual null
  handling. The xtask option-drift check no longer lets a renamed C option
  hide behind a shared numeric ID: a matching name or explicit alias is
  required, with a mutation test covering the legacy-alias rename case.
- Audit follow-ups for the maintenance tooling: `test-providers` defaults to
  the local working tree (`--registry-dependencies` opts out; the resolved
  source is printed), the crates.io sparse-index shard is computed from the
  crate name instead of the hardcoded `ru/st` path, the ABI projection pins
  every layout field's effective type through C11 `_Generic` (a same-size
  integer/pointer swap now fails, with a new mutation control), live-table
  contention drops are charged to their own session, and poisoned
  recorded-shard locks are recovered instead of silently skipped. CI now
  runs the test suite with the `debug_in_debug` feature on Ubuntu and
  Windows.
- Final audit sweep: `record_sample` skips the unwinder for events whose
  session already ended and drops a behaviorally dead ring branch; the
  redundant pre-tail TLS store in the sampler hot path is gone; the sys
  crate documents its uniform safety policy at the crate level with formal
  `# Safety` sections on the heap lifecycle and sized/aligned free entry
  points, `mi_wsize_from_size` documents its intentional overflow
  difference from the C macro, and the pprof module documents the
  per-subprocess native attach slots. Provider tests regenerate the isolated
  consumer lockfile on every run, criterion estimate parsing tolerates
  thousands separators, and a dispatched dry run without a matching git
  tag prints a note instead of surfacing the gap at publish time.
- Inherit integer-based page metadata lookup that removes ARM64 null-pointer
  arithmetic, incorporated directly from PR #1491. Validate the current native
  API, alignment and QSBR paths with Clang UBSan.
- Inherit native QSBR's per-heap delayed-singleton queue. Huge allocations
  and periodic maintenance poll bounded batches outside the queue lock,
  reclaiming pages left by exited threads after their grace periods complete.
  This applies to native host-adapted QSBR heaps through existing raw APIs.
- Inherit case-normalized ARM64EC CMake generator selection and matching
  redirect-DLL installation, addressing upstream issue #1492.
- Inherit acquire bitmap loads that synchronize heap deletion with concurrent
  page releases, including observations of cleared bits before heap metadata
  is reclaimed.
- Preserve `no_profile` when the latest upstream sampler is explicitly enabled
  through raw profiler APIs. Generate a source-checked MI_PROFILE=0 correction
  that forces the sample rate to zero and excludes enabled-profiler lookup,
  while retaining explicit snapshots and guarded allocation checks.
- Inherit heap-delete/remote-free lifetime fixes, failed thread/page-map
  initialization handling, profiler attachment generations and stopped-profiler
  free callbacks, pprof writes without stdio, Linux mapping offsets, commit/purge
  accounting corrections and QSBR page-retention fixes.
- Adapt native parser probes to upstream assertion/errno requirements. Match
  secure environment defaults in isolated-process option tests and verify
  programmatic configuration. Select the current CMake backtrace capability
  switch for the compiler-unwinder fallback CI check.

### Validation

- Refresh dev3 and merged-PR metadata on November 20. PR #1501 is merged;
  PR #1504 closed after direct upstream THP fixes. Verify 159 bound function
  names, 46 option IDs, 150 extern signatures and all eight ABI controls.
- Cover repeated attachment, occupied targets, custom subprocess detach/Drop,
  retargeting failure and native stop state. Add a compile-fail check requiring
  unsafe attachment and retain native default/secure/UBSan coverage.
- Verify the November 17 v3.7.0 release (47 upstream commits since the prior
  pin, merged through PRs #1499/#1500) against every guarded build patch
  anchor: QSBR header correction, MI_PROFILE=0 sampler guards and the Windows
  static-CRT startup compatibility sources all still apply unchanged.
- Confirm the v3.7.0 public header surface matches the previous pin: the only
  main-header delta is `MI_MALLOC_VERSION` 30602 → 30700 and a callback
  re-registration note; internal headers refactored page-map, bitmap and
  option-state plumbing without ABI impact. Recheck merged PRs #1471–#1500:
  no new exported APIs to bind.
- Refresh the six new dev3 commits and live PR metadata on November 15.
  Public API additions in this interval total zero. Recheck all four public
  API headers and the complete binding inventory.
- Include the upstream QSBR no-retention regression in native CI and add
  Clang UBSan API/alignment/QSBR tests on Linux and macOS.
- Refresh upstream and merged-PR metadata on November 13. The additional
  commit has no associated PR or public-header changes. Exercise heap deletion
  against four remote-free workers across small, large and singleton blocks,
  preserving outstanding allocations across deletion for later frees.
- Audit merged PR #1487 and direct incorporation of unmerged PR #1489. Read all
  four public-header diffs and verify 138 bound functions, 46 option IDs,
  129 extern signatures, nine callbacks, three layouts and seven ABI/option
  controls.
- Cover releasing used/unused worker heaps, idempotence, subsequent allocation
  failure, unaffected caller threads and live blocks freed after heap deletion.
  Exercise the new C export through C++ linkage and native on_free after stop.
- Add native secure-protection CI coverage and retain default/secure/debug,
  no_profile/no_hooks, override, provider and normalized archive checks. Record
  results and performance priorities in `REVIEW_0.7.5.md` and `UPSTREAM_REVIEW.md`.

## [0.7.4] - 2026-11-07

### Changed

- Reduce stable live-heap snapshot locking from two acquisitions to one per
  shard. Reserve growth and rebuilt tables outside locks, preserving concurrent
  admissions and pending realloc metadata.
- Pin pristine mimalloc source to v3.6.2 development commit `ea136f74`, 161
  commits after the previous v3.6.1 release pin. Numeric version is 30602;
  upstream's latest official release at review time remains v3.6.1.
- Synchronize all three published crate versions and internal requirements at
  0.7.4, including lockfile and installation examples.
- Inherit native secure free-list, reuse-delay and reciprocal-division changes,
  sealed process metadata, and experimental MTE/PAC implementations. Preserve
  MI_SECURE=4 for `secure`; default native MTE/PAC remain disabled. Document
  numeric target-CFLAGS controls and hardware/OS requirements; no speedup claim.
- Remove the now-unused FreeBSD/DragonFly libutil link dependency, retaining
  libexecinfo for native backtraces.

### Added

- `last_report_elapsed_micros()` and the overhead example's
  `last_report_elapsed_us` output cover the complete report path, including
  aggregation, symbolization and temporary cleanup.
- `Error::MetadataAllocationFailed` reports session queue/live-table reservation
  failures and supports retrying with smaller capacities.
- Raw `mi_theap_realloc_aligned` / `mi_theap_rezalloc_aligned` and unsafe
  `ThreadHeap::realloc_aligned` / `rezalloc_aligned`, following upstream PR
  #1477. Cached per-worker contexts support aligned buffer growth without
  another heap TLS lookup. Zeroed reallocation requires original zero
  initialization; failed reallocation preserves the original block.
- `mi_option_mte` at ID 54, available through the existing option APIs. This
  runtime control is effective only in a native MTE build on supported systems;
  it does not turn on MTE in default Cargo builds.

### Fixed

- Return a recoverable error when profiling metadata preallocation fails,
  including capacity overflow. Release partial storage and recorder ownership
  before a subsequent session starts.
- Clear pending global sample records and release their backing storage during
  `Profiler::stop` and Drop, after synchronizing registered TLS handoffs.
- Reconcile generated include directories when upstream headers are renamed,
  removed or change between files and directories. Replace generated symlinks
  without modifying their targets. Preserve unchanged header timestamps for
  incremental downstream builds.
- Require an explicit binding decision for every new public C export. Check
  the reviewed unbound-export list and reject stale exclusions when functions
  are bound or removed, preventing silent API omissions during upstream updates.
- Inherit upstream #1479's small-alignment realloc correction for offset
  pointers, pthread-key creation race correction, subprocess-destruction TLS
  cleanup fix, and heap-visitor page claiming before collection. Also inherit
  32-bit arena bounds, wasm32 page sizing and DragonFly mapping fixes.
- Correct `Heap::thread_local` and raw lookup documentation: upstream never
  returns null and can return an empty, unavailable context. `Some` does not
  imply allocation readiness. Deprecated upstream options have no effect in v3.

### Validation

- Refresh upstream on November 7 and confirm dev3 at `ea136f74`. The previous
  source commit `475aac0` passes all 48 CI jobs, including Windows static CRT,
  clang-cl, Linux/musl, macOS and Rust 1.95 compatibility.
- Add failing-before/passing-after header-layout and new-export regressions,
  plus generated-symlink isolation and stale API-exclusion checks.
- Audit all four public header diffs and merged PR metadata. API/ABI controls
  cover 137 bound functions, 46 option IDs, 128 extern signatures, nine callbacks
  and three layouts; existing option IDs and exposed layouts are retained.
- Add aligned reallocation null/grow/shrink/zeroing/alignment/failure contracts,
  an offset-pointer regression, C++ linkage coverage for both new exports and
  independent-process numeric/symbolic MTE option parsing checks.
- Retain the guarded standalone QSBR header correction, Windows static CRT
  compatibility, native parser/THP probes, isolated providers and package gates.
  See `UPSTREAM_REVIEW.md` and `REVIEW_0.7.4.md` for results, optimization
  priorities and target/hardware validation limits.

## [0.7.3] - 2026-11-02

### Changed

- Preserve unchanged exported-header bytes and timestamps, refreshing only
  changed files. Validate the QSBR correction and disjoint source/output paths
  before writing; reject overlap through existing path aliases as well.
- Reuse one prepared header tree and compiler configuration for each ABI-control
  run, eliminating repeated staging across matching and negative probes.
- Pin mimalloc to the official v3.6.1 release, `56dc5eb8` (numeric version
  30601), 25 commits after the previous validated development pin. The vendor
  source remains pristine; post-release 3.6.2/MTE development is excluded.
- Export a generated include tree with a guarded standalone QSBR declaration
  correction. Preserve C linkage in C++ and include the public base header;
  expose the corrected path through DEP_MIMALLOC_INCLUDE. ABI checks consume
  the same header transformation as downstream builds.
- Update Windows static-CRT entropy compatibility for the removed upstream
  weak initializer and new weak-context retry. Before CRT readiness, bypass OS
  entropy without consuming the real-failure warning; afterwards use native
  strong entropy/reseeding. Dynamic CRT builds retain unmodified native source.
- Inherit guarded arena/page/heap/process metadata, revised native secure
  levels and checked frees at MI_SECURE>=2. The Rust `secure` feature continues
  to select MI_SECURE=4. Inherit Windows image-memory guard handling, static
  override strdup fixes, and atomic native error-handler storage.
- Retain the upstream 4 MiB stats merge threshold, replacing 512 KiB to reduce
  merge frequency at the cost of parent-heap statistics freshness. Existing
  public options and startup environment controls remain available.
- Restore the upstream page-reclaim-on-free default to originating context only
  (`0`); configure before heap creation to allow all contexts (`1`) or disable
  reclaim on free (`-1`). The numeric option ID is unchanged.
- Group profiler hot reads in a 128-byte-aligned region, isolating them from
  sample-hit writes on both 64-byte and Apple Silicon 128-byte cache lines.
  Preserve the sampler's atomic ordering and session-generation contracts.
- Adapt the unpublished Rust ABI tool to syn 3's pointer and function-pointer
  AST without changing its C projection or negative controls.
- Keep all three crate versions and internal requirements at 0.7.3, and merge
  pending changes into this single shared section.

### Added

- Raw C23 `mi_free_sized` and `mi_free_aligned_sized` bindings, plus unsafe
  `MiMalloc::free_sized` / `free_aligned_sized` wrappers. The C23 aligned form
  takes alignment before size; both must match the original allocation.
  GlobalAlloc's forwarding behavior is unchanged.

- `rustfs-mimalloc-profiling/no_hooks` compiles out allocation observation in
  optimized builds and rejects sessions with `InvalidConfig`. Default behavior
  is preserved. Feature unification applies the opt-out to the full dependency
  graph, so it should be selected by the application.
- Allocator benchmarks for same-size/growing realloc and zeroed allocations,
  plus 1/2/4/8-worker same-thread allocation/free scaling. Include an explicit
  System comparison and a separate barrier-roundtrip control; cross-thread
  ownership transfer remains a distinct benchmark. No measured speedup is claimed.

### Fixed

- Defer fork-child cleanup so a child that only calls exec or _exit avoids
  traversing concurrently modified allocator state (#1456). Include macOS
  early malloc-zone child repair; that platform path requires zone override.
  Continued allocation after fork still needs quiescent allocator state, and
  general Rust/Objective-C fork safety is not implied.
- Retain `_Unwind_Backtrace` as native pprof's compiler-unwinder fallback,
  avoiding the missing LLVM `unw_backtrace` symbol (#1454). Native Cargo musl
  backtrace configuration remains opt-in.
- Correct the 64-byte-only hot-state isolation assumption and the threaded
  benchmark's claim to exercise cross-thread free-list contention.
- Keep the pure Mach-O symbol test enabled with no_hooks, preventing an unused
  helper from breaking all-feature Clippy on non-Apple targets. Session tests
  retain their hooks requirement; warning checks are not suppressed.

### Validation

- Recheck all public headers and merged/direct upstream changes. Cover 135
  bound functions, 45 option IDs, 126 extern signatures, nine callbacks and
  three layouts. C/C++ header/link tests and bootstrap-entropy controls join
  the release gates; no public option/layout changes are introduced.
- Extend clean-process option tests to cover default reclaim policy and all
  three explicit settings. Add a hot-state layout regression, explicit no_hooks
  CI coverage, and native secure/macOS override validation.
- Keep API/ABI controls, isolated providers, pressure tests and normalized
  archive validation. Record evidence and limitations in `UPSTREAM_REVIEW.md`
  and `REVIEW_0.7.3_2026-11-02.md`.

## [0.7.2] - 2026-10-25

### Changed

- Reuse one sample-output vector across global/TLS report drains and move its
  capacity growth outside sample-source locks. Preserve limits, FIFO order,
  source rotation, slot accounting and sampling defaults; zero TLS budget skips
  registry access.
- Hash release archives and frozen benchmark executables incrementally with a
  32 KiB payload buffer. Keep official-index/local-archive checksum agreement
  and the 64 MiB network archive bound; oversized archives fail without retries.
- Replace all nine repository-owned maintenance scripts and inline release
  logic with an unpublished Rust xtask. Preserve API/ABI controls, isolated
  provider/archive tests, registry checksum verification and ABBA quality/drift
  gates. Remove the unused actions/setup-python dependency from CI and releases.
- Keep the three allocator/profiler crates as default workspace members;
  maintenance dependencies are confined to xtask and stay outside published
  runtime dependency graphs.
- Synchronize all three crate versions, internal requirements and installation
  examples at 0.7.2; consolidate pending changes into this single section.
- Pin mimalloc to the official v3.6.0 release, commit `b18ab4ee`, 16 commits
  after the 0.7.1 development snapshot. Numeric version 30600 is unchanged.
- Document the upstream `MI_ARENA_PURGE_ON_FREE=1` CFLAGS opt-in, which processes
  expired purges during arena free. Keep it disabled by default pending workload
  RSS and latency measurements.

### Added

- Raw `mi_arena_area` and `mi_arena_contains` bindings, plus `ArenaId::area` and
  `ArenaId::contains` queries. Reserved regions include allocator metadata and
  possibly uncommitted pages; membership grants no allocation access rights.
- Arena query contracts cover separate exclusive reservations, real heap
  allocations, null membership, heap deletion and cross-thread queries. Header
  and ABI gates now cover 133 Rust functions, 124 extern signatures, nine
  callbacks, three public layouts and 45 option IDs.
- Linux/macOS native CI also checks allocation and arena contracts with the
  purge-on-free compile-time opt-in enabled.

### Fixed

- Normalize checked-out binding text before source mutation controls, including
  Windows CRLF, and require the layout mutation to match before rejecting it.
- Inherit native pprof Unix-epoch nanosecond timestamps and elapsed duration,
  atomic pthread-key publication/teardown, arm64_32 thread-pointer access and
  pinned-page guard handling from upstream v3.6.0.
- Remove the local Linux/Android `no_thp` source-generation workaround now fixed
  by upstream PR #1445. Compile native parser/PMD/advice probes against the
  unmodified source with four macro combinations and a dangling-else negative
  control; no longer suppress sign-compare diagnostics after PR #1447.
- Correct stale wrapper documentation about dedicated-heap/worker profiling;
  sampling works after native lazy activation. Retain Windows static CRT
  bootstrap compatibility and keep the vendored submodule pristine.

## [0.7.1] - 2026-10-21

### Changed

- Keep all three crate versions and internal requirements synchronized at 0.7.1;
  consolidate pending notes into this section. Build dependencies use `cc` 1.9.0
  and `find-msvc-tools` 0.1.15; the test-only `crc32fast` lock entry is 1.5.3.
- Advance mimalloc to V3.6.0 development commit `b5d94fe8`, 54 commits after
  `6f45cc52`. The numeric version remains 30600; the latest published upstream
  release remains v3.5.3. This pass includes nine merged PRs, detailed in
  `UPSTREAM_REVIEW.md`.
- Restore a single weak acquire-release CAS in remote free, replacing the
  earlier owned-page release-only branch. Inherit the private arm64 page-layout
  change, hashed small-page offsets and statistics-merge fixes.
- Correct native environment `K`/`KiB` scaling. Native profiling defaults are
  now actually 512 KiB per sample and 1 GiB per allocation snapshot interval;
  these are runtime-value fixes, not just comment corrections. Option IDs stay
  unchanged; hexadecimal integers work and zero-padded decimals remain invalid.
- Read Linux PMD size from sysfs. Mappings at least as large as detected pages
  above 8 MiB receive `MADV_NOHUGEPAGE`, independent of positive-advice alignment
  eligibility. Shorter mappings do not receive that negative advice.
- QSBR full pages follow `mi_option_page_full_retain`; delayed empty abandoned
  pages remain discoverable and can join a receiving same-heap context. Fresh
  allocation retries when reclaim releases an empty page. Reclaim-on-free policy
  is captured at heap creation; late TLS frees require runtime exclusion.

### Added

- Raw experimental `mi_heap_new_qsbr` FFI. Ordinary builds return null/ENOSYS;
  enabled builds need host C metadata and reader/grace-period hooks. There is no
  Cargo QSBR feature or owning safe Rust heap for this mode.
- `mi_option_unsafe_guarded_precise` at ID 31 while retaining the old Rust enum
  variant and glob imports. API/ABI gates cover 131 Rust function names, 45 option
  IDs, 122 extern signatures, nine callbacks and three public C layouts.
- Independent-process option coverage grows to 28 cases, including KiB suffixes
  and real native profiling defaults. Native callback tests reach dedicated heaps
  on the caller and a worker after lazy activation and exclude a nested callback
  allocation from sampling, including `no_profile` checks.
- Native C profiling/pprof tests join the focused CI suite. Linux also runs pprof
  with malloc override, including deterministic snapshot OOM and recovery tests.
- Document upstream `MI_NO_CXX_NEW_HANDLER` and `MI_NO_ALIGN_FALLBACK_WARNING`
  compile-time controls through target CFLAGS; default behavior is preserved.

### Fixed

- Inherit native pprof allocation-failure handling: abort an OOM snapshot before
  writing its output and release failed profiler/location allocations. Guard
  recursive allocation sampling during `on_alloc`, preserve sampling state on
  no-sample paths and avoid an oversized shift in exponential sampling.
- Native dedicated heaps/worker contexts are no longer permanently excluded from
  sampling. Activation is still lazy; the Rust sampling wrapper is independent.
- Remove the local Windows ImageBase patch now fixed by upstream PR #1443;
  dynamic CRT builds use upstream source. Retain static CRT bootstrap fixes and
  Linux/Android `no_thp` conditional compatibility, guarded against source drift.
- Inherit QSBR abandoned-page mapping, guarded sized-free, MSan syscall annotation,
  Emscripten builtin allocator, WASI preprocessing and relative-header fixes.
- Size the Rust profiler's temporary live-copy vector from retained occupancy.
  Stable empty snapshots reserve no vector storage; concurrent growth reserves
  outside the shard lock before copying. Retain realloc reservations and all
  sampled records without changing preallocated metadata or sampling defaults.
- Cover concurrent remote-free/content/reuse across 64 B, 4 KiB and 64 KiB blocks,
  and bounded native parser/PMD/advice controls. Clarify alignment obligations for
  unsafe option setters and caller-context scope for collection APIs.

## [0.7.0] - 2026-10-17

### Changed

- **Breaking (`rustfs-mimalloc-profiling`):** the default profiling core no
  longer selects an allocator. Install `SamplingAllocator<A>` around the
  application's `GlobalAlloc` provider. Both `mimalloc::MiMalloc` and
  `rustfs_mimalloc::MiMalloc` use the same recorder and pprof implementation.
- Keep the existing `SamplingMiMalloc::new()` and `Default` convenience API
  behind the explicit `rustfs-allocator` feature. Library adapters can depend
  on the core with `default-features = false`.
- Keep all three crate versions synchronized at 0.7.0 and refresh the locked
  libc resolution to 0.2.191. The pinned native allocator and ABI are unchanged.

- Restrict direct object parsing to uncompressed Linux ELF metadata, disabling
  unused format/compression features and removing the ruzstd decoder dependency.
  Backtrace symbolization keeps its existing features.

### Added

- Stateful-provider forwarding contracts for alignment, zeroing, realloc
  failure/in-place/move outcomes and cross-thread free, with deterministic
  live-record rollback checks independent of provider size classes.
- A shared behavior/release test suite run from independent Cargo workspaces
  for both providers. Provider requirements come from root workspace dependencies;
  resolved dependency graphs reject accidental inclusion of a second allocator.
- Default-core, optional compatibility API and dual-provider validation of the
  normalized published archive, plus stable/Rust 1.95 and platform CI checks.

## [0.6.1] - 2026-10-16

### Changed

- Manage all dependency version requirements in the root
  `workspace.dependencies`; member crates inherit them while retaining their
  feature selections and target-platform conditions.
- Raise the profiling test dependency `libflate` requirement from `2.1` to
  `2.3` and refresh the workspace lockfile, including `prost-derive`'s
  `itertools 0.14` resolution.
- Consolidate profiling release notes into this workspace changelog and link
  each crate README to the same source.

### Added

- Add a host C compiler ABI projection check for all 121 extern functions,
  nine callbacks and three exposed `repr(C)` layouts, complementing the
  function-name/option-ID inventory and runtime linkage tests. Negative
  controls reject return-type, callback-constness, layout-order and size-alias
  drift. CI runs the checks without adding allocator runtime overhead.
- Refresh the three-crate functional and performance review. The latest
  mimalloc `dev3` remains `6f45cc52`; no new upstream API requires another
  source or binding update in this pass.

### Fixed

- Validate release metadata and changelog on stable, pin every release job to
  the same source commit, and require locked dependencies. Validate the upstream
  Pyroscope CI baseline on Rust 1.95.0; run documentation and strict lint on stable.
- Preserve package archives before Cargo publication and verify official
  checksums when resuming an already uploaded version. Manual publication
  checks out the existing release tag for every validation and upload step.

## [0.6.0] - 2026-10-16

### Changed

- Pin mimalloc to upstream `dev3` commit `6f45cc52` (2026-10-16 review), after the
  **v3.5.4 interim** tag. The C source version remains 30504. This includes
  allocation/free improvements, adaptive full-page retention, cross-thread page
  reclamation, the arena/bitmap source reorganization, and bitmap rollback
  fixes through the 2026-10-16 review. Includes naturally aligned allocation
  size-class improvements, cache offsets, OS-page heap lifecycle/visiting fixes,
  and quiescent fork support. The large-range immediate-purge default is 32 MiB.
  Workload-specific throughput and RSS still require measurement.
- **Breaking:** match the experimental profiler ABI: add `on_snapshot` and use
  mutable heap pointers in allocation/free callbacks.
- **Breaking:** make runtime option setters/toggles unsafe because upstream
  option storage is non-atomic. Configure before starting threads or exclude
  all concurrent mimalloc accesses.
- Remove `rust-version` from the workspace and member manifests as requested;
  retain Rust 1.96.0 as an explicit CI compatibility check, not a Cargo MSRV.

### Added

- Add the independent `rustfs-mimalloc-profiling` companion crate, extracted
  from grafana/pyroscope-rs#572. It owns the sampling allocator, bounded event
  recorder, opt-in live allocation tracking, symbol/mapping resolution and
  pprof encoder. `Profiler` provides an exclusive recording session with explicit
  stop and Drop cleanup, returning owned profile bytes without an uploader or
  dependency on Pyroscope. The wrapper uses the matching allocator's
  `GlobalAlloc` interface; direct native allocations are outside its coverage
  and bounded recorder pressure can omit samples.
- Move allocator behavior, optimized profile quality, stress and benchmark
  validation alongside the profiling implementation. Keep the base allocator
  dependency graph free of profiling dependencies.

- Bound all four new upstream public APIs: `mi_thread_id_of`,
  `mi_heap_set_debug_fill_preserve`, `mi_theap_delete`, and
  `mi_theap_quiescent_abandon`. Added `MiMalloc::thread_id_of`,
  `Heap::set_debug_fill_preserve`, and unsafe `ThreadHeap::quiescent_abandon`.
  Context deletion remains raw FFI because it invalidates all cached aliases.
- Added a runnable custom allocation-tracking hook example for upstream #1396,
  enabled with `CFLAGS=-DMI_TRACK_CUSTOM`, with no default hot-path overhead.
- Added owner-query, quiescent foreign-context cleanup, context deletion,
  zero-initialization and direct-OS-page lifecycle regression checks.
- Added `MiMalloc::{expand,rezalloc,rezalloc_aligned}`, heap zero-allocation
  and reallocation helpers, and cached `ThreadHeap::{calloc,malloc_csize,
  zalloc_csize,realloc,rezalloc}`. Added 13 previously unbound public C
  allocation APIs; zero-growth, alignment and overflow behavior are tested.
- Added a public-header API inventory and option-ID parity check to CI,
  covering 130 Rust function names and 45 option IDs at the current pin.
- Opt-in `no_profile` builds to remove allocation profiling sampling and automatic
  `MIMALLOC_PROFILE` startup. Statistics, alignment, security/debug checks and raw
  profiler control ABI remain available; explicit snapshots have no allocation samples.
- `MiMalloc::profiling_enabled()` and `MI_PROFILE_ENABLED` capability queries that
  respect the linked sys crate's unified Cargo features.
- Default/no-profile ABBA driver and tests for disabled sampling, environment
  startup, feature unification, and retained secure/debug/statistics behavior.
- `Heap::thread_local()` and borrowed `ThreadHeap` allocation methods to avoid
  repeated TLS lookups when a worker alternates between heaps. The view cannot
  outlive its parent or be sent/shared across threads; allocations may still be
  freed on other threads. Global allocator and retention defaults are unchanged.
- Single-heap and alternating-heap benchmarks plus an A/B/B/A driver that
  checks baseline drift and candidate repeatability before reporting a speedup.
- Alignment, zeroing, cross-thread free, parent-deletion and compile-fail tests
  for cached heap views.
- Raw callback registration: `mi_register_error`, `mi_register_output`, and
  `mi_register_deferred_free`, with lifetime/concurrency contracts.
- Cross-thread free batch benchmarks and a Windows clang-cl C11 test job.
- Raw `mi_profiler_snapshot`, `mi_pprof_profiler_new`, and
  `mi_pprof_profiler_delete`; all four profiling interval/sample-rate options.
- Raw `mi_arenas_purge` and safe `MiMalloc::arenas_purge()` to process pending
  arena purges in the main subprocess. Expose `mi_option_stats_merge_threshold`
  and `mi_option_arena_purge_immediate_size`, plus renamed purge/stat-merge
  options and compatibility aliases for the prior Rust option names.
- Unsafe `MiMalloc::free_small_local{,_nonnull}` and matching raw FFI. The
  allocation's small page must still be owned by the calling thread.
- Aligned heap zero-allocation and reallocation, additional thread-local FFI,
  capacity hints, option diagnostics, and default/clamped option access.
- Integration tests for profiler callback ABI, sampled pprof output, effective
  malloc override and THP defaults; benchmark comparisons against `System` and
  the generic/local small-free paths.

### Fixed

- Require reporter-visible TLS registration before accepting allocation events;
  count registration contention and unavailable TLS as drops. Remove the
  allocation-side flush notification protocol and its hidden pending buffers.
- Correct allocation object counts by sharing the inclusion-probability weights
  with live heap tracking and rounding after stack aggregation. The former
  per-event integer division underestimated object counts for allocation sizes
  near the sampling interval.
- Replace interval-crossing loops and their deterministic fallback with one
  memoryless sampling step. Keep the unsampled path to a TLS countdown and
  use a FIFO TLS ring so partial drains do not move retained stacks.

- Inherit upstream Windows console detachment, ProcessPrng/legacy RNG loading,
  naturally aligned allocation, direct-OS-page cleanup, and inline-linkage fixes.
  Upstream #1428 adds array-reallocation contract tests.

- Updated the Windows static-CRT compatibility source and drift tests for
  upstream moving `src/theap.c` to `src/heap/theap.c`.
- Clarified raw constant-size free alignment and arena memory ownership
  requirements, and heap reallocation failure/alignment contracts.
- Declare Windows `__ImageBase` with explicit `extern` in C builds. Upstream's
  C++ linkage macro expands to nothing in C and accidentally defined BSS storage,
  shadowing the linker-owned PE base. Static UCRT used that false base for RVA
  lookups and crashed in `__acrt_tls2_supported` before `main`. Verify the symbol
  matches the OS module handle and the PE header in the isolated startup test.
- Inherit upstream #1420: invalidate cached thread heaps on heap destruction
  and collect pending cross-thread frees before resetting a destroyed page.
- Inherit upstream #1416: make the already-declared `mi_malloc_size` and
  `mi_malloc_usable_size` available even without malloc override; test their
  actual linkage and values.
- Inherit upstream #1419: use C11 atomics for clang C builds targeting MSVC,
  fixing ARM64EC ordering and avoiding unnecessary ARM64 barriers.
- Inherit upstream fixes for `mi_free_size` size-mismatch checks, Windows
  forced-exit handling and UWP compilation, Android syscall avoidance, and
  profiling-disabled builds. Keep the built-in pprof implementation enabled in
  `no_profile` so explicit raw snapshots remain functional.
- Defer full Windows static CRT initialization and strong RNG reseeding from
  the pre-CRT TLS callback to `.CRT$XCT`, after UCRT initialization. Keep
  weak seeds for early allocation bootstrap and TLS thread-exit cleanup.
- Use one resolved CRT setting for MSVC compiler flags and startup compatibility;
  distinguish `+crt-static` from `-crt-static` and honor encoded Rust flags.
- Check static CRT startup ordering before `main` in an isolated regression
  executable, including secure/debug/no-profile and release CI coverage.
- Enable `MI_MALLOC_OVERRIDE` on non-Windows override builds.
- Set `MI_DEFAULT_ALLOW_THP=0` with `no_thp`; disabling only explicit huge-page
  advice did not disable the runtime THP policy or its larger purge granularity.
- Track vendored C sources/headers for Cargo rebuilds and derive build metadata
  from `MI_MALLOC_VERSION`, preventing stale C objects after submodule updates.
- Configure pprof backtrace and file-output facilities for supported targets.
- Correct TLS/security documentation, remove the dead Windows TLS feature hook,
  strengthen small-free and borrowed-heap safety contracts, and reuse the text
  diagnostic buffer instead of copying valid UTF-8 output.

### Known upstream limitation

- V3.5.4 interim copies `profile_disabled=true` into new thread heaps without
  clearing it. Dedicated-heap and worker-thread profiling can remain inactive.
  Profiling stays experimental raw FFI; the integration test proves main-heap
  sampling in an isolated single-threaded process only.

## [0.5.6] - 2026-09-22

### Fixed

- Honor Cargo's `crt-static` target feature for MSVC builds instead of forcing
  `/MD`, allowing a Windows binary and the vendored mimalloc library to use the
  same static CRT (`/MT`) without a runtime DLL dependency.

### Added

- Added a Windows static-CRT CI job using `-C target-feature=+crt-static`.

## [0.5.5] - 2026-09-22

### Changed

- Updated the mimalloc submodule to upstream v3.5.3 (commit `d4881d3`).
- Updated the exposed build metadata version to `30503`.

### Fixed

- Inherited mimalloc's fix for exclusive arena allocations that cross child
  arenas, including managed regions larger than 16 GiB.
- Inherited fixes for over-aligned small allocation frees and local-dynamic TLS
  process initialization.

### Added

- Exposed V3.5.3's aligned constant-size free helpers as unsafe
  `mi_free_csize_aligned{,_nonnull}` FFI mirrors and `MiMalloc` methods.
- Exposed raw `mi_theap_alloc_new`, `mi_theap_alloc_new_n`, and
  `mi_theap_alloc_new_nothrow` FFI. These retain their upstream C++ OOM-handler
  semantics and intentionally have no safe Rust wrapper.

## [0.5.4] - 2026-09-16

### Changed

- Updated the mimalloc submodule to upstream v3.5.2 (commit `636510a`).
- Updated the exposed build metadata version to `30502`.

### Added

- Exposed mimalloc V3.5.2's word-size small allocation APIs:
  `mi_wmalloc_small`, `mi_wzalloc_small`, `mi_wsize_from_size`,
  `mi_malloc_csize`, `mi_zalloc_csize`, `mi_theap_wmalloc_small`,
  `mi_theap_wzalloc_small`, `mi_theap_malloc_csize`, and
  `mi_theap_zalloc_csize`.
- Added unsafe `MiMalloc` wrappers for constant-size and word-size small
  allocation fast paths.
- Exposed `mi_option_collect_merges_stats` and
  `mi_theap_stats_merge_to_heap` through `rustfs-mimalloc-sys`.
- Exposed mimalloc's experimental profiling hooks in `rustfs-mimalloc-sys`
  as raw FFI only.

## [0.5.3] - 2026-09-04

### Fixed

- Avoid passing MSVC-only compiler flags to Windows GNU/LLVM targets such as
  `x86_64-pc-windows-gnullvm`.

### Changed

- Centralized build-script target detection around Cargo's structured
  `CARGO_CFG_TARGET_*` values to keep OS, ABI, architecture, and vendor checks
  distinct.

## [0.5.2] - 2026-09-03

### Changed

- Updated the mimalloc submodule to upstream v3.5.1 (commit `34fbd7e`).
- Updated the exposed build metadata version to `30501`.

### Added

- Exposed mimalloc V3.5.1's `mi_free_small_nonnull` binding.
- Added Rust inline mirrors for `mi_free_csize` and `mi_free_csize_nonnull`.
- Added unsafe `MiMalloc` wrappers for small and constant-size free fast paths.

## [0.5.1] - 2026-08-26

### Added

- Exposed mimalloc V3's `mi_thread_set_in_threadpool()` through `rustfs-mimalloc-sys` and added a safe `rustfs_mimalloc::set_current_thread_in_threadpool()` wrapper.

### Fixed

- Ensure GitHub workflows check out the mimalloc submodule recursively so CI builds can find `c_src/mimalloc/src/static.c`.

## [0.5.0] - 2026-08-22

### Changed

- Switched mimalloc source from embedded code to git submodule (`microsoft/mimalloc`).
- Updated mimalloc submodule to v3.5.0 (commit `cd69707`).
- Simplified submodule update process: `git fetch` + `git checkout` in submodule directory.
- Pinned `codeql-action` to major version `v4` in CI workflow.

## [0.3.0] - 2026-08-22

### Added

- Added `homepage` and `documentation` fields to all Cargo.toml packages.
- Added `README.md` to `rustfs-mimalloc-sys` and `rustfs-mimalloc` sub-crates.
- Added `readme` field to sub-crate Cargo.toml files for crates.io display.

### Changed

- Updated workspace version to 0.3.0.
- Updated all documentation to reflect current MSRV (1.96.0).

### Removed

- Removed dead `win_direct_tls` feature (unused in build.rs and source code).

## [0.2.0] - 2026-08-22

### Added

- Added `README.md` to `rustfs-mimalloc-sys` and `rustfs-mimalloc` sub-crates.
- Added `readme` field to both sub-crate Cargo.toml files.

### Changed

- Raised MSRV from 1.85.0 to 1.96.0, matching the rolling support window for the latest three stable Rust release trains.
- Reduced the feature surface to behavior-changing options only; removed the no-op `extended` feature and fine-grained `secure_level_1..5` aliases.
- Removed the unstable `nightly_allocator_api` feature so the crate remains fully verifiable on stable Rust.
- Kept `secure` as the single heap-encryption feature and mapped it directly to mimalloc's upstream default `MI_SECURE=4`.
- Consolidated profile output collection into a shared internal FFI helper with preallocated callback storage.
- Changed low-level FFI aliases to use `core::ffi` platform C types.
- Distinguished owned heap handles from borrowed heap handles so `Heap::main()` and `Heap::heap_of()` do not delete heaps they do not own.
- Updated CI and release workflows to test only stable feature combinations that exist.

### Removed

- Removed dead `win_direct_tls` feature (unused in build.rs and source code).
- Removed `extended` feature; all stats/options/heap APIs are always available.
- Removed `nightly_allocator_api` feature.
- Removed `secure_level_1..5` fine-grained features.

## [0.1.0] - 2026-08-22

### Added

- Initial release.
- `rustfs-mimalloc-sys`: low-level FFI crate that builds and links mimalloc V3 (v3.5.0).
- `rustfs-mimalloc`: safe global allocator wrapper implementing `GlobalAlloc`.
- Heap and arena management helpers for advanced allocation control.
- Process memory information APIs: `MiMalloc::process_info()`, `MiMalloc::stats_json()`, `MiMalloc::stats_print()`, `MiMalloc::process_info_print()`, `MiMalloc::stats_reset()`.
- Runtime option APIs: `MiMalloc::option_set()`, `option_get()`, `option_enable()`, `option_disable()`.
- Features: `secure`, `debug`, `debug_in_debug`, `override`, `local_dynamic_tls`, `no_thp`.
- CI: 3-platform test matrix (Linux/macOS/Windows), musl cross-compile, MSRV check, lint, docs.
- Release workflow: tag-triggered + manual dispatch, crates.io publish, GitHub Release.
- 22 unit tests + 2 doc-tests + allocation benchmarks.

[0.6.0]: https://github.com/houseme/rustfs-mimalloc/compare/v0.5.6...v0.6.0
[0.5.6]: https://github.com/houseme/rustfs-mimalloc/compare/v0.5.5...v0.5.6
[0.5.5]: https://github.com/houseme/rustfs-mimalloc/compare/v0.5.4...v0.5.5
[0.5.4]: https://github.com/houseme/rustfs-mimalloc/compare/v0.5.3...v0.5.4
[0.5.3]: https://github.com/houseme/rustfs-mimalloc/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/houseme/rustfs-mimalloc/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/houseme/rustfs-mimalloc/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/houseme/rustfs-mimalloc/compare/v0.3.0...v0.5.0
[0.3.0]: https://github.com/houseme/rustfs-mimalloc/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/houseme/rustfs-mimalloc/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/houseme/rustfs-mimalloc/releases/tag/v0.1.0
