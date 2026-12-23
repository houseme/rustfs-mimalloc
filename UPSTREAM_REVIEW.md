# 0.8.2 upstream, allocator and profiling review

## Follow-up from 4d88579

The [16 dev3 commits](https://github.com/microsoft/mimalloc/compare/d47fc76a7c9a010a1d81cbdc98e5276e86eaf055...cce0fb43b0a35b3e43b60fe3b0252999e9206766)
advance the pin to cce0fb43 (3.7.4 development, 30704).
[PR 1557](https://github.com/microsoft/mimalloc/pull/1557) merged the
[3.7.3 release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.3)
into main3. PRs 1552 and 1554 were already included. The
[official Rust tree](https://github.com/microsoft/mimalloc/tree/2ee7ccfd8929cb22178d678b9855fdf1b10327b0/contrib/rust)
is identical at both branch tips. Only its README changed since d47fc76a.
The public C header changes are a version bump and a statistics comment.
No new Rust link target, C function or option requires a binding.

- **Arena reuse.** [Tail classification](https://github.com/microsoft/mimalloc/commit/671fc988)
  protects partially used chunks from ordinary small allocations.
  [Fallback search](https://github.com/microsoft/mimalloc/commit/3a6fb608)
  can use other bins under pressure. The native 64-bit test
  `arena-exclusive-any-bin` checks this with an exclusive arena. Measure
  allocation failures and tail latency under fragmentation together.
- **Handle validity.** Both Rust constructors now reject a null native ID
  even on nominal success, matching the official arena implementation.
  The representation test checks that an optional ID fits in a pointer.
  The reservation remains process-lived.
- **Fork.** [Upstream locking](https://github.com/microsoft/mimalloc/commit/549c34fa)
  protects process state across fork and bypasses dead worker locks in
  the child. No Rust callback safety guarantees change.
- **Global allocation.** The official allocator uses word-count small
  calls. A local candidate used byte-count small calls to preserve exact
  request sizes. With the same new C pin, macOS arm64 Criterion runs
  used 30 samples and two seconds per case in ABBA order. Control times
  changed from 2.3203 to 2.5073 ns (64 bytes), 3.8108 to 2.7633 ns
  (1024 bytes) and 6.1531 to 6.4845 ns (4096 bytes). All exceeded the
  5% drift limit. The candidate was discarded. Retest fixed-size code
  generation separately from dynamic-layout throughput on an idle host.

## Follow-up from e3668c2

The [next 15 commits](https://github.com/microsoft/mimalloc/compare/9284bdd5aeeb0182a9e734892ae14031fd7297d7...d47fc76a7c9a010a1d81cbdc98e5276e86eaf055)
touch 12 files. The dev3 pin is now d47fc76a (30703).
[PR 1552](https://github.com/microsoft/mimalloc/pull/1552) gates two private
zeroing resize helpers on allocator API availability.
[PR 1554](https://github.com/microsoft/mimalloc/pull/1554) corrects the CMake
example. Neither introduces a public API. The main3 reference and dev3
Rust sys sources are unchanged from the first review below.

- **Alignment.** The [native fix](https://github.com/microsoft/mimalloc/commit/95b0bc23)
  preserves natural alignment across small-page cache offsets. Reusing
  one block can miss a page-start defect. The new worker test retains
  batches across refills, verifies zeroing and checks for overlapping writes.
- **Allocation cost.** Cached workers can use unsafe `ThreadHeap::alloc`
  and `alloc_zeroed` with a Rust layout. They bypass the aligned entry
  point when ordinary alignment suffices. Keep the worker context alive
  through each call. Compare `heap_lookup/cached_layout` with
  `cached_aligned` using the same free. No speedup is assumed.
- **Follow-up.** Measure fresh page fills separately from steady-state
  reuse because randomization moved to the second extension. Compare
  Apple arm64 and Linux independently given their differing metadata
  placement. Include remote-free tail latency and resident memory.
  The [Linux forwarding fix](https://github.com/microsoft/mimalloc/commit/d47fc76a)
  warrants a dedicated embedded-musl link check beyond static musl testing.

### Cached worker measurements

On macOS arm64, the same release binary ran 40 samples per case with
one second of warmup and three seconds of measurement. A uses
`cached_aligned`, B uses `cached_layout`. Both request 8-byte alignment.
Values are Criterion point estimates in nanoseconds per allocation/free.

| Request bytes | A1 | B1 | B2 | A2 | A2 vs A1 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 3.2343 | 2.6549 | 3.0898 | 2.4991 | -22.73% |
| 4096 | 6.0846 | 5.8461 | 6.0640 | 5.9833 | -1.66% |

The small control exceeded the 5% drift threshold. For 4096 bytes the
candidate estimates straddle the final control. Neither case establishes
a repeatable improvement. These runs do not measure page-aligned resizing.

## Initial revision and merged work

The review starts at [b12753a](https://github.com/houseme/rustfs-mimalloc/commit/b12753ac3db20c2d18e5a89a0411413d3fcd1785).
The three crates retain version 0.8.2, Rust 2024, stable validation and no
declared MSRV. The shared changelog has a single 0.8.2 section. The dependency
examples on crates.io remain on 0.8.1 pending publication.

The [native update](https://github.com/microsoft/mimalloc/compare/dc306530b57b12e3ab93d10bc176c8a2d2d2fc79...9284bdd5aeeb0182a9e734892ae14031fd7297d7)
includes 35 direct dev3 commits across 45 files, with no intervening merge.
The native version remains 30703, the statistics schema remains 7 and
the profiler table version remains 2. The [main3 Rust implementation](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)
still tracks v3.7.2. The [dev3 Rust tree](https://github.com/microsoft/mimalloc/tree/9284bdd5aeeb0182a9e734892ae14031fd7297d7/contrib/rust)
is unchanged since the previous pin. The public profiling header did change.

GitHub's merge history since November 30, 2026 includes the following PRs.
All four merge commits were already ancestors of the previous pin.

| PR | Base | Effect |
| --- | --- | --- |
| [#1530](https://github.com/microsoft/mimalloc/pull/1530) | main3 | Release v3.7.2 |
| [#1535](https://github.com/microsoft/mimalloc/pull/1535) | dev3 | Address build warnings seen during CPython integration |
| [#1536](https://github.com/microsoft/mimalloc/pull/1536) | dev3 | Repair the CPython WASI build |
| [#1531](https://github.com/microsoft/mimalloc/pull/1531) | dev3 | Add heap page accounting and veto callbacks, already bound here |

[#1548](https://github.com/microsoft/mimalloc/pull/1548) closed without a merge.
The previous pin already included guarded size suffix handling.

## Findings and changes

1. **Major · profiler layout on upgrade.** At
   [the previous declaration](https://github.com/houseme/rustfs-mimalloc/blob/b12753ac3db20c2d18e5a89a0411413d3fcd1785/rustfs-mimalloc-sys/src/lib.rs#L296-L299),
   the placeholder array had one pointer. With the [new header](https://github.com/microsoft/mimalloc/commit/5ec4bab0b81f81d7f91355de5f64c97e5d5e06f2),
   the compiler probe reported a 16-byte Rust projection against a 1032-byte
   C declaration on arm64. The binding now computes the maximum slot count
   at target pointer width. Actual callback records contain a size prefix
   and only the rounded, capped payload. Use `mi_profiler_sample_data_t::payload`
   on the raw pointer. It does not borrow an entire maximum-sized object.
   Test cases exercise 0, 9, 1024 and 1025 requested bytes across allocation
   and free, including a build with sampling disabled.
2. **Major · usable allocation capacity.** The old
   [MiMallocExcess path](https://github.com/houseme/rustfs-mimalloc/blob/b12753ac3db20c2d18e5a89a0411413d3fcd1785/rustfs-mimalloc/src/allocator.rs#L211-L245)
   trusts the native usable-size output. A sampled allocation can begin after
   the native block start. The [native correction](https://github.com/microsoft/mimalloc/commit/a09d63ae60051f36654ce225d8acfc3177ca29f2)
   computes the accessible extent for interior pointers. A serial Rust
   integration test now observes actual samples and checks both `mi_umalloc`
   and `mi_uzalloc` against `mi_usable_size`.
3. **Major · lifetime and concurrency.** [Sampled frees](https://github.com/microsoft/mimalloc/commit/3181d72e3ea727525cdbf5eee3a099faeed2e96a)
   now synchronize with heap deletion. Never drop or destroy an owning
   heap from a profiler callback. Detachment still requires independent
   callback quiescence. [Subprocess destruction](https://github.com/microsoft/mimalloc/commit/9f9e74df950e69fdcd4d7739c3c36a90d375066a)
   releases its main heap pages as well. The old binding comment incorrectly
   suggested that these blocks survived. Ordinary `mi_heap_delete` retains
   its distinct live-block migration contract. [Heap visitation](https://github.com/microsoft/mimalloc/commit/6428db52e2ccb5f888609b0937b39ad61f5fe39f)
   also checks page identity across callback-driven reuse.
4. **Minor · diagnostics and compatibility.** The [restored implementation](https://github.com/microsoft/mimalloc/commit/acb0711879f2244b48b1cb1d016943ad8df34639)
   of the deprecated `mi_stats_merge` delegates to `mi_stats_reset`. Both
   transfer counters into the subprocess. [Native snapshots](https://github.com/microsoft/mimalloc/commit/496d07cedcfde3b324e8a0637dad627794af8a71)
   use atomic reads while workers merge statistics. Per-counter consistency
   does not provide a single global snapshot instant.

## API coverage

The public C header diff introduces no new function name or option ID.
This refresh fills 36 raw binding gaps including the newly linkable
`mi_stats_merge`. The inventory resolves `#[link_name]` so sized reallocations
are compared by native symbol. It covers all 186 main3 targets and all 201
dev3 targets, including the experimental profiling module. The two realpath
bindings follow the native WASI exclusion. The 25 reviewed C-only exclusions
are listed in [the inventory](xtask/unbound-exports.txt).

`Heap::alloc`, `Heap::alloc_zeroed` and unsafe `Heap::dealloc` accept a
`Layout`. The standard allocator adapter shares their allocation dispatch
and retains general free for fitting layouts. Existing fallible heap
constructors and the arena reservation API remain intact. `ArenaId::as_raw`
supports native interoperation. `Heap::merge_stats_to_subproc` complements
the worker's `ThreadHeap::merge_stats_to_parent`. Raw hooks, external memory
management and explicit runtime shutdown stay in the sys crate.

## Performance and follow-up measurements

- **Heap selection.** [Collection on a new worker](https://github.com/microsoft/mimalloc/commit/0a9c2d5a358d6994c23a994db21203c59468d91c)
  no longer creates a thread heap just to collect it. For frequently reused
  heaps compare explicit layout allocation with a cached worker context.
  The new `heap_lookup/heap_layout` case uses the same free as the aligned
  control. On local macOS arm64, the 64-byte and 4096-byte control times
  drifted by 12.4% and 12.6% respectively. Longer runs also exceeded the
  5% repeatability limit. No throughput gain is inferred.
- **Reuse policy.** The [first free-list extension](https://github.com/microsoft/mimalloc/commit/25f2c9115031f15381d70cf5b6a1f1e18288e3ba)
  changes cache placement. [Delayed reuse and hold-back](https://github.com/microsoft/mimalloc/commit/fdc988c7fc81119b23fec35dbd31ea573eafb309)
  now default to secure level 4. Retest remote-free p99, RSS and 8/16-byte
  excess-capacity resizes on isolated hardware before drawing conclusions
  from previous-pin measurements.
- **Profiling.** Reuse the caller's statistics buffers for frequent polling.
  Measure allocation latency during snapshots separately from report cost,
  including sampled frees during heap shutdown. Keep drop counters and
  report backlog alongside timings. Arena dumps temporarily pause purging
  and belong outside latency-sensitive workloads.

## Verification

The local C ABI projection checks 229 functions, 10 callbacks and three
layouts, with ten matching and mutation controls. Clang also compiled the
projection for i686 Linux musl, x86-64 and arm64 GNU Linux, and x86-64
Windows GNU. These are compile checks. Local runtime coverage includes
the Rust workspace, isolated allocator providers, native upstream tests
and UBSan on macOS arm64. Runtime teardown, large OS reservations and
external memory hooks receive link coverage without invoking those
process-wide operations in the allocation tests.

---

# 0.8.1 delayed arena purge review — 2026-12-17

`git pull --ff-only` confirmed project base `f929851`. The dev3 pin
advances from `1f767f42` to `dc306530` by one direct commit. Main3 remains
at `a959ed11` and the latest tagged release is v3.7.2. The merge search
since December 14 found no new PRs. The public C headers and official
Rust source have no changes in this range.
[Upstream diff](https://github.com/microsoft/mimalloc/compare/1f767f420134c7502e0fbe019409db0672a70038...dc306530b57b12e3ab93d10bc176c8a2d2d2fc79) ·
[Official Rust source](https://github.com/microsoft/mimalloc/tree/main3/contrib/rust)

The delayed purge path publishes its request after marking the slices as
free. This closes a window where the concurrent purger could clear the
request while the range was still unavailable. Immediate purge executes
before releasing ownership of the range.

For workloads that free arena-backed buffers in bursts, prioritize
measuring time to RSS recovery and p99 allocation latency while varying
purge delay and concurrent collection. Track purged bytes and page faults
alongside RSS so that prompt reclamation can be weighed against reuse
costs. The existing nonempty growth measurements remain scoped to the
previous pin and the reserved and copied growth paths.

---

# 0.8.1 zeroed growth from nonempty buffers — 2026-12-14

`git pull --ff-only` confirmed project base `de26b4b`. Microsoft dev3
still matches the pinned `1f767f42`. Main3 remains at `a959ed11` and the
latest release is v3.7.2. The merge search since December 12 found no new
PRs. The public C headers and official Rust bindings have no delta from
the previous audit. The page-accounting and guarded option changes are
already covered by the current bindings.
[dev3 comparison](https://github.com/microsoft/mimalloc/compare/1f767f420134c7502e0fbe019409db0672a70038...dev3) ·
[official main3 Rust source](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)

## Performance review

The Linux arm64 musl release probe grew an initialized 8 MiB prefix to
32 MiB. The in-place case reserved 64 MiB. The moved case used the same
alignment and disabled adjacent expansion and remapping to isolate copying.
The sample checked the prefix and zeroed tail after measuring. Each
implementation had 8,192 observations per case in a single pinned process.

| Growth | p99, Rust clear → native sized | Minor faults/op, median | RSS delta, median |
| --- | ---: | ---: | ---: |
| In place | 396.5 → 8.2 µs | 139 → 0 | 23.99 → 0 MiB |
| Copied move | 1,007.0 → 1,030.8 µs | 146 → 146 | 24.01 → 24.02 MiB |

Major faults were zero. RSS was sampled immediately after growth, before
reading the payload. Initial process-level latency runs exceeded the 5%
drift gate. The reported interleaved run passed at 1.46% and 3.30% baseline
p99 drift, respectively. The copied move result falls within that drift.

For callers with a known upper bound, pair `malloc_reserve` or
`zalloc_reserve` with `rezalloc_sized` on the original heap. The Rust API
example covers failure cleanup and prefix preservation. The generic
`Allocator::grow_zeroed` implementation keeps its existing dispatch for
nonempty blocks. A follow-up comparison should cover first-touch latency
under full writes, remapping, realignment, and `MiMallocExcess` capacity
before changing that shared path.

---

# 0.8.1 zeroed growth from empty allocations — 2026-12-13

`git pull --ff-only` confirmed project base `2e2fb1a`. Microsoft dev3
still matches the pinned `1f767f42`, and main3 remains at `a959ed11`
(v3.7.2). The recent merge search found no new PRs. Page accounting
from PR #1531 and the guarded option changes derived from PR #1548 are
already included. The C headers and official Rust source have no new
changes since the previous audit, including the experimental profiler
bindings and statistics version constant.
[dev3 comparison](https://github.com/microsoft/mimalloc/compare/1f767f420134c7502e0fbe019409db0672a70038...dev3),
[official Rust tree](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust),
[#1531](https://github.com/microsoft/mimalloc/pull/1531),
[#1548](https://github.com/microsoft/mimalloc/pull/1548)

## Performance review

The shared `Allocator::grow_zeroed` previously allocated an uninitialized
block and wrote its entire returned span when growing from an empty
allocation. It now calls the allocator's existing `allocate_zeroed` path.
This lets mimalloc use fresh zeroed OS pages without writing the payload
upfront. `MiMallocExcess` still explicitly initializes any extra usable
capacity it returns.

The macOS arm64 probe used locked release builds with Rust 1.100.1 and the
same native pin. In each fresh process, it grew a zero-sized `Layout` to
128 MiB aligned to the OS page size. It queried `mincore` for the 8,192
payload pages before reading them, then checked zero bytes at the
beginning, middle, and end, including the end of any extra returned capacity. In the
baseline/candidate/candidate/baseline sequence, both baseline rounds
reported 8,192 resident payload pages and both candidate rounds reported
zero, for each of `MiMalloc`, `&Heap`, and `MiMallocExcess`. The probe
measures immediate payload residency, without attributing timing or
whole-process RSS.

The same locked test on Linux arm64 used static musl binaries in an offline
container. Both baseline rounds reported all 32,768 4 KiB pages resident.
Both candidate rounds reported 511 resident pages for `MiMalloc` and
`&Heap`, and 512 for `MiMallocExcess`. All sample reads returned zero.

- For growth from nonempty blocks, compare native sized zeroing with the
  current tail clear under in-place growth and movement. Include changed
  alignment and extra usable capacity. Record committed bytes, page faults
  and latency under both sparse and full writes.
- For frequent statistics collection, prefer the existing owned or reusable
  buffers where callers can avoid allocation and copying. Measure JSON
  formatting cost independently of pprof reporting and allocator latency.

Focused allocator tests, default and all-feature release workspace tests,
Clippy, rustdoc, API and ABI checks, and the 0.8.1 version check passed.

---

# 0.8.1 official Rust API and musl embedding review — 2026-12-12

`git pull --ff-only` confirmed project base `a14c9de`. The mimalloc dev3
pin moves from `54c1ee39` to `1f767f42` across eight direct commits. Main3
remains at `a959ed11` and the latest tagged release is v3.7.2. The range
contains no new PR merge. PR #1531 remains part of the pin. PR #1548
closed without merging after the size-suffix change landed directly as
`a192450e`.
[dev3 comparison](https://github.com/microsoft/mimalloc/compare/54c1ee39c163673fdd8eaabcea4963616213ecde...1f767f420134c7502e0fbe019409db0672a70038),
[#1531](https://github.com/microsoft/mimalloc/pull/1531),
[#1548](https://github.com/microsoft/mimalloc/pull/1548)

The official main3 Rust tree is unchanged. On dev3, the official Rust
code adds a `profile` module, a statistics-version constant, bindings for
two realloc options and one deprecated region query, and C-header tests.
It also renames its sys crate to `libmimalloc-sys` in preparation for
publishing. The C exports and layouts are unchanged in this range.
This project adds `MI_STAT_VERSION` and the deprecated
`mi_is_in_heap_region` binding. The experimental profiling ABI and both
realloc options are already exposed here. The crate names and feature
configuration follow the existing project interface.
[Official main3 Rust tree](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust),
[Official dev3 Rust tree](https://github.com/microsoft/mimalloc/tree/1f767f420134c7502e0fbe019409db0672a70038/contrib/rust)

## Performance review

- The upstream fixed TLS model uses pthread keys for allocator-local state
  when embedded in a pthread-based libc. In an arm64 Linux musl object
  built with that model, the old pin emits TLS symbols `__mi_slot_fast`
  and `__mi_thread_locals`. The new pin emits neither symbol and links to
  the pthread key functions. The new build also compiles with `weak` and
  `PAGE_SIZE` macros defined. This covers compilation and code generation.
  Measuring first allocation and worker teardown requires a runtime with
  real libc-provided slots and the embedding configuration from #1550.
  [Embedding discussion](https://github.com/microsoft/mimalloc/issues/1550)
- Guarded size bounds and the sampling interval accept suffixes such as
  `2KiB`. Isolated startup processes check all three options, including
  builds where the secure environment policy suppresses overrides. To
  tune guarded sampling, measure sample density and allocation-tail
  latency under the application distribution.
- `Allocator::grow_zeroed` still clears the returned tail in Rust. For
  large reserved blocks, compare it with native sized zeroing and track
  RSS alongside copying and p99. Keep tests for changed alignment and
  excess usable capacity when evaluating that path.

The generated Windows static-CRT RNG test fixture now uses the upstream
`is_weak` field. Compile-time Cargo metadata uses `RUST_MIMALLOC_` names
so native option lookups skip those values. The API inventory checks 202
Rust functions and 48 option IDs. The C projection checks 193 native
signatures and the statistics-version constant. macOS workspace tests,
eight upstream C tests, and static arm64 musl API and option tests passed.
The upstream FreeBSD QEMU job passed all 16 tests in its secure suite and
then failed while copying artifacts from the guest with rsync.
[Upstream FreeBSD job](https://github.com/microsoft/mimalloc/actions/runs/48843516820/job/150189566681)

---

# 0.8.1 reserved growth and page accounting — 2026-12-10

`git pull --ff-only` confirmed project base `d657866`. The mimalloc dev3
pin advances from `524664ed` to `54c1ee39` across 75 commits. Main3 remains
at `a959ed11`, the v3.7.2 release merge. PR #1531 merged into dev3, and
its follow-up changed the page callback to reserve/acquire/release events.
The prior compiler and WASI fixes (#1535 and #1536) remain in the pin.
PR #1533 closed without merging, and the MinGW TLS report #1538 is closed.
[Native comparison](https://github.com/microsoft/mimalloc/compare/524664edb4f4724d9c50b27bea596d53253f28c8...54c1ee39c163673fdd8eaabcea4963616213ecde),
[#1531](https://github.com/microsoft/mimalloc/pull/1531),
[page callback follow-up](https://github.com/microsoft/mimalloc/commit/9d9dc0c014),
[#1533](https://github.com/microsoft/mimalloc/pull/1533),
[#1538](https://github.com/microsoft/mimalloc/issues/1538)

The official `contrib/rust` tree is identical to the previous dev3 pin.
Compared with main3, its only differences are package/README versions and
the C version constant in the sys binding. This project mirrors the new
public C headers directly. The API inventory covers 201 Rust functions
and 48 option IDs. The ABI check covers 192 native signatures, nine
callbacks, page event discriminants and three layouts.
[Official Rust source](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)

- The four reserve-allocation functions are exposed in `rustfs-mimalloc-sys`
  and on `MiMalloc` and `Heap`. Reservation is best-effort. Cross-heap
  reallocations now fail with the old allocation intact. `mi_expand` can
  grow eligible single-block pages beyond their existing usable size.
- Raw hook tables gain `on_page` and replace the unused in-place realloc
  field with `reserved1`. The table still uses native version 2. `no_profile`
  keeps explicit snapshots and page hooks available and blocks allocation
  sampling. Statistics formats report OS page extensions and remaps under
  schema version 7 through the existing JSON and text APIs.
- Other changes include atomic page block size for concurrent visitors,
  smaller thread-heap metadata, the default page-map free path on 32-bit
  systems, and smaller arena reservations on Apple targets with constrained
  virtual address space.

## Performance review

In the upstream release-mode `test-remap` workload on macOS arm64, two
arrays grew to 64 MiB each. The ordinary allocation run moved 228 of 2,394
linear-growth reallocations and 432 of 864 geometric-growth reallocations.
The run with a 64 MiB reservation per array moved zero of 3,654 linear-growth
and zero of 1,008 geometric-growth reallocations. The workload verifies the
preserved bytes. The runs establish movement counts for this setup. Timing
and RSS require a controlled comparison.

- Prioritize growing large reusable buffers with a known maximum, where
  fewer moves can reduce copying. Measure committed bytes alongside RSS,
  virtual address space, remap counts and p99 under realistic concurrency.
- Compare native sized zeroing against Rust `Allocator::grow_zeroed`, which
  currently clears the tail in Rust. Include reserved and ordinary blocks,
  in-place and moved growth, and `MiMallocExcess` buffers whose returned
  capacity also has to be initialized.
- Keep page-accounting hooks short and allocation-free on the observed
  heap. Measure contention and the cost of veto/retry separately from
  the allocation path with no hook registered.

## Verification

Default and all-feature release workspace tests passed on macOS arm64.
The Linux arm64 sys suite passed with default features and with
`secure,debug,override,no_profile`. Seven focused upstream C tests passed.
The native amalgamation compiled for 32-bit Windows GNU and wasm32 WASI.
The new tests cover reserve growth and zeroing, cross-heap rejection,
and page-callback veto rollback and release accounting.
[Upstream CI](https://github.com/microsoft/mimalloc/actions/runs/48449993840)

The first downstream CI exposed two build-integration regressions. The
new native pprof constructor requires a backtrace implementation, so Linux
musl now enables the upstream compiler unwinder and native unwind tables.
Static Linux arm64 musl tests verify native pprof has samples when enabled
and writes an empty explicit snapshot in `no_profile` mode. With
`MI_TRACK_CUSTOM`, the new release free path skipped the usable-size
calculation. A guarded build correction keeps the size calculation for
the opted-in free hook. The example validates matching allocation and
free sizes.
[First downstream CI run](https://github.com/houseme/rustfs-mimalloc/actions/runs/48500762227)

---

# 0.8.1 live reallocation review — 2026-12-09

`git pull --ff-only` confirmed project base `b52b6b7`. The recorded dev3
pin `524664ed` still matches Microsoft dev3, and main3 is still at
`a959ed11` (v3.7.2, PR #1530). The merged PRs #1535 and #1536 are already
included. PR #1533 remains open. On #1538 the reporter said the Win32 TLS
change worked in their setup. The repository's Windows GNU suite passed
on the previous project revision and covers the static Rust build.
[dev3 comparison](https://github.com/microsoft/mimalloc/compare/524664edb4f4724d9c50b27bea596d53253f28c8...dev3),
[#1530](https://github.com/microsoft/mimalloc/pull/1530),
[#1535](https://github.com/microsoft/mimalloc/pull/1535),
[#1536](https://github.com/microsoft/mimalloc/pull/1536),
[#1533](https://github.com/microsoft/mimalloc/pull/1533),
[reporter follow-up](https://github.com/microsoft/mimalloc/issues/1538#issuecomment-7508361666),
[Windows GNU suite](https://github.com/houseme/rustfs-mimalloc/actions/runs/47960570961/job/147121585381)

The two upstream refs have no new public C or Rust changes since the last
audit. The main3-to-dev3 Rust delta remains limited to package and README
versions plus the numeric C version in `contrib/rust/sys`. The local ABI
and API checks cover the existing bindings at C version 30703.
[Official Rust implementation](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)

## Performance review

- `PendingReallocation::finish` now removes a moved block's old record
  in one hash-table lookup while holding the shard mutex. Failed or
  in-place reallocations still access the entry in place. An old session
  token still exits before accessing the table. The shard membership update
  remains under the lock, and replacement sampling happens afterward.
- The next measurement should separate failed, in-place and moved
  reallocations and track the cost of holding the shard lock. Record
  p99 and sample loss at several live-set occupancies, with periodic
  reports and cross-thread frees. The deallocation path also has a
  candidate for reducing duplicate probes. Check allocation-free
  behavior for membership-filter hits and full tables before changing it.
- Simulate high direct TLS-slot occupancy in a native Windows process and
  record the fallback frequency and first-allocation and teardown p99.
  The upstream reporter confirmed the compatibility fix. Local throughput
  and latency deltas remain unmeasured.

The live-reallocation tests passed, including a moved allocation, failure
under capacity pressure, and a stale move whose old address was reused in
the next session. Default and all-feature release workspace
tests and the two isolated release provider tests passed, alongside API,
ABI, Clippy and rustdoc checks.

---

# 0.8.1 Windows TLS refresh

After pulling `eb75c15`, the submodule advances from `2489e253` to
`524664ed` on dev3. The C version remains 30703. The range has two direct
commits. `cdac5422` moves two allocator-local variables to Win32 TLS when
the default Windows TLS model is selected, covering MinGW's reported
thread-detach issue #1538. `524664ed` adjusts upstream Alpine/QEMU CI.
Main3 remains at the v3.7.2 merge #1530. PRs #1535 and #1536 were already
included, and #1533 remains open.
[Upstream comparison](https://github.com/microsoft/mimalloc/compare/2489e253aa8ecf8b4d7dc4b80cf701edf600b599...524664edb4f4724d9c50b27bea596d53253f28c8),
[#1538](https://github.com/microsoft/mimalloc/issues/1538),
[#1530](https://github.com/microsoft/mimalloc/pull/1530),
[#1535](https://github.com/microsoft/mimalloc/pull/1535),
[#1536](https://github.com/microsoft/mimalloc/pull/1536),
[#1533](https://github.com/microsoft/mimalloc/pull/1533)

The two commits add internal Win32 helpers. Public C headers and official
Rust source have no changes in this range. The official allocator, heap,
arena and build code still match main3. The official sys source differs
from main3 in `MI_MALLOC_VERSION`. The binding inventory checked 197
Rust functions and 46 option IDs. The ABI projection checked 188 native
signatures, nine callbacks and three C layouts.
[Official Rust source](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)

## Performance and correctness follow-up

- Under the default Windows TLS model, reads of the two slots now go
  through the thread environment block. The code tries the 64 direct
  slots first and reads the expansion array when necessary. With emulated
  TLS forced at compile time, the old x86 and x86-64 objects reference
  `__emutls_get_address` and the new objects use Win32 TLS without that
  reference. This is code generation evidence. Measure first allocation,
  steady-state heap lookup and thread-exit p99 on native Windows with
  direct and expansion slots before assigning an elapsed-time gain.
- Review publication of lazily allocated Win32 key IDs under concurrent
  first use. `src/prim/prim-tls.c` serializes creation under `key_lock`.
  `include/mimalloc/prim/prim-tls.h` reads the shared `DWORD` outside that
  lock. The existing default and cached theap slots use atomic indices.
  Evaluate using the same atomic publication for these two IDs, and cover
  concurrent first use and TLS exhaustion on a native Windows runner.
- `cross_thread_free_batch` continues to time channel handoff alongside
  allocator work. For short-lived worker workloads, track thread creation,
  final detach and retained-block free separately. Keep a steady-state
  worker control to quantify the teardown cost.

## Verification

The new Rust regression exercises concurrent workers that allocate through
the default and a shared custom heap, exit with both blocks live, and leave
the joined thread to verify and free them. The Windows GNU CI job runs the
raw sys suite using MinGW GCC. Local checks include a Windows GNU Cargo
check, x86 and x86-64 native object compilation, macOS workspace tests and
ABI controls. The sys suite passed on Linux arm64 with default features
and with `override,no_profile`. Upstream's UCRT64, MINGW64 and CLANG64 jobs
passed. The exact shared-library/mcfgthread configuration reported in #1538
remains unverified.
[Upstream CI](https://github.com/microsoft/mimalloc/actions/runs/47916477195)

---

# 0.8.1 upstream recheck and benchmark coverage

After pulling `c383651` on 2026-12-08, dev3 still matched the `2489e253`
submodule pin. Main3 remained at `a959ed11`, the v3.7.2 release merge.
PRs #1535 and #1536 are already included in the pin. PR #1533 remains open.
The tracked public headers and official Rust source have zero changes from
the previous 0.8.1 audit. The C version remains 30703. The official Rust
allocator, heap, arena, and build code still match between main3 and dev3.
The difference in the official sys binding is the numeric version constant.
[Upstream comparison](https://github.com/microsoft/mimalloc/compare/2489e253aa8ecf8b4d7dc4b80cf701edf600b599...dev3),
[official Rust source](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust),
[#1530](https://github.com/microsoft/mimalloc/pull/1530),
[#1535](https://github.com/microsoft/mimalloc/pull/1535),
[#1536](https://github.com/microsoft/mimalloc/pull/1536),
[#1533](https://github.com/microsoft/mimalloc/pull/1533)

## Performance follow-up

- The aligned allocation benchmark only covered up to 4 KiB alignment.
  It now exercises a 24-byte request with 4 MiB alignment to reach the
  native singleton path. The existing case IDs and layouts provide controls.
  The new case measures the same-thread allocation/free pair.
- `cross_thread_free_batch` times producer allocation, the two zero-capacity
  channel rendezvous, the consumer's first-byte read and the remote free
  together. Time consumer free and `mi_collect(false)` independently to
  distinguish batching from handoff costs. Record the producer's next reuse
  and committed memory under scattered frees and idle consumers.
- `live::remove` probes the hash table twice for a tracked pointer while
  holding the shard mutex. `HashMap::entry` can retrieve and remove an
  occupied entry in one probe while respecting the `reallocating` bit. Keep
  the membership count update under the same lock. Compare tracked frees
  separately from untracked frees that pass the membership filter.
- Periodic report timing starts before `mappings::collect` and includes
  pprof encoding. Measure loader snapshots and address matching separately
  from protobuf work before targeting encoding. On Linux, repeated reports
  can already reuse verified ELF segment offsets. Preserve fresh loaded-image
  identity so remapping or unloading yields correct profiles.

The existing allocation wrapper dispatches directly to the native fast
path for ordinary layouts. Reusable statistics buffers and cached per-thread
heap handles are already exposed for callers that can retain them.

## Override regression and verification

The baseline aligned profiling test assumed that the first small request
would always sample. With `override`, initialization can populate the main
heap before attachment, so fast sampling can defer accounting until a page
refill. The test now retains a bounded number of unsampled blocks to reach
a refill and checks the callback pointer, requested size and matching free
for the returned sample. A temporary candidate that native code frees during
alignment has its own callback pair.
[Linux baseline log](https://github.com/houseme/rustfs-mimalloc/actions/runs/47887477354/job/146868494479),
[macOS baseline log](https://github.com/houseme/rustfs-mimalloc/actions/runs/47887477354/job/146868494651),
[macOS secure/debug baseline log](https://github.com/houseme/rustfs-mimalloc/actions/runs/47887477354/job/146868494766)

The full workspace passed on macOS arm64 with `override` and with all
features in release mode. Linux arm64 passed the raw upstream API suite
under `override` and `override,no_profile`. API inventory, ABI controls,
the aligned and cross-thread benchmark smoke tests, and upstream C arena,
profile and pprof tests passed. Performance deltas remain unmeasured.

---

# 0.8.1 aligned allocation and profiling review

`git pull --ff-only` confirmed project base `5f27a0a` at 0.8.0. The
workspace had no pending changelog sections. The 0.8.1 entries are in the
shared changelog.

## Upstream history and API

- Microsoft main3 remains at `a959ed11`, the v3.7.2 release merge in #1530.
  The compiler-warning fix #1535 and WASI/CPython fix #1536 are already
  ancestors of the previous dev3 pin. The Linux guard regions PR #1533 is
  open as of 2026-12-08. [#1530](https://github.com/microsoft/mimalloc/pull/1530),
  [#1535](https://github.com/microsoft/mimalloc/pull/1535),
  [#1536](https://github.com/microsoft/mimalloc/pull/1536),
  [#1533](https://github.com/microsoft/mimalloc/pull/1533)
- The new pin adds 13 direct dev3 commits. The changes simplify memory-kind
  tracking, apply the full-page policy to small over-aligned singletons,
  and preserve the returned pointer and requested size in aligned profiler
  samples. Allocation and free callbacks now agree on the sampled pointer.
  Singleton construction can place an aligned payload after an internal
  prefix. The public aligned-at API still rejects nonzero offsets above
  its over-allocation alignment limit.
  [Native comparison](https://github.com/microsoft/mimalloc/compare/8dc997f048c66dedf30d46904e334b180d121595...2489e253aa8ecf8b4d7dc4b80cf701edf600b599)
- The existing pin and the new dev3 snapshot have identical `contrib/rust`
  trees. Compared with main3, dev3 changes the official Rust package
  versions, README version examples and `MI_MALLOC_VERSION`. The bundled
  allocator still reports 30703. The public C headers add
  `MI_BIN_SINGLETON` and retain `MI_BIN_HUGE` as an alias for bin 73.
  The stats structure keeps the same array lengths and version. The API
  inventory and ABI projection confirm the existing function and profiler
  surfaces. The sys crate now exports the three constants.
  [Official Rust bindings](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)

## Performance review

1. Compare the dev3 pins on small over-aligned blocks and aligned sampled
   allocations. `src/alloc/alloc-aligned.c` now carries the original
   request into the sampler, and `src/alloc/page.c` changes when small
   singletons enter the full-page path. Measure allocate and remote-free
   p99, time to reuse, committed bytes and RSS for small and large requests,
   with profiling off, with pprof, and with pprof plus USDT. Use ordinary
   aligned allocation as a control. Existing aligned benchmarks mostly
   time immediate same-thread frees.
2. Measure the Rust live-tracker membership filter before changing its
   width. At the default cap, 16,384 tracked pointers across 64 shards give
   about 256 entries per shard. With uniformly distributed hashes, roughly
   98% of the 64 bits would be set, so many untracked frees can enter the
   mutex path in `rustfs-mimalloc-profiling/src/profiler/live.rs`. Measure
   occupancy, lock entries and p99 free latency at several sampling rates.
   Compare wider filters or a single hash-table probe for admitted removals,
   preserving realloc reservations and the exact membership counts.
3. Benchmark sized native zeroing for `Allocator::grow_zeroed` again using
   the new pin. `rustfs-mimalloc/src/allocator.rs` uses realloc plus explicit
   tail clearing. Compare in-place growth, moved growth, different alignment
   and close size classes. Any `MiMallocExcess` candidate must initialize the
   full returned extent and keep fitting-layout semantics. The existing
   `GlobalAlloc` alignment dispatch already calls the native fast path directly.
4. Evaluate a typed stats snapshot for frequent metrics scrapes.
   `stats_json_into()` reuses caller storage, and the native path still
   formats each statistics bin. The existing C `mi_stats_get` family can
   supply counters directly. Compare scrape CPU and latency, and verify
   `mi_stats_t` size and version before exposing a Rust snapshot type.

Throughput and memory-footprint deltas between the pins remain unmeasured.

## Verification

On macOS arm64 with stable Rust 1.100.1, workspace tests passed with default
features, `secure,debug`, `no_profile`, `secure,debug,no_profile`, and all
features in release mode. The isolated profiling providers, allocator
benchmark smoke tests, and nine focused upstream C tests passed. The API
inventory checked 197 Rust functions and 46 option IDs. The ABI projection
checked 188 signatures, nine callbacks, and three C layouts. Formatting,
Clippy, rustdoc, and the shared 0.8.1 version check passed.

---

# 0.8.0 native batching and profiler ABI review — 2026-12-06

`git pull --ff-only` confirmed project base `9aa8e45` at v0.7.6.
The native pin advances from `1ec5a5da` to `8dc997f0` on dev3.
The Git ancestry range contains 67 commits, including merges from
the batching branch. The C version stays at 30703. The latest
official release remains v3.7.2 and main3 remains at `a959ed11`.
[Native comparison](https://github.com/microsoft/mimalloc/compare/1ec5a5dac8b1c348f9535dd7f4275c91fa2982a3...8dc997f048c66dedf30d46904e334b180d121595),
[official Rust source](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)

- The new merged PRs are #1535 (compiler warnings) and #1536 (CPython
  WASI build integration), both in dev3. #1530, the prior v3.7.2
  release PR, is unchanged. The lightweight Linux guard implementation
  associated with #1533 landed directly in `4312681a`. As checked on
  December 6, PR #1533 itself is still open.
  [#1535](https://github.com/microsoft/mimalloc/pull/1535),
  [#1536](https://github.com/microsoft/mimalloc/pull/1536),
  [#1533](https://github.com/microsoft/mimalloc/pull/1533),
  [guard commit](https://github.com/microsoft/mimalloc/commit/4312681a)
- Other native changes include page layout improvements for arm64,
  batching eligible cross-thread frees by page, and Linux USDT allocation
  and free probes. Bulk frees can reduce shared-list publications,
  while delaying a small number of frees can defer reuse.
  [Page layout](https://github.com/microsoft/mimalloc/commit/8329a2d5),
  [Profiling changes](https://github.com/microsoft/mimalloc/commit/390c2915)
- The official Rust source on main3 has no new API work in this interval.
  Dev3's official Rust implementation still differs from main3 only in
  version metadata, documentation version references and the sys C version
  constant. The new profiler surface comes from `mimalloc-profile.h`.
- Adopt the versioned profiler table and five new C functions. Default
  initialization sets the ABI version, the wrapper detaches only its own
  registration, and the compatibility build keeps both deferred and eager
  allocation sampling off under `no_profile`. Rust checks cover 197 names,
  46 option IDs, 188 C signatures, nine callbacks and three layouts.

---

# 0.7.6 sized reallocation and native source refresh — 2026-12-01

`git pull --ff-only` confirmed project base `5f1c091`. Microsoft released
v3.7.2 at `d152301e` and merged dev3 into main3 as `a959ed11` in PR
#1530. The latest verified dev3 pin, `1ec5a5da` (C version 30703),
is 31 commits beyond `317e1514`. The release tag accounts for 24 of
those commits. #1527 is already in the prior pin. The changes proposed
in #1478 and #1529 landed as direct commits rather than PR merges.
[v3.7.2 release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.2),
[#1530](https://github.com/microsoft/mimalloc/pull/1530),
[#1478](https://github.com/microsoft/mimalloc/pull/1478),
[#1529](https://github.com/microsoft/mimalloc/pull/1529),
[dev3 comparison](https://github.com/microsoft/mimalloc/compare/317e1514c3c21623cd5ece9e11b38cfce36c4987...1ec5a5dac8b1c348f9535dd7f4275c91fa2982a3)

- The new sized reallocation family takes an explicit old size or
  element count. It copies only the requested old prefix, capped at the
  usable size, and zeros the newly exposed bytes. It supports ordinary
  input blocks. Upstream C uses macros to select the new signatures and
  retains the old binary symbols. This crate exposes both by their link
  names so existing Rust callers keep their original signatures.
- Bind the 14 sized zeroing entry points plus `mi_free_sized_aligned`,
  `mi_heap_get_theap` and `mi_theap_get_heap`. The latter returns a
  borrowed heap and yields null for an empty context. Internal allocator
  calls use the canonical sized free and heap lookup.
- Official main3 and dev3 have matching Rust allocator and heap source.
  Their manifests and sys version constant differ. The official allocator
  adopts sized reallocation for `Allocator::grow_zeroed`. This crate
  exposes it explicitly on `MiMalloc`, `Heap` and `ThreadHeap` and keeps
  the existing trait path based on the mixed microbenchmark results.
  [Official Rust source](https://github.com/microsoft/mimalloc/tree/a959ed113802407dfc01bc6a53a5a60fc6ec6f54/contrib/rust)
- The native pin includes the concurrent heap deletion fix, process
  initialization hook and the post-release changes for MSVC compiler
  barriers, Linux arena purge accounting, errno on allocation failure,
  and the Xcode CMake generator. The initialization hook is available
  via target CFLAGS with an application-provided C symbol.
- API inventory includes 192 Rust functions and 46 option IDs. ABI
  projection includes 183 C signatures, nine callbacks and three
  layouts. The inventory recognizes parenthesized legacy declarations.

---

# 0.7.6 arena and Rust build interface refresh — 2026-11-30

The project base after `git pull --ff-only` was `209d222`. The native pin
advances 22 commits from `a7fd4512` to `317e1514` on dev3 (C version
30702). Official main3 still resolves to `bc44251a`, and v3.7.1 is the
latest tagged release.
[dev3 comparison](https://github.com/microsoft/mimalloc/compare/a7fd45125a1eb5da1dfe18b7a67f0d86c9bc55e2...317e1514c3c21623cd5ece9e11b38cfce36c4987),
[official Rust source](https://github.com/microsoft/mimalloc/tree/bc44251a1198409399bca17e319914795e8903d1/contrib/rust),
[v3.7.1 release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.1)

- The merged PR query from November 26 finds #1527, #1524 and #1523.
  The latter two are ancestors of the previous pin. #1527 adds SwiftPM
  packaging via native build traits and `src/static.c`. It merged into
  dev3 as `1ed6cc95` at 2026-11-29 21:56 UTC. #1528 closed without
  merging.
  [#1527](https://github.com/microsoft/mimalloc/pull/1527),
  [#1524](https://github.com/microsoft/mimalloc/pull/1524),
  [#1523](https://github.com/microsoft/mimalloc/pull/1523),
  [#1528](https://github.com/microsoft/mimalloc/pull/1528)
- Large-alignment allocation can use exclusive arenas or eligible arenas
  when direct OS allocation is disabled. The allocator claims extra
  contiguous slices for alignment and returns the unused prefix and suffix.
  Arena-backed singleton pages are tracked as huge internally. The Rust
  regression test exercises 1 MiB and 4 MiB alignment, zeroing, growth and
  repeated reuse through the existing `Heap` API.
  [Arena change](https://github.com/microsoft/mimalloc/commit/09eb7f1b7780fa3ff2d4ec6ec80dc44b86816be0)
- Other upstream changes include FreeBSD large-page size detection, native
  fuzz and tracking support, cross-compilation and vcpkg fixes, and optional
  C++ new/delete interposition.
- The public C header diff adjusts symbol visibility and legacy ownership
  declarations. Function signatures, option IDs and exported layouts are
  unchanged. Official Rust allocator, arena and heap implementations match
  main3. The sys binding diff against main3 only changes the version constant.
  This workspace verifies 175 Rust functions, 46 option IDs, 166 C
  signatures, nine callbacks and three layouts.
- The dev3 Rust build adds include metadata, an atomics library override
  and Windows direct TLS. Both Cargo include metadata keys here resolve
  to the standalone header tree with the QSBR correction.
  `MIMALLOC_ATOMIC_LIB` follows the native Rust build's linker selection
  and leaves the existing ARMv6 targets covered. Direct TLS is documented
  as an application-level CFLAGS setting because both slots must stay
  below index 64. The upstream empty `v2` compatibility feature has no
  native behavior.

---

# 0.7.6 process statistics and allocation refresh — 2026-11-29

`git pull --ff-only` confirmed project base `d3030fd`. Microsoft
`main3` remains at `bc44251a` for the v3.7.1 release. This update pins
`a7fd4512`, seven dev3 commits after `a34616d3`, with C version 30702.
[Upstream comparison](https://github.com/microsoft/mimalloc/compare/a34616d31a8fd3f15e8f8ba03774a99549493ca8...a7fd45125a1eb5da1dfe18b7a67f0d86c9bc55e2),
[official Rust source](https://github.com/microsoft/mimalloc/tree/bc44251a1198409399bca17e319914795e8903d1/contrib/rust)

The merged-PR query from November 26 still returns #1523 and #1524,
both included in the prior pin. The seven new commits landed directly
on dev3. The inlining change references #1527, which was open at the
time of review. The exit diagnostic change references #1528, which
was closed without merging.
[PR #1523](https://github.com/microsoft/mimalloc/pull/1523),
[PR #1524](https://github.com/microsoft/mimalloc/pull/1524),
[PR #1527](https://github.com/microsoft/mimalloc/pull/1527),
[PR #1528](https://github.com/microsoft/mimalloc/pull/1528)

- The aligned allocation changes inline more of the native fast path
  and explicitly emit external inline definitions for MSVC and C++.
- macOS override builds interpose typed allocation entry points on
  supported SDKs. These are internal redirects to existing allocation
  operations and do not add public mimalloc functions.
- Linux now reads current RSS from procfs. macOS uses the physical
  footprint for the commit fields when supported. The native code
  raises each peak to its corresponding current value if needed.
- Unix memory reclamation uses the platform's supported advice, and
  macOS adjusts reusable-page accounting.

The four public headers and upstream `contrib/rust` files have no diff
in this range. The sys API remains at 175 functions and 46 option IDs.
The ABI projection covers 166 signatures, nine callbacks and three
layouts. Rust documents the revised memory counters on the existing
`ProcessInfo` API and checks the peak/current invariants.

The area-only page reference code is unchanged by the new pin. The
one-line experiment remains isolated because concurrent held-walk
results exceeded the drift threshold.

macOS default and all-feature release tests, the typed override
calloc/realloc/aligned_alloc/free probe, and Linux Docker allocator and
sys integration tests in both feature configurations passed. Clippy,
API and ABI checks, release consistency, and offline sys crate archive
verification passed. The [performance review](REVIEW_0.7.6.md) records the
aligned allocation control and the Linux procfs cost with its drift limits.

---

# 0.7.6 visitor and API refresh — 2026-11-28

`git pull --ff-only` confirmed project base `6d34085`. Microsoft
`main3` remains at `bc44251a` for v3.7.1. The new dev3 pin
`a34616d3` keeps C version 30702 and advances 12 commits from
`5424c54c`.
[Official Rust sources](https://github.com/microsoft/mimalloc/tree/bc44251a1198409399bca17e319914795e8903d1/contrib/rust),
[dev3 comparison](https://github.com/microsoft/mimalloc/compare/5424c54ce594b1ef27888d1538d543e98a72ac7b...a34616d31a8fd3f15e8f8ba03774a99549493ca8)

The GitHub merged-PR query from November 26 found #1523 and #1524.
Both merge commits are ancestors of the previous pin. This delta contains
direct dev3 commits and a merge from dev, with no newer merged PR in the query.
[PR #1523](https://github.com/microsoft/mimalloc/pull/1523),
[PR #1524](https://github.com/microsoft/mimalloc/pull/1524)

The C header delta updates visitor documentation without changing
signatures, options or public layouts. The official Rust tree is
unchanged from the previous pin. Relative to main3, dev3 still differs
in Rust release metadata and build-time environment-prefix support. Its
allocator, arena and heap implementations match main3.

The existing Rust APIs now describe allocation and free inside a visitor,
the restrictions on concurrent access and teardown, and the traversal
limits for directly OS-backed pages. The raw thread-heap visitor now
returns false for a null callback. The pin also makes the owning thread's
locks reentrant, bounds callback recursion, and guards lifecycle operations
during callbacks. A focused integration case exercises both Rust visit
entry points with same-heap allocation and free.

macOS release workspace suites passed with the serial test setting used
by CI, for default and all features. An initial parallel run observed
profiling counters changing during a test. Linux arm64 Docker passed
73 allocator tests per feature set, raw API, options and JSON buffer
checks. Clippy, the API inventory and ABI projections, the 0.7.6 release
check, and offline sys crate packaging also passed.

---

# 0.7.6 reusable statistics review — 2026-11-28

The project base after `git pull --ff-only origin main` was `74b9e22`.
The official Git refs and branch API still resolve main3 to `bc44251a`
and dev3 to the pinned `5424c54c`. v3.7.1 remains the latest official
release. The merged PR query returns #1523 and #1524, both included in the
pin. The four public headers and official Rust tree have no new deltas.
[Official Rust tree](https://github.com/microsoft/mimalloc/tree/bc44251a1198409399bca17e319914795e8903d1/contrib/rust),
[v3.7.1 release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.1)

The official Rust implementation continues to use owned JSON through
`MiString`. The local Rust wrapper now exposes the caller-buffer mode of
the existing native JSON functions, and reuses a caller vector for the
existing text callbacks. The API inventory covers 175 names and 46 option
IDs. The C ABI projection covers 166 signatures, nine callbacks and three
layouts.

---

# 0.7.6 official Rust diagnostics follow-up — 2026-11-28

The project base after `git pull --ff-only origin main` was `47765d4`.
Live GitHub metadata and Git refs still resolve main3 to `bc44251a` and
dev3 to `5424c54c`. The latest official release is v3.7.1. The merged PR
query returned #1523 and #1524, both included in the pin. The four public
C headers have no changes after that pin.
[Official Rust tree](https://github.com/microsoft/mimalloc/tree/bc44251a1198409399bca17e319914795e8903d1/contrib/rust),
[v3.7.1 release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.1)

The official Rust stats API returns a mimalloc-owned `MiString`. Expose the
same ownership model for process and heap JSON under `stats_json_owned()`.
The existing Rust `String` methods remain available and retain their lossy
UTF-8 conversion and empty-on-failure behavior. The owned handle frees its
buffer through `mi_free` and permits cross-thread drop. This integration
uses existing C exports and adds no FFI declarations.

---

# 0.7.6 official Rust implementation review — 2026-11-28

The project base is `a6f6537`. The official `main3/contrib/rust` tree was
read from merge `bc44251a` for v3.7.1. The pinned dev3 source
`5424c54c` includes that Rust implementation. The two Rust directories
differ in version metadata, documentation and the newer dev3 environment
prefix support. Their allocator, arena and heap implementation files match.
[Official Rust tree](https://github.com/microsoft/mimalloc/tree/bc44251a1198409399bca17e319914795e8903d1/contrib/rust)

- The official Rust allocator uses stable `Allocator` as of Rust 1.100.
  Match the stable implementations for `MiMalloc`, `&Heap` and
  `MiMallocExcess`. The compiler gate keeps the base allocator available
  where the trait is unavailable. The adapters preserve alignment changes,
  fully initialize zeroed capacity, and use general native free for
  fitting layouts.
- Match the official `secure_basic` and `secure_checked` build options.
  The highest enabled level wins. Target-specific `opt_arch`, MTE and PAC
  remain available through the documented native compiler controls.
- Bind the five shared-library exports for subprocess and per-heap
  statistics, heap-to-subprocess merging and bin-size lookup. The official
  Rust FFI also declares `mi_stats_merge`, but the pinned C source only
  declares it and the shared-library symbol table has no definition.
  The audit retains that name as unbound, alongside legacy, explicit
  lifecycle and C++ API entries outside the current Rust surface.

The native submodule still points to the verified dev3 head. The newly
exposed Rust bindings refer to existing C exports. The inventory passes
for 175 function names and 46 option IDs. The ABI projection covers 166
extern signatures, nine callbacks and three layouts.

---

# 0.7.6 upstream/API review — 2026-11-27

The project base after `git pull --ff-only origin main` is `d927f57`.
The GitHub branch API and official Git refs both identify `5424c54c` as
dev3 HEAD. The submodule already pins that commit. The latest official
tag remains v3.7.1 at `1c842769`, which is an ancestor of the selected
development snapshot (C version 30702).
[Upstream pin](https://github.com/microsoft/mimalloc/commit/5424c54ce594b1ef27888d1538d543e98a72ac7b),
[release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.1)

The merged PR query since November 26 returned #1523 and #1524. Both
merge commits are ancestors of the pin. Their default-theap lifetime and
heap-statistics synchronization fixes were already integrated in 0.7.5.
The reviewed dev3 range after the previous pin is empty. The public
API inventory still covers 170 function names, 46 option IDs and 67
reviewed unbound exports. The ABI projection covers 161 extern
signatures, nine callbacks and three layouts. The wrapper improvement
uses the already bound `mi_urealloc` and `mi_urealloc_aligned`.
[PR #1523](https://github.com/microsoft/mimalloc/pull/1523),
[PR #1524](https://github.com/microsoft/mimalloc/pull/1524)

---

# 0.7.5 upstream/API refresh — 2026-11-27

The project base after `git pull --ff-only` is `dc3c9e8`. The upstream
release API reports v3.7.1 at `1c842769`. The selected dev3 head,
`5424c54c`, contains that tag and 28 later reachable commits. Its C version
is 30702. The previous native pin was `cb534580`.
[Release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.1),
[native comparison](https://github.com/microsoft/mimalloc/compare/cb534580...5424c54c)

| Merged PR | Effect |
| --- | --- |
| [#1514](https://github.com/microsoft/mimalloc/pull/1514) | Export the four C word-size allocation helpers that the Rust static bindings already expose. |
| [#1516](https://github.com/microsoft/mimalloc/pull/1516) | Repair WASI configuration and add upstream WASI CI. |
| [#1517](https://github.com/microsoft/mimalloc/pull/1517) | Allow `mi_collect` to purge main-subprocess arenas from a thread without an initialized theap. |
| [#1519](https://github.com/microsoft/mimalloc/pull/1519) | Merge the v3.7.1 release into main3. |
| [#1523](https://github.com/microsoft/mimalloc/pull/1523) | Repair deleted default-theap handling during thread exit. Later dev3 commits retain the cached context while needed and fall back to the main theap. |
| [#1524](https://github.com/microsoft/mimalloc/pull/1524) | Merge heap statistics while the heaps lock still protects the linked heap. The final selected commit also takes per-field values so concurrent readers avoid double counting during merges. |

The closed-PR audit also includes #1518 and #1521. Their GitHub PRs show no
merge timestamp. Direct commits `c969ea4c` and `b3e07185` incorporate the
cached-theap and environment-prefix changes. PR #1501 was already included
in the previous pin.

Across the four public API headers, three newly declared functions are
`mi_allocated_size`, `mi_uzalloc` and `mi_urealloc_aligned`. The existing
`mi_u*` family now consistently reports usable size. Bind its eight
previously unbound exports alongside the three new functions. Use the
returned usable capacity for writes and the internal block size for
diagnostics. Retain the existing Rust word-size helpers. The API inventory
reports 170 bound names, 46 option IDs and 67 reviewed unbound C exports.
The ABI check covers 161 extern signatures, nine callbacks and three
layouts. All eight ABI and option controls pass.

Upstream also enables `MIMALLOC_SHOW_ERRORS` in secure environment mode
and adds a build-time `MI_ENV_PREFIX` for allocator options and automatic
profiling. The secure environment test now covers explicit show-errors
values. Smaller native security levels and prefix selection can be set
through existing target CFLAGS controls. Guarded QSBR, no_profile and
Windows static-CRT source checks pass against the new pin.

---

# 0.7.5 upstream/API refresh — 2026-11-20

`git pull --ff-only` confirms project base `6ee6142` is current. Its native
source is the official v3.7.0 tag `1ed67b51`. The live dev3 branch and fetched
source now agree on `cb534580a9becbbd5de28a9f43b33d70816f5c31`, still reporting
C version 30700. The range has 43 reachable commits, including historical
main3 merges brought back into dev3. The latest official release is v3.7.0.
[Selected source](https://github.com/microsoft/mimalloc/commit/cb534580a9becbbd5de28a9f43b33d70816f5c31),
[official release](https://github.com/microsoft/mimalloc/releases/tag/v3.7.0)

## PR and native change audit

| Item | Verified status and incorporated behavior |
| --- | --- |
| PR #1501 | Merged into dev3 as `a4e69a79`, followed by cleanup `cb534580`. Per-bin abandoned bitmaps reserve zero memory without touching their headers. First abandonment initializes the chunk count with a release store. This reduces committed metadata pages for unused size bins. |
| PR #1504 | Closed with merged_at=null. Maintainer comments identify direct commits `e2a1f175` and `aac4f5f4` for THP advice and mapping-range eligibility. `1d15ce6a` subsequently separates explicit huge-page mmap from ordinary mmap advice. |
| Issue #1506 | Incorporate numeric configuration guards, standalone public-header Wundef fixes, CMake big-endian detection, pthread TLS validation and Windows initialization selection. The issue remains open. |
| Issue #1510 | Inherit v3 huge-reset handling that respects purge_delay/purge_decommits, eager reset when shrinking an eligible huge block and corrected optional huge-page abandonment. The issue also discusses v2 corruption scenarios, and remains open. |
| Direct page changes | Relaxed atomic free-list links support optimistic readers. Claimed abandoned pages are force-collected before visitation. Full-page collection revives remote-freed pages more eagerly when abandonment is disabled. |

The live closed-PR collection and individual metadata distinguish the new
dev3 merge from earlier main3 release/history merges. PR #1424 closed without
a merge. Native performance data in PR #1501 and PR #1504 belongs to the
authors' environments.
[PR #1501](https://github.com/microsoft/mimalloc/pull/1501),
[PR #1504](https://github.com/microsoft/mimalloc/pull/1504),
[maintainer reply](https://github.com/microsoft/mimalloc/pull/1504#issuecomment-7019777683),
[issue #1506](https://github.com/microsoft/mimalloc/issues/1506),
[issue #1510](https://github.com/microsoft/mimalloc/issues/1510)

## API and build decisions

Read the complete diffs of the four public API headers. Function exports,
option IDs, callbacks and layouts match the release baseline. Header changes
cover preprocessor guards and the existing allow_thp option's semantics.
The inventory passes for 159 bound Rust function names, 46 option IDs and
75 reviewed unbound exports. The ABI projection covers 150 extern signatures,
nine callbacks and three layouts, with all eight mutation/option controls.

Document allow_thp values 0, 1 and 2 through the existing Rust option. Linux
defaults to 2, which also avoids splitting THP pages during purge. Android
defaults to 0. An explicit minimum purge size overrides that policy. Extend
the host-C probes with native aligned-range eligibility, allow_large=false,
mode-dependent purge granularity and explicit minimum-size precedence.

Upstream's numeric Windows startup guards invalidate the old checked source
transformation. Update both its anchors and emitted conditions, preserving
the CRT_TLS-only transformation and its cleanup/entropy controls. Adapt the
parser probe to the numeric MI_NO_GETENV guard. Keep the native tree pristine.
Existing generated QSBR and no_profile corrections continue to apply.

## Wrapper review

The native profiler has one slot per subprocess and refuses an occupied slot.
The Rust wrapper previously discarded its attached flag after a repeated
attach failure and always detached the main subprocess after custom attach.
Track the successful target, stop and detach it before retargeting, and use
that target during Drop. Attachment becomes unsafe because deleting the
native profiler requires external callback quiescence, including in-flight
callbacks from earlier attachments. See the native API's lifetime requirement
and the new regression/compile-fail coverage.
[Native contract](https://github.com/microsoft/mimalloc/blob/cb534580a9becbbd5de28a9f43b33d70816f5c31/include/mimalloc-profile.h)

Current validation and performance priorities are in
[REVIEW_0.7.5.md](REVIEW_0.7.5.md).

---

# 0.7.5 upstream/API refresh — 2026-11-15

After `git pull --ff-only`, project base `ad3dae6` is current and clean.
The fetched dev3 branch and live branch API agree on
[`9548089b0495da279d580e547e23ae1322100bbd`](https://github.com/microsoft/mimalloc/commit/9548089b0495da279d580e547e23ae1322100bbd).
This adds six commits to the previous pin and brings the total after the
0.7.4 native pin to 117. C version is 30602. The latest official release
verified through the release API is v3.6.1.
[Official release](https://github.com/microsoft/mimalloc/releases/tag/v3.6.1)

## Native changes and PR status

| Commit | Reviewed effect |
| --- | --- |
| `9108cd8a` | Reclaim QSBR-delayed empty singleton pages after their owners exit. Maintain a per-heap FIFO with a try-lock, detach at most eight pages per routine pass, poll/free outside the queue lock and rotate unfinished pages. Full stopped-heap collection and terminal destruction handle the whole queue. |
| `37b64096` | Use a word-sized atomic producer flag in the new native QSBR test for MSVC C atomics. |
| `e090e937`, `26cbbd24` | Update upstream Alpine setup handling and replace qemu-user-static with qemu-user for the MTE CI paths. |
| `9743b258` | Compute aligned page metadata through integer arithmetic on all applicable architectures, removing ARM64's null-pointer arithmetic. |
| `9548089b` | Prioritize and case-normalize the CMake generator platform, including ARM64EC architecture selection and its redirect DLL. |

The closed-PR collection, individual PR metadata and merged-since-November-13
search show zero new GitHub PR merges in this interval. PR #1491 has
`merged=false` and `merged_at=null`. Its maintainer comment confirms direct
incorporation, represented by `9743b258`. Issue #1492 is closed and its DLL
selection problem is addressed in `9548089b`.
[PR #1491](https://github.com/microsoft/mimalloc/pull/1491),
[maintainer reply](https://github.com/microsoft/mimalloc/pull/1491#issuecomment-6865520820),
[issue #1492](https://github.com/microsoft/mimalloc/issues/1492)

## Public API decisions

The complete diffs of `mimalloc.h`, `mimalloc-profile.h`, `mimalloc-stats.h`
and `mimalloc/qsbr.h` are empty. The inventory passes for 138 Rust function
names, 46 option IDs and 96 reviewed unbound C exports. The C ABI projection
passes for 129 extern signatures, nine callbacks and three repr(C) layouts.
All seven mutation/option controls pass.

The new QSBR queue fields are private heap/theap state behind opaque Rust
handles. Existing raw `mi_heap_new_qsbr` remains the public constructor for
host adapters. The standard Cargo build uses ordinary heaps and the default
constructor's null/ENOSYS contract stays covered. The new native queue body is
guarded by MI_QSBR. Cargo's static sys library uses cc and Cargo target
metadata, while the ARM64EC generator/DLL changes apply to upstream CMake.

The submodule is pristine. The checked QSBR header export, native no_profile
sampler correction and Windows static-CRT transformations pass their existing
tests against this source. Native CI now includes `test-qsbr-noretain` and
Clang UBSan API, aligned-allocation and QSBR checks on Linux and macOS.

Current functional results, performance priorities and compiler-specific
validation limits are in [REVIEW_0.7.5.md](REVIEW_0.7.5.md).

---

# 0.7.5 upstream/API refresh — 2026-11-13

`git pull --ff-only` confirms project base `96ea497` is current. The workspace
already uses 0.7.5 and has a single 0.7.5 changelog section. The follow-up is
collected into that section, dated November 13.

The live dev3 branch and fetched commit agree on
[`80899607d249f07d0fcf328da11e5176ad40a8f7`](https://github.com/microsoft/mimalloc/commit/80899607d249f07d0fcf328da11e5176ad40a8f7).
This adds one commit to the previous pin and brings the total since the 0.7.4
native pin to 111. Upstream continues to report C version 30602. The latest
official release checked through the release API is v3.6.1.
[Release metadata](https://github.com/microsoft/mimalloc/releases/tag/v3.6.1)

## Commit and PR audit

The new commit changes two bitmap reads from relaxed to acquire in
`_mi_bitmap_forall_set`. Heap deletion uses this traversal to move surviving
arena pages. A cleared bit can represent a page concurrently released by a
freeing thread, so deletion also needs to acquire that observation before
reclaiming heap metadata. This is a concurrency correctness update.
[Native diff](https://github.com/microsoft/mimalloc/commit/80899607d249f07d0fcf328da11e5176ad40a8f7)

The commit-associated PR endpoint returns an empty list. The closed-PR
collection and merged-since-November-12 search show no additional merges.
The metadata recheck confirms #1487 merged into dev3 and #1489 closed without
a GitHub merge. #1489's backtrace capability check was incorporated directly
in the earlier pin. The table below preserves the original audit.
[PR #1487](https://github.com/microsoft/mimalloc/pull/1487),
[PR #1489](https://github.com/microsoft/mimalloc/pull/1489)

## API and build compatibility

All four public headers are byte-identical between the old and new pins.
The API inventory passes with 138 Rust function names, 46 numeric option IDs
and 96 reviewed unbound C exports. The ABI projection passes with 129 extern
signatures, nine callbacks and three repr(C) layouts. All seven ABI/option
controls pass. Existing 0.7.5 bindings include `mi_thread_heap_release`,
`Heap::release_current_thread()` and the option-31 deprecated precise alias.

The native submodule is pristine. Generated QSBR, no_profile and Windows
static-CRT compatibility transformations continue to use their checked source
anchors. The new regression releases the allocating context, races heap
deletion with four remote-free workers and checks surviving allocations after
deletion across three sizes. It exercises concurrent schedules, with execution
on each target providing the corresponding memory-model coverage.

Current validation and optimization priorities are recorded in the November 13
section of [REVIEW_0.7.5.md](REVIEW_0.7.5.md).

---

# 0.7.5 upstream/API review — 2026-11-12

After `git pull --ff-only`, project base `0c9a24a` is current. It contains
0.7.4 and no pending Unreleased/0.7.5 section. This preparation synchronizes
all three crates to the requested 0.7.5 source version.

The selected upstream revision is
[`07db29aa986bb7cf57077e7017596afb6380572e`](https://github.com/microsoft/mimalloc/commit/07db29aa986bb7cf57077e7017596afb6380572e),
110 commits after `ea136f74`. It is a v3.6.2 development snapshot, C version
30602. The latest official upstream release is
[v3.6.1](https://github.com/microsoft/mimalloc/releases/tag/v3.6.1).

## PR metadata and direct commits

The live closed-PR collection and individual PR responses were checked for
merged_at and base branch.

| Item | Verified result |
| --- | --- |
| [#1487](https://github.com/microsoft/mimalloc/pull/1487) | Merged into dev3 on November 8 as `36e29b80`. CMake detects 32-bit ARM userlands before arm64. Our cc build uses the Cargo target architecture. |
| [#1489](https://github.com/microsoft/mimalloc/pull/1489) | Closed without a GitHub merge, targeting main3. Direct dev3 `23fced33` incorporates its backtrace declaration/link capability check. Update our CMake fallback CI cache variable accordingly. |

Other recently updated PRs #1477/#1480/#1481/#1483 and #1432 were reviewed in
0.7.4 and are historical merges. Direct native work in the current range
includes heap-deletion lifetime synchronization (`3463e132`), profiler attachment
and stop fixes (`a9344371`, `30e301ac`, `46806c96`), stdio-free snapshots
(`615c0d47`), mapping offsets (`16c92711`), commit/purge accounting, aligned
allocation (`c50ee5cc`), bitmap/search improvements, environment parsing and
QSBR retention (`7f615b54`, `07db29aa`).

## Public API and compatibility

The full diff of mimalloc.h, mimalloc-profile.h, mimalloc-stats.h and
mimalloc/qsbr.h adds one public function, `mi_thread_heap_release`, and renames
option 31 to the deprecated precise spelling. Add its raw binding and an unsafe
Heap wrapper, plus a current option alias preserving older Rust names. The
callback header clarifies attachment generations and free callbacks after stop.
Public layouts and callback signatures retain their existing shape. Controls
pass for 138 Rust function names, 46 IDs, 129 FFI signatures, nine callbacks and
three layouts. The reviewed unbound-export set still has 96 entries.

Upstream's default secure environment policy accepts only show_stats, verbose
and allow_thp. Tests verify ignored environment overrides and programmatic
configuration. Native profiling startup through MIMALLOC_PROFILE is restricted
in secure/elevated builds. Document MI_SECURE_ENV and the compile-time precise
placement control. Cargo secure continues to select native level 4.

A no_profile regression was reproduced by the existing integration test:
MI_PROFILE=0 with an explicitly attached raw profiler produced 64 allocation
callbacks. Generate a guarded sampler correction in OUT_DIR for the no_profile
feature, forcing zero sample rate and a disabled-profiler lookup. Keep native
sources pristine, explicit snapshot symbols available, and native guarded
checks enabled. This composes with the Windows static-CRT generated source.
Source-anchor changes fail the build and have a drift regression test.

The existing QSBR standalone-header export correction and Windows CRT guards
continue to be exercised. The source-only delivery is validated by the checks
recorded in [REVIEW_0.7.5.md](REVIEW_0.7.5.md).

---

Earlier reports retain their original pins and validation evidence.

# 0.7.4 upstream refresh — 2026-11-07

After `git pull --ff-only`, the project head is `475aac0`. A fresh dev3 fetch
and the live GitHub branch response both resolve to `ea136f74`. The latest
official release is v3.6.1. The live closed-PR collection confirms the merged
dev3 changes in #1477, #1480, #1481 and #1483 already covered below.

The 137-function, 46-option inventory matches the previous audit. The follow-up
adds a reviewed list of 96 intentionally unbound C exports, so future new
exports require an explicit binding decision and stale exclusions fail CI.
It also reconciles exported header trees across upstream file moves, including
the bits.h to arch.h transition in this development line.

All 48 CI jobs for the previous source commit completed successfully.
[CI evidence](https://github.com/houseme/rustfs-mimalloc/actions/runs/42242690498)

See the November 7 follow-up in [REVIEW_0.7.4.md](REVIEW_0.7.4.md) for regression
evidence, current validation and performance priorities.

---

# 0.7.4 upstream and API audit — 2026-11-06

Project base after `git pull --ff-only`: `ddde603` (already current, clean).
The workspace actually started at 0.7.3, with no existing 0.7.4 or Unreleased
section. This preparation synchronizes the three crates to the requested
**0.7.4**, with one shared changelog section and no tag or publication.

The selected upstream revision is
[`ea136f74031c0d954df7b609a6ede97c23cc81c2`](https://github.com/microsoft/mimalloc/commit/ea136f74031c0d954df7b609a6ede97c23cc81c2),
161 reachable commits after `56dc5eb8`. This is **v3.6.2 development**, C version
30602. The latest official release checked through GitHub is still
[v3.6.1](https://github.com/microsoft/mimalloc/releases/tag/v3.6.1).
The source remains a pristine submodule at an immutable commit.

## Merged PR audit

Read the live closed-PR collection and separately verify `merged_at`, base
branch and merge commit. Closure or a commit's PR number is not merge evidence.

| Item | Verified status and effect |
| --- | --- |
| [#1477](https://github.com/microsoft/mimalloc/pull/1477) | Merged into dev3 on November 3, `02225869`: public thread-heap aligned realloc/rezalloc. Add both raw bindings and unsafe cached-context wrappers. |
| [#1480](https://github.com/microsoft/mimalloc/pull/1480) | Merged into dev3 on November 6, `1edf6f09`: abandoned-visit option is v1/v2 only; no new Rust control. |
| [#1481](https://github.com/microsoft/mimalloc/pull/1481) | Merged into dev3 on November 6, `ab6f975b`: deprecated options have no effect. |
| [#1483](https://github.com/microsoft/mimalloc/pull/1483) | Merged into dev3 on November 6, `7b2faabc`: context lookup never returns null; empty contexts fail allocations. Correct Rust docs while retaining the existing Option signature. |
| [#1475](https://github.com/microsoft/mimalloc/pull/1475), [#1486](https://github.com/microsoft/mimalloc/pull/1486) | Closed without GitHub merges, targeting main3. Direct commits `3126e001` / `ec1b9d7b` address the corresponding CI-version / C++ ternary topics; do not count them as merged PRs. |
| [#1485](https://github.com/microsoft/mimalloc/pull/1485) | Closed without a GitHub merge, targeting dev2; no v3 API inferred. |

Post-tag release integration PRs #1471/#1472 were already audited in the
November 2 report below; they target main3, not new dev3 API work.

## Direct native changes and API decisions

Read the full diff of `mimalloc.h`, `mimalloc-profile.h`, `mimalloc-stats.h` and
`mimalloc/qsbr.h`. Only the base public header changes: two functions, one active
option, version and option documentation. Expose `mi_option_mte = 54` through
the existing runtime option surface. Existing IDs, callback signatures and
three public layouts are unchanged. Coverage is 137 bound Rust functions,
46 option IDs, 128 extern signatures, nine callbacks and three layouts.
The 96 remaining unbound exports stay outside the established binding scope.

- `ea136f74` fixes the small-alignment shortcut retaining misaligned offset
  pointers (#1479); the regression starts with a real offset allocation and
  requires word-aligned realloc output with preserved bytes.
- `8091fc4a` corrects pthread-key creation; `1f4e7ab8` limits caller TLS/global
  fast-key cleanup to main-subprocess destruction. `35c5f492` claims visited
  pages before collection. These are inherited native fixes.
- `528d3133` limits arena size on 32-bit; `00f7efff` aligns wasm32 slices with
  pages; `113d8a93` and `e354c486` fix DragonFly mapping support and eliminate
  the libutil dependency. Mirror that link removal in our build script.
- `24274846` ignores option environment input for elevated processes;
  `d6716d33` warns about unknown option names. Default startup option parsing
  remains covered in separate ordinary-process executions.
- Native MTE/PAC, sealed process areas, improved checked-free paths and randomized
  free-list reuse are included. The final revision's policy supersedes temporary
  intermediate levels. Keep default MTE/PAC off and `secure` at MI_SECURE=4.
  Advanced numeric target-CFLAGS controls are documented; no Cargo hardware
  feature, automatic architecture uplift or hardware execution claim is added.

QSBR's standalone-header defect is unchanged. Retain the generated correction
and shared ABI transformation. Windows static-CRT patch anchors and entropy
controls still pass on the host; actual Windows startup remains target CI work.

See [the project review](REVIEW_0.7.4.md) for functional review, prioritized
performance work, executed validation and remaining platform boundaries.

---

Earlier reviews retain their historical revisions and validation results.

# 0.7.3 release-readiness review — 2026-11-02

The current update selects the official
[v3.6.1 release](https://github.com/microsoft/mimalloc/releases/tag/v3.6.1),
commit `56dc5eb80145f9a3ba7ca23d47c6a248b9d8586c`, 25 commits after the previous
validated `810774fb` pin. C version remains 30601. The reviewed project base
is a1f256a. Post-release dev3 at a1844f6f contains 3.6.2/MTE/sealed-area work;
that development range is outside this release preparation.

## Public API and header correction

Read all four public-header diffs. Two C23 functions are new:
mi_free_sized(p, size) and mi_free_aligned_sized(p, alignment, size). Add raw
bindings and matching unsafe MiMalloc wrappers, plus null/ordinary/over-aligned
allocation contracts. They forward to existing native sized-free implementations;
no extra speedup is claimed, and GlobalAlloc still uses its general free path.
Option IDs, profiler callbacks and public layouts are unchanged. Coverage is
135 bound Rust functions, 45 option IDs, 126 extern signatures, nine callbacks
and three layouts. All seven existing ABI/option controls remain active.

The official release retains the previously rejected QSBR standalone-header
regression: the header uses private mi_decl_externc and omits its public base
header. The raw release fails the existing C ABI projection. Keep the pinned
vendor source pristine, but generate a corrected include tree at build time.
The guarded transformation adds the public base header and standard C++ C-linkage
guards around the constructor. Export this tree via DEP_MIMALLOC_INCLUDE;
the ABI compiler uses the same transformation rather than defining a private
macro to silence the error. C/C++ tests compile all four headers independently
and link a C++ consumer to the actual native C library, including the C23 APIs.
Changed/missing correction anchors fail instead of silently skipping the patch.

QSBR remains an experimental raw interface without an owning Rust heap adapter.
The default constructor returns null and reports ENOSYS through mimalloc's
error callback; it does not promise libc errno. In a QSBR host build,
mi_thread_id_of can retain an abandoned page's previous owner; ordinary builds
retain the existing zero-on-abandonment behavior.

## PR audit and direct changes

GitHub merged_at and base branches were checked separately from commit subjects.

| Item | Verified status and scope |
| --- | --- |
| [#1469](https://github.com/microsoft/mimalloc/pull/1469) | Merged into dev (v2), then incorporated into v3 through b3b3743a. Removing C++11 construct/destroy members enables standard container trivial-operation fast paths; this is not a Rust API. |
| [#1470](https://github.com/microsoft/mimalloc/pull/1470) | Closed without a GitHub merge. Direct e98f991b adds the C23 wrappers/overrides; the commit subject references #1407, so it is not counted as a merge of #1470. |
| [#1467](https://github.com/microsoft/mimalloc/pull/1467) | Closed without a GitHub merge. Direct 0beb4090 applies LoadLibrary behavior to Xbox/UWP. |
| [#1471](https://github.com/microsoft/mimalloc/pull/1471) | Release-line integration merged into main3 after the selected tag. |
| [#1472](https://github.com/microsoft/mimalloc/pull/1472) | Merged into main3 after the release integration; README reference correction, outside the selected tag. |
| [#1462](https://github.com/microsoft/mimalloc/pull/1462), [#1349](https://github.com/microsoft/mimalloc/pull/1349) | Closed without a GitHub merge. No corresponding new Rust capability is inferred from closure alone. |

Other selected changes consolidate clocks, output/profiler buffers and OS state,
retry weak entropy initialization, improve early Linux entropy fallback, retain
QSBR owner identity and document native security modes. Native profiling remains
independent of the allocator-neutral Rust profiler.

## Windows and performance decisions

Upstream removed _mi_random_init_weak and now retries weak contexts from split.
The old generated theap patch would no longer link and would miss that retry.
Replace it with one guarded random.c correction for Windows static CRT only:
all initializer entries use weak entropy while _mi_preloading reports that the
CRT is unavailable, avoiding early BCrypt calls. Normal native initialization
and late-CRT reseeding use strong OS entropy afterwards. Intentional bootstrap
fallback does not consume the once-only real-entropy-failure warning. Preserve
the existing late .CRT$XCT lifecycle fix and thread cleanup; dynamic CRT source
is unchanged. A native probe checks early bypass, later strong initialization,
and one real-failure warning; Windows runtime/startup CI remains required.

Further priorities remain active-profile stack capture/report costs and
stats/reclaim/purge policy versus throughput, statistics freshness, RSS and tail
latency. The existing no_hooks opt-out and 128-byte hot-state padding remain.
No isolated before/after speedup is claimed. See
[the release-readiness report](REVIEW_0.7.3_2026-11-02.md) for validation scope.
This preparation retains package version 0.7.3 and authorizes commit/push and
release dry-run only; no tag or real publication is performed.

---

Earlier reviews below are historical and retain their original pins/results.

# 0.7.3 follow-up upstream/API audit — 2026-10-28

## Selected and rejected revisions

Project base: `13fd20fed06131c0c8f5a99a59145abead17fc61`, current after
`git pull --ff-only`. The official upstream release is still
[v3.6.0](https://github.com/microsoft/mimalloc/releases/tag/v3.6.0).
The selected dev3 revision is
[`810774fbc87ef545ccee2995552f47371b7e7b78`](https://github.com/microsoft/mimalloc/commit/810774fbc87ef545ccee2995552f47371b7e7b78),
**29 commits** after our previous `3828cfee` pin and **70 commits** after v3.6.0.
The C version remains **30601**, a v3.6.1 development snapshot.

The refreshed dev3 head was
[`c9c93615f626f546ff6d2756685fa5dd926aefef`](https://github.com/microsoft/mimalloc/commit/c9c93615f626f546ff6d2756685fa5dd926aefef).
It was tried and rejected by `cargo xtask check-abi`: preceding commit
`8374d1b2` adds `mi_decl_externc` to `mimalloc/qsbr.h` without defining it in
that public header's include chain. A standalone C include fails with
`unknown type name 'mi_decl_externc'`, before ABI compatibility can be tested.
The final child commit only suppresses an MSVC padding warning. Both are
excluded; we do not mask the failure by injecting private macros into the ABI
probe or modifying vendored sources. The selected parent passes the existing
header and ABI controls. C++ QSBR linkage is therefore not claimed as fixed.

## Newly merged PRs and direct changes

GitHub merged_at/base data was read independently of commit subjects:

| Item | Verified status and relevance |
| --- | --- |
| [#1460](https://github.com/microsoft/mimalloc/pull/1460) | Merged into dev3 on 2026-10-27 (`a28c653a`). Adds the strdup-family MSVC static override entries. Our Rust `override` feature remains non-Windows; this does not add Rust exports. |
| [#1461](https://github.com/microsoft/mimalloc/pull/1461) | Merged into dev3 on 2026-10-26 (`ec622b00`). Upstream Rust build-script fallback for debug-assertion detection. Our cc build already uses its own PROFILE/feature policy and does not execute upstream's Cargo script. |
| [#1465](https://github.com/microsoft/mimalloc/pull/1465) | Closed without a GitHub merge; `eb7c852e` incorporates the page-map comment correction directly. |
| [#1463](https://github.com/microsoft/mimalloc/pull/1463) | Closed without a GitHub merge, targeting dev (v2). Direct dev3 commit `333d6850` addresses shadowing/uninitialized-variable warnings separately. |
| [#1453](https://github.com/microsoft/mimalloc/pull/1453), [#1452](https://github.com/microsoft/mimalloc/pull/1452) | Closed without a GitHub merge. They are not counted as newly merged APIs. |

Other selected changes include:

- `a29c64cf`: macOS early fork-zone repair, before allocating libSystem child
  handlers; drops potentially torn thread free lists and suspends abandoned-page
  reclaim. This path requires malloc-zone override. General Rust/Objective-C
  fork restrictions and the quiescent-state requirement for continued child
  allocation remain.
- `5cae4734`: restore page_reclaim_on_free to `0` by default, matching the public
  comment. The policy is still captured at heap creation. Raw ID 35 and the
  existing Rust option API remain unchanged.
- `9173f0a0` through `80d2df6f`: protect arena/page/heap/process metadata, revise
  secure levels, require checked frees at MI_SECURE>=2, and consolidate process
  state/options. `810774fb` handles guard protection on Windows image memory
  where MEM_RESET fails. The Cargo secure feature still selects MI_SECURE=4.
- `cbd6dcec`: simplify the internal page map to two levels, including 32-bit.
  The heap/init.c → heap/process.c move and metadata helpers are internal.

## API, build and performance decisions

Read the diff of all four public headers. The selected range only changes the
page-reclaim default comment in mimalloc.h. There are **no new public C names,
option IDs, callbacks, signatures or exposed layouts**. Before/after JSON API
inventories are byte-identical: **133 functions, 45 option IDs, 96 intentionally
unbound exports**, C version 30601. The host C projection and all seven controls
still check **124 extern signatures, 9 callbacks and 3 layouts**.

The page-reclaim default and -1/0/1 startup settings are checked in independent
processes. Windows static-CRT compatibility remains guarded by source anchors
and target CI. New native CI coverage explicitly runs secure metadata tests and
macOS fork/pprof with zone override; existing Linux unwinder, parser/no-THP,
provider and archive checks remain in force. The source tree stays pristine.

No additional native API wrapper or Cargo secure level is introduced. The
existing option API already controls the changed policy. Reclaim, metadata
protection and process-state changes can affect latency/RSS; they are not
represented as measured throughput gains. Native musl unwinding and untested
Rust CHERI/WebAssembly targets retain their prior validation boundaries.

See [the latest-five-commit audit](REVIEW_0.7.3_2026-10-28.md) for Rust findings,
no_hooks code-generation evidence, benchmark corrections and validation scope.
All package versions remain 0.7.3. Changelog changes are consolidated; this
update authorizes source commit/push only, without tagging or publication.

---

The 2026-10-26 and older reports below are historical evidence for their own
pins and must not override the current revision/validation decisions above.

# 0.7.3 upstream and API review — 2026-10-26

## Source selection

The refreshed project main was `26ae27f`. The latest official upstream release
is still [v3.6.0](https://github.com/microsoft/mimalloc/releases/tag/v3.6.0).
This update pins
[`3828cfeefbdab6d276fafa35b945e314742b5302`](https://github.com/microsoft/mimalloc/commit/3828cfeefbdab6d276fafa35b945e314742b5302)
from dev3: **41 commits** after `b18ab4ee`, with C version **30601**. It is a
**v3.6.1 development snapshot**, not an official v3.6.1 release. The concrete
reasons to move past the release tag are the fork-child crash fix and the
stats-merge performance correction. The revision is immutable rather than a
floating branch dependency.

## PRs and direct commits

GitHub PR `merged_at` was checked separately from commit messages. Relative to
the previous audit, the newly merged PR is
[#1455](https://github.com/microsoft/mimalloc/pull/1455), merged into dev3 on
2026-10-24. It prefers Emscripten's backend over WASI when both macros are
present. Follow-up direct commits add Emscripten page-map/environment support.
[#1452](https://github.com/microsoft/mimalloc/pull/1452) remains closed without
a GitHub merge; its Rust/sys split was incorporated directly before this range.
The earlier merged #1445/#1446/#1447/#1449/#1450 and main3 workflow-only #1451
remain documented in the archived 0.7.2 review below.

| Change | Evidence and effect |
| --- | --- |
| `12db0977`, `3828cfee` | [#1456](https://github.com/microsoft/mimalloc/issues/1456): defer dead-thread cleanup out of the fork handler; extend/fix native fork tests. This is a direct fix referencing an issue, not a merged PR. |
| `f0032d4c` | [#1458](https://github.com/microsoft/mimalloc/issues/1458): raise the default stats merge threshold from 512 KiB to 4 MiB after a reported allocation-batch regression. Parent-heap statistics become less immediate. The reported percentages are workload-specific upstream evidence, not measurements of this Rust release. |
| `a0816267`, `072f5d12` | [#1454](https://github.com/microsoft/mimalloc/issues/1454): use the compiler's `unwind.h` / `_Unwind_Backtrace` fallback, avoiding LLVM libunwind's missing `unw_backtrace`; stabilize the native profiling test. |
| `79504a2b`, `c014c6be` | Correct C++ operator symbol mangling for the target size type and x32 virtual-address/popcount handling. |
| CHERI series through `5db91f33` | Preserve capability provenance/bounds, separate address/size arithmetic, and use `page_start` internally. These are significant internal changes; CHERI support is not claimed for the Rust wrappers without a Rust target/toolchain validation. |

An uncoordinated fork child that only calls exec or _exit no longer traverses
other threads' potentially inconsistent allocator structures. A child that
continues allocating still needs all other threads quiescent outside mimalloc
at the fork; inherited locks can otherwise retain pages. Neither this fix nor
the native fork test makes arbitrary Rust operations safe after a multithreaded
fork. macOS also has independent Objective-C runtime fork restrictions.

## Public API and ABI audit

All four public header diffs were read: `mimalloc.h`, `mimalloc-profile.h`,
`mimalloc-stats.h` and `mimalloc/qsbr.h`. Only the numeric version and the
stats-threshold default comment change. There are **no new public C function
names, option IDs, signatures, callbacks or exposed layouts**. MI_STAT_VERSION
remains 6. Internal helpers such as `_mi_fork_epoch`, CHERI pointer helpers and
`page_start` are not new public APIs.

The before/after inventories differ only in `source_version`: 30600 → 30601.
They retain **133 Rust functions, 45 option IDs and 96 intentionally unbound
C exports**. The existing Rust option API already exposes the changed control;
its documentation and clean-process tests now cover the new default and the
previous/disabled configurations. No speculative wrappers or Cargo flags are
added. The C projection checks **124 extern signatures, 9 callbacks and 3
repr(C) layouts**, with all seven negative/matching controls passing locally.

## Build and performance boundaries

The guarded Windows static-CRT compatibility transform remains necessary; its
source anchors and thread cleanup must continue to pass both local controls
and Windows CI. Linux/Android no-THP source probes remain active. GlobalAlloc's
aligned forwarding path and the allocator-neutral profiling dependency graph
are preserved.

Upstream CMake probes the compiler unwinder when execinfo is absent. Linux CI
now forces that branch and checks that MI_HAS_UNWINDH actually succeeded before
running native profile/pprof tests. This exercises the fallback on Linux GNU;
it does not establish native musl unwind support. The Cargo build still does
not enable that fallback automatically on musl. WebAssembly/CHERI changes are
inherited source, not a new claim of tested Rust target coverage.

The default stats threshold is eight times larger, so threshold-triggered
merges can be less frequent. This is a mechanism change, not a guarantee of
throughput or tail-latency gains. Keep the existing runtime option and startup
`MIMALLOC_STATS_MERGE_THRESHOLD=512KiB` / `0` controls for freshness or opt-out.
Do not change sampling defaults or enable arena purge-on-free globally on this
basis. See [the full 0.7.3 review](REVIEW_0.7.3.md) for verification and remaining
measurement priorities.

All three crates and internal requirements are synchronized at **0.7.3**, with
one shared changelog section and no Unreleased section. The user requested
commit/push only; no 0.7.3 tag or package publication is part of this update.

---

The following review is retained as historical evidence for 0.7.2. Its source
selection, commands/results and publication boundary describe that earlier
review; they do not override the current source selection above.

# 0.7.2 upstream, API and performance review — 2026-10-24

## Result and scope

The final main-based report-drain and streaming-hash refactor is documented in
[the 2026-10-25 global review](REVIEW_0.7.2.md). The source/PR audit below
retains its original review date and upstream pin.

All three crates and internal requirements are **0.7.2**. The shared changelog
has one 0.7.2 section and no Unreleased section. This update is for commit/push;
no 0.7.2 tag or package publication is authorized.

The review covers the upstream delta, public headers/ABI, platform build
compatibility, GlobalAlloc forwarding, Heap/ThreadHeap/ArenaId lifetimes, and
the profiling provider boundary and live-snapshot path. No additional confirmed
Rust runtime defect was established in the reviewed paths. The concrete binding
gap, obsolete Unix patch and stale native-profiling documentation are addressed
below. Performance candidates are separate from verified defect fixes.

## Rust maintenance-tool migration

Repository-owned maintenance and release logic now uses the unpublished Rust
xtask crate. The nine retired scripts and the CI interpreter setup are removed;
API inventories, C ABI mutation controls, provider isolation, archive extraction,
registry checksums and A/B/B/A drift/loss gates remain enforced. Default workspace
members remain the three published crates, so tool dependencies do not become
allocator/profiler runtime dependencies. See [the tool guide](xtask/README.md).

Historical command spellings below have been updated to the current Rust CLI.
Earlier measurements and validation provenance remain tied to their original
pins and logs; command migration does not revalidate those measurements.

## Upstream source and merged PR audit


Move from `b5d94fe81c3b710499aaed3956b02fb1a8febb94` to the official
[v3.6.0 release](https://github.com/microsoft/mimalloc/releases/tag/v3.6.0),
whose annotated tag resolves to
[`b18ab4eef383f655e760881b02eff8af02800879`](https://github.com/microsoft/mimalloc/commit/b18ab4eef383f655e760881b02eff8af02800879).
This is **16 commits** after the 0.7.1 pin. The numeric C version remains
**30600**; 0.7.1 already used that number for a development snapshot.

GitHub `merged_at` and base branches were checked independently of commit
subjects. Closed PRs with manually incorporated changes are not counted as
GitHub merges.

| PR | Verified status and relevance |
| --- | --- |
| [#1445](https://github.com/microsoft/mimalloc/pull/1445) | Merged into dev3. Fixes the MI_NO_THP dangling else; removes the need for our Unix source-generation patch. |
| [#1446](https://github.com/microsoft/mimalloc/pull/1446) | Merged into dev3. Makes the Unix/Emscripten pthread key atomic, publishes only a successfully created key and exchanges the invalid sentinel during teardown. |
| [#1447](https://github.com/microsoft/mimalloc/pull/1447) | Merged into dev3. Corrects the signed/unsigned PMD-size comparison. Native probes no longer suppress sign-compare diagnostics. |
| [#1449](https://github.com/microsoft/mimalloc/pull/1449) | Merged into dev3. Adds an upstream Rust arena wrapper. The underlying C query functions already existed; this project had not bound two of them. |
| [#1444](https://github.com/microsoft/mimalloc/pull/1444) | Closed, `merged_at` absent. Commit `395bfec2` incorporates arm64_32 support using a 64-bit system-register temporary. |
| [#1448](https://github.com/microsoft/mimalloc/pull/1448) | Closed, `merged_at` absent. Commit `caaf3bc4` adds opt-in processing of expired arena purges during free. |
| [#1450](https://github.com/microsoft/mimalloc/pull/1450) | Release integration merged into main3. The selected release tag resolves to the source commit above. |
| [#1451](https://github.com/microsoft/mimalloc/pull/1451) | Merged into main3 after the tag; changes upstream test-workflow permissions, not allocator runtime behavior. Outside this pin. |
| [#1452](https://github.com/microsoft/mimalloc/pull/1452) | Closed without a GitHub merge. The Rust/sys split already landed directly as `ff8a8786`; it is not a new C API. |

Other direct changes include `1ff2382f` (native pprof timestamps) and `11984a58`
(pinned-page guard handling). Native pprof now writes epoch nanoseconds and an
elapsed duration, replacing the old monotonic-clock value with incorrect units.
Pinned pages avoid unprotecting guards that were never installed.

At review time dev3 is `a0816267`, three commits after the release tag, with a
3.6.1 development version. Its unwind change addresses
[issue #1454](https://github.com/microsoft/mimalloc/issues/1454): LLVM libunwind
on musl does not provide the old `unw_backtrace` fallback. Keep this update on
the formal v3.6.0 tag. Our cc build does not enable `MI_HAS_LIBUNWINDH` on musl;
it therefore does not select that failing fallback. This also means native
musl backtraces are not enabled by default. The allocator-neutral Rust profiler
uses its own backtrace implementation. Explicitly configuring the native
libunwind fallback or building upstream CMake on affected musl systems remains
a known limitation of this pin; the post-release fix is not claimed as included.

## API parity and delivered changes

`mimalloc.h`, `mimalloc-profile.h`, `mimalloc-stats.h` and `mimalloc/qsbr.h` are
unchanged between the old pin and this tag. There are **no new C function names,
option IDs or public ABI layouts** in this delta. MI_STAT_VERSION remains 6.

The new Rust arena contribution exposed an existing binding gap. Add raw
`mi_arena_area` and `mi_arena_contains`, plus `ArenaId::area` and
`ArenaId::contains`. This uses the existing copyable, process-lifetime arena
identifier and does not introduce an arena destructor or an unchecked slice.

- `area` returns a raw reserved start/size, including allocator metadata and
  possibly uncommitted pages. It grants no ownership or memory access rights.
- `contains` compares address membership, including subarenas, without reading
  the queried pointer. Null returns false; membership does not prove that an
  allocation is live, correctly sized or accessible.
- A contract test creates two separate exclusive arenas, checks a real aligned
  heap allocation, rejects null/other-arena membership and checks queries after
  heap deletion and from a worker thread.

The name/option gate now covers **133 Rust functions and 45 option IDs**. The
C projection checks **124 extern signatures, nine callbacks and three repr(C)
layouts**; seven negative controls reject ABI mutations. There are still 96 C
exports outside the binding scope, including compatibility, process teardown,
subprocess and visitor APIs. This is an inventory, not a claim of complete C
API coverage or of runtime validation of every export.

Remove `unix_compat.rs`, its Cargo archive entry and the no_thp OUT_DIR source
generator. Linux/Android now compile upstream `static.c` directly. The native
probe compiles all four MI_NO_THP/MADV_NOHUGEPAGE combinations from unmodified
source and runs bounded-parser, PMD fallback and advice controls. A mutation
reintroduces the dangling else and must fail compilation. Retain Windows
static CRT bootstrap compatibility: the relevant upstream startup paths have
not acquired an equivalent fix.

Correct the wrapper README's obsolete claim that dedicated heaps/workers stay
excluded from native sampling. Lazy activation and nested-allocation suppression
are already exercised by the native callback contracts. No profiler sampling
or GlobalAlloc hot-path policy changes are introduced here.

## Performance and completeness opportunities

These are **informational engineering priorities**, not measured speedup claims
or newly established correctness defects.

| Priority | Opportunity and tradeoff | Evidence needed before changing defaults |
| --- | --- | --- |
| 1 | Evaluate `CFLAGS=-DMI_ARENA_PURGE_ON_FREE=1` for bursty/idle workloads. It processes expired purges on arena free, but can add work to free paths and cannot guarantee an idle process returns all memory. Keep it off by default. | Isolated old/new or off/on A/B/B/A runs with throughput, p99 latency, committed bytes and RSS; reject results on baseline drift. Local API/arena tests only establish correctness. |
| 1 | Validate THP policy on real Linux kernels with 16/64 KiB base pages and large PMD sizes. Host-C probes verify decisions, not kernel RSS or advice effectiveness. | Faults, RSS, collapse/purge behavior and tail latency for small and 64 KiB allocations. Preserve negative advice for oversized eligible mappings. |
| 2 | Profile stack capture, live metadata and report-time shard copying before changing profiler representation or lock strategy. Retain loss/quality accounting and allocator-reentrancy constraints. | Representative concurrent reports and pressure workloads, sampled/dropped/pending events, report latency and metadata footprint. Existing 0.7.1 measurements below do not establish results for this pin. |
| 2 | Investigate portable native unwinding on musl/Android without assuming a host header implies target linkability. Consider the post-v3.6.0 unwind fix with compiler/link probes and real target execution. | Static/dynamic musl plus LLVM/GCC unwinder coverage, nonempty native stacks and failure controls; preserve cross-compilation. |
| 2 | Reuse existing ThreadHeap views per worker when switching heaps frequently, and tune collection from the owning worker. | Workload measurements showing TLS lookup/collection cost; preserve parent/context lifetimes and late-TLS restrictions. |

## Validation and limits

Local stable Rust 1.99.1 / macOS arm64 validation passes:

- all-target workspace check; default, secure/debug, no_profile,
  secure/debug/no_profile and all-feature workspace tests;
- 45 allocator unit cases, 71 profiler unit cases, native callback/linkage and
  28 independent-process environment-option cases, plus the arena query contract;
- formatting, all-target/all-feature Clippy with warnings denied, rustdoc with
  warnings denied, header/option inventory and C ABI/negative controls;
- independent RustFS and upstream-mimalloc provider graphs, optional RustFS
  convenience API, and normalized profiling archive default/all-features/release
  and provider tests using local 0.7.2 dependency patches;
- both normally ignored multithreaded/live-heap pressure tests explicitly pass
  in a release-mode consumer of the RustFS allocator provider;
- sys and wrapper archive verification; sys archives contain 102 files after
  removing the obsolete compatibility module;
- upstream Debug/C allocation, fill, arena, bitmap, fork, QSBR, profile and pprof
  tests: **8/8**; additional purge-on-free API/arena tests: **2/2**. The latter
  commands are also added to the existing Linux/macOS native CI jobs.

No isolated before/after performance experiment was run; no throughput or RSS
improvement is claimed. Real arm64_32 execution, 16/64 KiB Linux kernels and
TSan verification of process-exit races were not performed locally. The existing
CI covers Linux/musl, Windows/clang-cl/static CRT, macOS and Rust 1.95; the exact
new-commit results must be checked after push. No historical toolchain was
installed because of upstream's nested Rust package.

## Archived 0.7.1 and earlier reviews

Everything below is dated evidence for earlier pins, not a statement of current
release status or performance. Version 0.7.1 was subsequently tagged and published;
this 0.7.2 update is intentionally not published.

# 0.7.1 upstream, API and performance review — 2026-10-21

## Result and version provenance

`git pull --ff-only` reported the clean repository current at `bde12c6`.
All three crates and internal requirements remain **0.7.1**. Pending notes are
consolidated into the single 0.7.1 changelog section dated 2026-10-21. No tag or
package publication is requested. The parent revision's
[48 CI jobs passed](https://github.com/houseme/rustfs-mimalloc/actions/runs/39459111633).
New-commit CI is checked after push.

Mimalloc advances from
[`e34c9d38`](https://github.com/microsoft/mimalloc/commit/e34c9d383fcdc876739a2e15dbc3f3aad211ace3)
to [`b5d94fe8`](https://github.com/microsoft/mimalloc/commit/b5d94fe81c3b710499aaed3956b02fb1a8febb94),
**31 commits** later, including merge commits and whitespace cleanup. The full
0.7.1 update is 54 commits beyond `6f45cc52`. Source version **30600** still
identifies a V3.6.0 development snapshot. The latest published release remains
[v3.5.3](https://github.com/microsoft/mimalloc/releases/tag/v3.5.3); the refreshed
v3.6 tag-prefix query is empty. No unrelated dependency update is included.

## Merged PR and direct-commit audit

Nine PRs have merged into `dev3` since the previous pin; direct REST reads
confirm each merged state, base branch and merge commit, and each is reachable
from the selected source. [#1431](https://github.com/microsoft/mimalloc/pull/1431)
is now **closed without a GitHub merge**; its THP work landed via direct commits.
A commit mentioning a PR is not counted as another PR merge.

| Merged PR | Change and scope |
| --- | --- |
| [#1432](https://github.com/microsoft/mimalloc/pull/1432) | Native pprof allocation failures abort snapshot construction before file output; clean up failed objects/locations and guard backtrace-triggered recursive sampling. Register Linux pprof coverage and deterministic OOM recovery. |
| [#1435](https://github.com/microsoft/mimalloc/pull/1435) | Emscripten uses the always-available builtin allocator entry points instead of requiring emmalloc linkage. Target execution is not claimed here. |
| [#1436](https://github.com/microsoft/mimalloc/pull/1436) | Put force-inline qualifiers before the return type to satisfy GCC declaration diagnostics. |
| [#1437](https://github.com/microsoft/mimalloc/pull/1437) | Mark buffers actually written by raw read/getrandom syscalls initialized for MSan. Normal builds compile the annotation away; this pass does not claim an MSan run. |
| [#1438](https://github.com/microsoft/mimalloc/pull/1438) | Optional `MI_NO_CXX_NEW_HANDLER` omits the weak C++ handler symbol for C-only embeddings. Default behavior stays intact. |
| [#1439](https://github.com/microsoft/mimalloc/pull/1439) | Quote relative public-header includes for vendoring; no function or layout change. |
| [#1440](https://github.com/microsoft/mimalloc/pull/1440) | Avoid a non-constant PAGE_SIZE preprocessor expression in secure WASI builds. No WASI execution is claimed. |
| [#1442](https://github.com/microsoft/mimalloc/pull/1442) | Optional `MI_NO_ALIGN_FALLBACK_WARNING` suppresses the benign over-allocation fallback diagnostic. |
| [#1443](https://github.com/microsoft/mimalloc/pull/1443) | Declare linker-owned `__ImageBase` extern in C. Remove the now-redundant local ImageBase patch; retain the separate static-CRT bootstrap compatibility. |

Additional direct changes matter to this wrapper:

- `c1747f56` clears the inherited permanent profiling exclusion on ordinary new
  thread heaps. Sampling activation still waits for generic-allocation maintenance.
- `e7de0f26` guards `on_alloc` allocations per thread; `70640995` preserves
  sampling state through no-sample generic allocation rather than temporarily
  resetting/restoring a stale sample rate.
- `76de0410` fixes K/KiB scaling and native byte-valued profiling defaults.
- `f8a38c68`/`5966193f` refine negative THP advice: the mapping must be at least
  the detected PMD size above 8 MiB; positive-advice alignment eligibility is
  checked separately. Negative advice does not depend on an allow-large request.
- `97178171` reorders private page fields to avoid arm64 paired accesses;
  `b5d94fe8` replaces the earlier owned-page release-only branch with a single
  weak acquire-release CAS. No Rust atomic ordering was weakened. Older results
  from the now-reverted CAS implementation are not performance evidence for this pin.
- `f142a26d` keeps empty QSBR pages in the abandoned mapped state so allocation
  can find/reclaim them. The existing lifecycle contracts remain covered.

## Native profiling and configuration verification

The earlier e34 review's statements that profiling defaults only changed in
comments, and that K suffixes were still unusable, are superseded by this source.
The old implementation stored byte-valued defaults as 512 and 1,048,576; this
update actually sets **524,288 bytes per sample** and **1,073,741,824 bytes per
automatic allocation snapshot**. No automatic profiler starts without enabling
it. Public option IDs and explicit callback sample-rate units remain unchanged.

`options_env` now runs 28 independent startup processes. New cases verify K/KiB
and hexadecimal suffixes for byte- and KiB-stored options, plus both raw and
size getters for the real default values. This includes `no_profile` builds;
removing native sampling does not remove the options API.

New callback integration tests attach a profiler before creating a dedicated
context on the caller and on a worker. The test advances 2,048 generic allocations
through native lazy activation, then checks 64 sampled allocations. One callback
makes a bounded nested allocation: it completes but generates no additional
sample, and frees remain balanced. With `no_profile`, all callback counters stay
zero. This establishes eventual dedicated-context activation, not immediate or
universal worker sample coverage. Profiler ownership/callback lifetime constraints
still require raw FFI; no safe RAII profiler is added.

The native pprof writer now builds best-effort output, unwinds failed allocations
and skips file creation on construction OOM. Linux CI executes its deterministic
OOM/no-file/recovery case with malloc override enabled, where backtrace recursion
matters. I/O errors are not transactional file replacement, and these native fixes
do not make Rust `Vec`/pprof allocation fallible. The independent Rust profiler
keeps its existing bounded-record/drop behavior.

Both new build controls can be passed through target-specific CFLAGS. Host release
archive probes verify that the default build retains the weak new-handler symbol
and alignment-warning text, while explicit opt-ins omit them. Disabling the
handler changes the raw `mi_*new` OOM path; neither macro is enabled by default
or expanded into another Cargo feature.

## QSBR lifecycle retained from earlier 0.7.1 work

The earlier reclaim commits changed internal lifecycle behavior, not public declarations:

- Protected heaps now use `mi_option_page_full_retain` like ordinary heaps:
  nonnegative values allow full-page abandonment; negative values retain the
  full queue. QSBR no longer forces full-queue retention.
- When the last free makes an abandoned protected page empty and its grace
  period is unfinished, free-side collection obtains `mi_heap_theap` for the
  same heap. It can initialize the receiving thread and context, reset the
  retirement countdown and attach the page to that context's delayed queue.
  This empty-page progress path bypasses nonempty reclaim limits, including -1.
- `_mi_theap_page_reclaim` now returns whether it released an empty page.
  `_mi_page_fresh_alloc` retries when it returns true, so it never returns that
  freed page to the allocation path. Both free-side callers consume the page
  and do not access it afterward; the nonempty reclaim caller only increments
  a receiving-context counter after the call.
- The ordinary build keeps `MI_QSBR=0`, so its delay predicate remains false
  and the new protected-page TLS-initialization branch is inactive. The shared
  empty-page reclaim/retry logic is still compiled into ordinary builds and is
  covered by allocation, remote-free and owner-exit regressions.

Expanded Rustdoc/README guidance excludes late TLS-destructor frees of QSBR
allocations after mimalloc thread shutdown. A stable runtime domain, stopped
readers/mutators before terminal destruction, and protection against block reuse
remain host responsibilities. The constructor stays raw FFI and returns
null/ENOSYS in ordinary builds; no Cargo feature or owning safe heap is added.
The private changed helper is not exposed as a Rust API.

Upstream's enabled C suite now runs **29 named contracts**, including tests for
full-page abandonment, delayed empty arena/OS pages with reclaim disabled,
singleton pages, fresh thread initialization and retries after releasing ready
pages. All six focused native test executables pass locally. This validates a
fake runtime and allocator lifecycle, not a production Rust reader protocol or
weak-memory proof. FIFO delayed queues can still retain ready pages behind an
unfinished head; inactive contexts still need a runtime-owned progress policy.

## C build dependency review

[cc 1.9.0](https://github.com/rust-lang/cc-rs/releases/tag/cc-v1.9.0) includes
compiler-flag ordering and disabled linker-plugin-LTO fixes, compiler environment
rebuild tracking and MSVC object/archive path changes. These affect native build
integration, not the Rust allocation algorithm. The existing clang-cl/static-CRT,
musl, custom-tracking and feature-matrix jobs exercise relevant build paths.
Its sanitizer forwarding is an upstream capability; this pass does not claim
an AddressSanitizer run or add a Cargo sanitizer feature.

[find-msvc-tools 0.1.15](https://github.com/rust-lang/cc-rs/releases/tag/find-msvc-tools-v0.1.15)
refreshes Windows bindings. Both dependency manifests declare Rust 1.65.0,
which does not replace the project's executed Rust 1.95 compatibility check or
introduce a workspace MSRV declaration. The final lockfile also resolves
`crc32fast` 1.5.3 through the profiling crate's `libflate` dev-dependency;
`cargo tree -i` verifies this is test-only. Workspace/default and all-feature
tests and Clippy are repeated with that final resolution. Cargo.lock changes
only these three external packages; workspace crate versions remain 0.7.1.

## Profiling report buffer improvement

Reading the complete live-snapshot/realloc paths identified a report-time memory
cost: reserving a configured shard's capacity even when its live map is empty.
Under the default 16,384-slot configuration, a release-mode regression probe at
`16c5f34` observed 256 reserved vector elements for an empty snapshot. One entry
followed by empty shards grew that buffer to 512 elements. On this macOS arm64
build, `LiveAllocationSample` is 536 bytes.

| Snapshot state | Previous vector capacity | Updated vector capacity |
| --- | ---: | ---: |
| No retained records | 137,216 bytes | 0 bytes |
| One retained record | 274,432 bytes | 536 bytes |

The same release-mode test reproduced the old behavior before the change and
passes afterward. These values measure the live-copy vector's requested storage;
they exclude allocator bookkeeping, preallocated hash tables, aggregation,
symbolization and pprof output. This establishes a specific temporary-capacity
reduction, not process RSS, latency or throughput attribution.

The updated vector starts from the existing atomic occupancy counters. They are
a sizing hint, not a correctness predicate: concurrent admissions can make the
estimate too small. Before copying, the code checks actual map length under its
shard lock. If space is insufficient, it unlocks, reserves that shard's hard
limit, and locks again. Every later admission fits that bounded reservation;
copying cannot grow the vector while holding the lock. Realloc reservations,
table rebuilding, membership counters and removal-before-provider-free retain
their existing behavior. No allocator hot-path code, sampling default or public
API is changed.

Two regressions check empty/sparse capacity and a deterministic underestimate
with newly admitted records, including a pending realloc slot. Existing
concurrent reporting/cross-thread free and explicit pressure tests cover the
full public path. The live table's initialization footprint remains unchanged;
this change does not implement stack interning or alter its metadata counter.

## Native THP correction and build compatibility

The preceding review's meminfo finding is resolved in the new source: PMD size
comes from sysfs. Ordinary mappings at least as large as a detected PMD above
**8 MiB** receive negative advice, separately from positive-advice eligibility.
The latest code also terminates bounded sysfs
reads and uses the length-bounded integer parser. This removes the earlier
512-byte meminfo-read limitation and hugetlb/THP-field confusion.

**`MI_NO_THP` leaves a dangling `else` in the native Unix mapping path.**
Severity: Major, fixed in this integration. Read the complete `unix_mmap` path:
when `MADV_NOHUGEPAGE` exists, its oversized-page `if` is followed by `else`, but
`MI_NO_THP` removes the positive-advice statement that would follow it. A C
syntax probe reproduces the error. The crate's Linux `no_thp` feature defines
that macro, so the unmodified new pin breaks a supported build configuration.

`unix_compat.rs` removes only that `else` in an OUT_DIR source copy for
Linux/Android `no_thp` builds. Exact replacement counts reject source drift.
Default Unix builds keep upstream source. Windows dynamic CRT now uses the
upstream ImageBase declaration; static CRT keeps its separate bootstrap edits.
`MI_NO_THP` and `MI_DEFAULT_ALLOW_THP=0` remain enabled, and oversized-page
`MADV_NOHUGEPAGE` remains present. The submodule is pristine. The helper and
native test fixture are included in the normalized sys archive. CI also adds
an explicit musl `secure,no_thp` cross-build alongside existing GNU coverage.

Host C controls extract the actual vendored parser, PMD detector and `unix_mmap`
function, applying the same Rust compatibility helper for `no_thp` variants:

- Non-NUL integer inputs end at a protected memory page, covering zero-length,
  signs, hexadecimal prefixes, LONG_MIN/MAX and overflow. Crossing the explicit
  bound faults the probe instead of silently passing in a large backing buffer.
- PMD fixtures cover 2/8/32/512 MiB and missing, empty, invalid, zero or negative
  values. No probe reads the host's actual Linux sysfs state.
- Four macro combinations cover THP enabled/disabled and presence/absence of
  `MADV_NOHUGEPAGE`. Advice checks cover the 8 MiB boundary, oversized mappings,
  caller opt-out, disabled runtime options, failed mappings, sub-PMD ranges and
  negative advice independent of positive-advice alignment eligibility.
- The patched combinations compile/run. The unpatched `MI_NO_THP` plus negative
  advice combination is a failing compile control; changed patch anchors fail.

These controlled host tests verify bounded parsing and advice decisions. They
do not measure real Linux PMD allocation, successful kernel advice, Android
execution or RSS reduction. Invalid/missing size data retains the 2 MiB fallback. Validate RSS,
faults and latency on the deployment kernel, particularly with THP=always.

## Public API and configuration audit

The latest public-header edits are includes/comments; no new public function,
option ID or callback layout requires a Rust binding. Private page/tld layouts
changed and remain opaque to Rust. All audited signatures/layouts still match.
MI_STAT_VERSION remains 6. Over the full 0.7.1 update, root `mimalloc.h` changed
the numeric version and renamed one option, and the experimental factory in
**`mimalloc/qsbr.h`** was added to both API and ABI audits.

| Surface | Exposure and constraints |
| --- | --- |
| `mi_heap_new_qsbr()` | Added raw sys FFI. Default MI_QSBR=0 builds report ENOSYS and return null. The integration executable proves the symbol actually links and verifies the disabled result through the error callback. |
| Four QSBR runtime hooks | `mi_heap_qsbr_init`, `mi_page_qsbr_clear`, `mi_page_qsbr_is_clear`, `mi_page_qsbr_should_delay` are supplied by a host runtime. They are not allocator-exported functions to declare or call as ordinary Rust FFI. |
| `mi_option_unsafe_guarded_precise` | New associated constant at ID 31. The old `mi_option_guarded_precise` enum variant is retained, so qualified references and existing glob imports still compile. Audit validation follows the alias to the C name and rejects numeric drift. |
| `mi_option_page_reclaim_on_free` | Now copied into a heap during creation. Later option writes affect newly created heaps, not existing heaps or their future thread contexts. The main heap may be created before Rust main, so use the environment before process startup to configure its creation policy. |
| Guarded/profile configuration | Guarded sampling remains byte-based. Native profile defaults and K suffix scaling are actually corrected at this pin; prior comments-only interpretation is withdrawn. Explicit raw option units remain option-specific. |

The factory is deliberately not a safe `Heap` constructor. Enabled QSBR builds
need host-defined, zero-initialization-compatible C metadata embedded in the
single-source build, a reader/grace-period implementation, and callbacks that
do not allocate, recurse or wait for readers under allocator locks. Protected
heaps reject normal `mi_heap_delete`, even when empty; terminal destruction
requires all readers and mutators to have stopped. The stable domain must
outlive its abandoned pages. QSBR delays page release, not block reuse, and does
not make arbitrary reads of freed Rust objects valid. There is no Cargo QSBR
feature or Rust reader algorithm in this delivery.

The upstream `test-qsbr` binary supplies its own fake runtime, compiles an enabled
adapter separately, and passes. It validates the primitives, not a production
Rust or CPython reader implementation. Ordinary crate layouts and fast paths
keep QSBR disabled.

API parity passes for **131 Rust function names / 45 option IDs**. The C compiler
projection passes **122 extern signatures / nine callbacks / three exposed C
layouts**. Seven positive/negative controls include legacy option spelling and
renamed-option numeric drift. These probes do not replace actual linking,
platform execution or the host runtime's safety proof.

## Functional and concurrency review

| Area | Finding / disposition |
| --- | --- |
| Remote-free ordering | Read the restored weak acquire-release CAS loop and ownership transition. Every successful remote-free CAS has acquire-release ordering. The prior release-only branch is gone; Rust recorder atomics and general free routing are unchanged. This is source reasoning plus regression coverage, not a formal weak-memory proof. |
| Contended free/reuse | Added eight-consumer free batches for 64 B, 4 KiB and 64 KiB blocks, checking payload and subsequent zero allocation. An additional two-producer/four-consumer test overlaps allocation, remote frees and owner-thread exit, drains 1,536 blocks and retains the parent heap throughout. It records corruption until after draining to avoid stranding producers on a failed data assertion. |
| Collection scope | `mi_heap_collect` in `src/heap/theap.c` resolves the calling thread's context; it does not walk every worker. Rust documentation now makes that scope explicit for both collect APIs. Calling collect on a coordinator is not a complete idle-worker/RSS reclamation policy. |
| Heap/context safety | Ordinary owned/borrowed heap lifetime behavior, !Send/!Sync cached views, aligned allocation, cross-thread free, context deletion and direct-OS-page tests remain enabled. QSBR handles stay raw because normal owning Drop would use the rejected delete operation. |
| Unsafe options | Setter docs explicitly require values to preserve active allocation contracts, in addition to excluding concurrent access to upstream non-atomic options. Precise guarded placement disables normal minimal rounding; ordinary aligned dispatch and defaults remain unchanged. |
| Native profiling | Ordinary contexts clear permanent profiling exclusion. Caller/worker dedicated heaps produce samples after lazy activation, and bounded nested on_alloc allocations produce no recursive samples. OOM behavior is best effort. The independent Rust profiler does not use native activation. |
| QSBR page progress | Read every internal reclaim caller after its return type changed. Allocation retries released empty pages; free-side callers do not dereference consumed pages afterward. The new host-runtime late-TLS restriction is documented; ordinary builds keep the delay/TLS path disabled. |

## Profiling provider review

The predecessor 0.7.0 introduced `SamplingAllocator<A>`. Its constructor retains
the supplied instance, and each `GlobalAlloc` operation forwards the exact
pointer/layout/new-size contract to that instance. It uses static dispatch;
there is no provider selection or virtual dispatch added to allocation calls.
`SamplingMiMalloc::new()` remains behind the additive `rustfs-allocator` feature.
Default profiling dependencies remain allocator-neutral.

Both generated consumer workspaces pass shared behavior contracts and optimized
profile tests independently:

- RustFS provider selects only `rustfs-mimalloc` and `rustfs-mimalloc-sys` at 0.7.1,
  using this new C source pin.
- Registry provider resolves `mimalloc` 0.1.52 / `libmimalloc-sys` 0.1.49, with no
  RustFS allocator reachable. It does not consume the vendored development pin
  or the newly added upstream `contrib/rust` crate.

The stateful-provider tests cover alignment, zeroing, failure, in-place/moving
realloc and cross-thread free independently of provider size classes. Session
generations, visible TLS admission, live realloc reservation/rollback and
bounded drop reporting remain unchanged. Default-core, compatibility API,
explicit pressure tests and normalized archive/provider checks pass with the
report-buffer update. Source-enabled optimized profiles are also checked by CI.
Native `no_profile` does not disable Rust wrapper
sampling. No profiler algorithm or default sampling policy changes in this pass.

## Native performance diagnostics at the preceding 1d03ecbd pin

The preceding pass's two frozen release executables compare `6f45cc52` and
`1d03ecbd` with the same
Rust 1.99.1 compiler, locked dependencies and default features. Each A1/B1/B2/A2
round runs in a new process with 50 samples, one-second warm-up, two-second
measurement and one Rayon analysis thread. No task-owned build or benchmark
runs concurrently. The shared macOS arm64 host is **not resource-isolated**.
These retained numbers do not measure the subsequent Unix startup/THP changes
through `b5d94fe8` and must not be relabelled as benchmarks of the latest pin.

| Case | A1 | B1 | B2 | A2 | Unit | A / B drift | Conclusion |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `alloc_dealloc/mimalloc/64` | 3.387 | 3.420 | 3.426 | 3.509 | ns | 3.60% / 0.18% | No attribution |
| `alloc_dealloc/mimalloc/4096` | 8.792 | 8.909 | 9.062 | 9.228 | ns | 4.96% / 1.72% | No attribution |
| `alloc_dealloc/mimalloc/65536` | 10.538 | 11.490 | 11.531 | 10.906 | ns | 3.49% / 0.36% | No attribution |
| `aligned_alloc/mimalloc/256` | 3.840 | 3.897 | 3.904 | 3.888 | ns | 1.24% / 0.19% | No attribution |
| `aligned_alloc/mimalloc/4096` | 8.634 | 9.066 | 9.019 | 8.921 | ns | 3.33% / 0.53% | No attribution |
| `cross_thread_free_batch/mimalloc/4096` | 13.095 | 13.331 | 13.411 | 13.362 | us / 256 blocks | 2.04% / 0.60% | No attribution |

All six cases meet the 5% repeatability screen, but the resource-isolation gate
is not met. Every attribution/improvement field remains false/null. The 64 KiB
allocation case had higher point estimates at `1d03ecbd` and deserves focused
controlled investigation. These loops do not measure multi-object payload
cache behavior, RSS or application throughput. Neither a production speedup nor
a regression attribution is established; no favorable retry replaces the data.
The earlier run wrote raw logs, intervals and frozen-build provenance to
`target/upstream-abba-071/`. That generated directory is absent in this checkout
on October 21; the table is retained historical evidence, not a new run.
Repeat on isolated resources with a same-binary control before candidate
attribution. Cache-sensitive 64 KiB traversal and allocator-only latency should
be measured separately.

## Profiling quality diagnostics and optimization priorities

The strict report-classifier controls pass again. A fresh October 21 diagnostic
uses `b5d94fe8`, `cc` 1.9.0 and the RustFS provider with Portable capture, one
worker and one second per row. No task-owned build/benchmark runs concurrently;
the shared host is not resource-isolated. As in current CI, quality enforcement
is disabled for the real pressure run, while rows retain PASS/LOSSY labels.

| Steady 1 MiB-interval scenario | Drained records | Record drops | Pending | Live drops | Periodic reports | Max report time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Allocation | 79,235 | 0.073146% | 0 | 0 | 18 | 952 us |
| Live heap | 84,398 | 0.017770% | 0 | 0 | 18 | 968 us |

These observed steady rows pass the quality classifier; the allocation row
still raises the configured overhead warning. Small-recorder post-workload
rows are lossy and are not sustainable-overhead evidence. Live-table payload
is 15,826,944 bytes (about 15.1 MiB), excluding control bytes and headers.
No short-run overhead ratio is promoted to a release or production guarantee.
Current raw outputs/history are in `target/review-071-latest-profiling/`.
The earlier `target/review-071-profiling/` directory is absent in this checkout.
The current raw rows also show 5,584/5,583 ns allocation p99 estimates. They
are short quality diagnostics, not a causal comparison with the older pin.

Prioritize further work in this order:

1. Validate the new PMD detection and negative advice on 16/64 KiB-page Linux
   systems, including THP=always and kernel advice failures. Audit deployed size
   environment values that compensated for the corrected KiB scaling/defaults,
   and retain tests for invalid zero-padded decimals.
2. Recheck the 64 KiB allocation point estimates on isolated Linux/macOS resources,
   then measure cache-sensitive payloads, RSS, faults and tail latency. Cache
   spreading can target payload conflicts while changing allocation-only costs.
3. Arrange collection/abandonment on the appropriate worker contexts before
   tuning retention, THP and purge policy for burst/idle services. Account for
   heap-creation-time reclaim defaults and measure OS-call/RSS tradeoffs. QSBR
   runtimes also need delayed-queue progress and protection against late TLS
   frees; the new reclaim behavior does not turn collection into a global sweep.
4. Profile Portable versus Native capture on supported Linux GNU systems and
   tune sample interval/depth against accuracy and p99 budgets. Keep both
   dropped-record and live-drop counters in every cost comparison.
5. Investigate bounded stack interning/compact live entries and reporting lock
   hold times before changing defaults. Maintain realloc rollback, address-reuse
   exclusion, loader identity validation and visibility of idle worker records.

## Validation and boundaries

Stable Rust 1.99.1 / macOS arm64 local evidence at `b5d94fe8`:

- Default, secure/debug/no-profile, no_thp/local-dynamic-TLS and all-feature
  workspace combinations pass. The unchanged
  allocator suite has 44 cases. The profiler now has 71 unit cases, shared behavior contracts,
  missing-allocator rejection, stateful-provider and compatibility API tests.
- Both normally ignored pressure tests are explicitly executed for this
  native/build update. Both isolated
  provider graphs pass behavior and optimized profile checks. Test-case
  serialization is not cited as race coverage: the contracts explicitly spawn
  their worker threads.
- Formatting, all-target/all-feature Clippy with warnings denied,
  rustdoc with warnings denied, API/ABI parity and seven controls pass.
- All three packages are rebuilt, including normalized profiling archive tests
  with local allocator/sys patches and both provider graphs. This does not claim that
  matching 0.7.1 registry packages were published.
- Updated upstream Debug/C `test-api`, `test-api-fill`, `test-arena`,
  `test-bitmap`, `test-fork`, `test-qsbr`, `test-profile` and `test-pprof` pass
  8/8. Linux override-mode pprof/OOM execution is separately required in CI.
- Default and secure/debug/no-profile custom-tracking examples pass again with
  actual hooks active in release builds using the final C build dependencies.
  Runtime metadata and numeric version agree at 30600.
- Native option parsing passes all 28 child processes in each local feature
  configuration. Three Unix compatibility tests cover exact source edits,
  fail-on-drift behavior and four host-C probe variants with a negative control.
  New dedicated-context/reentrant callback cases pass with and without native
  sampling. Host archive controls verify the two C build opt-ins.
- The archived 0.7.1 provider/archive checks used Python 3.12; those drivers\n  have since been retired in favor of Rust xtask. No historical
  toolchain was installed for upstream's new Rust crate. Rust 1.95 compatibility,
  Linux/musl and Windows execution at this pin are checked by the matching CI.

All three Cargo versions and internal requirements match 0.7.1. Dependencies
and Cargo.lock are unchanged in this pass. New-commit
CI results are reported after push. No release workflow
or package publication is requested.

## Historical reviews

Earlier pins, provider boundaries and measurements below are dated evidence,
not current validation or throughput conclusions.

## Three-crate review and 0.6.1 readiness — 2026-10-16

### Result and provenance

`git pull --ff-only` reported the repository current at `1fb36d2`. The starting
workspace was clean. All three crates remain **0.6.1**, with edition 2024,
matching workspace dependency requirements and no declared Cargo MSRV.
The empty Unreleased section is consolidated into the existing 0.6.1 section;
published 0.6.0 release notes are preserved. This pass commits/pushes code only,
without creating a tag or publishing packages.

The live upstream `dev3` head remains
[`6f45cc52`](https://github.com/microsoft/mimalloc/commit/6f45cc52f01413f2d86fe3c7c3ed6c6a86bdd13a),
which is already pinned. Fetch and public-header comparison show no source,
function, option or callback-layout delta. The latest upstream release remains
[v3.5.3](https://github.com/microsoft/mimalloc/releases/tag/v3.5.3), and the fixed
source remains on the post-v3.5.4 interim development line, version **30504**.
No submodule movement or new library API is warranted in this pass.

The merged-PR search since October 15 returns no additions. Refreshing the
October 14 onward search still returns [#1396](https://github.com/microsoft/mimalloc/pull/1396)
(custom allocation hooks), [#1428](https://github.com/microsoft/mimalloc/pull/1428)
(array-reallocation tests), and [#1429](https://github.com/microsoft/mimalloc/pull/1429)
(Windows console lifetime fix). Their changes are already incorporated and
covered by the dated upstream review below. All four recently introduced native
functions remain exposed: `mi_thread_id_of`, `mi_heap_set_debug_fill_preserve`,
`mi_theap_delete`, and `mi_theap_quiescent_abandon`.

The prior revision's [CI passed](https://github.com/houseme/rustfs-mimalloc/actions/runs/38897811238).
The new commit's CI result is checked separately after push. Rust 1.95.0 is an
explicit repository compatibility job, not a Cargo MSRV declaration; local
validation in this pass uses stable Rust 1.99.1.

### ABI verification improvement

The existing inventory passes for **130 Rust function names and 45 option IDs**,
but names and option values alone cannot detect signature/layout drift.
`cargo xtask check-abi` now compiles C projections of the Rust
bindings against the pinned public headers, using strict compiler diagnostics:

- All **121 extern functions** have compatible parameter and return types in
  the supported C-compatible subset. The nine inline Rust helper functions
  remain covered by source review and runtime tests, not this C probe.
- All **nine callback aliases** are projected and checked against their C
  typedefs. The deferred-free heartbeat's C `unsigned long long` spelling is
  handled explicitly, with width/alignment checks against the fixed-width type.
- The heap-area, profiler sample-data and profiler callback-table projections
  match C size, alignment and every field offset for the host compiler.
- Unsupported aliases/calling conventions and unparsed declarations fail
  rather than being silently skipped.

`cargo xtask test-abi` passes five controls: matching bindings
compile; a wrong return type, changed callback constness, reordered callback
fields and a changed size alias are rejected. The C compilation uses temporary
files and syntax checking only. CI runs both scripts; production allocator
code and hot paths gain no checks or branches.

This is a deliberately scoped C projection checker, not a Rust parser or proof
of every target ABI. It relies on the bindings' supported `repr(C)`/extern-C
forms and standard platform C aliases. It does not link symbols, validate inline
Rust helpers or allocator safety, exercise custom C compiler flags, or replace
actual Rust/C runtime integration. Local execution checks the macOS arm64 host;
CI also checks the Linux host compiler. Windows runtime and compatibility checks
remain in the existing matrix.

### Functional review

| Area | Evidence and conclusion |
| --- | --- |
| Allocator/sys | General aligned `GlobalAlloc` dispatch and cross-thread free behavior are retained. Cached `ThreadHeap` views borrow their heap and remain !Send/!Sync. Raw delete invalidates aliases; abandonment has explicit owner/quiescence requirements. Existing lifecycle, direct-OS-page, zeroing and alignment tests pass. |
| Independent Rust profiler | `SamplingMiMalloc` samples the Rust `GlobalAlloc` boundary, uses one exclusive `Profiler` owner, and returns owned pprof bytes. It is usable with the allocator's `no_profile` feature because it does not register the experimental native profiler. Direct C allocations remain outside this Rust wrapper's coverage. |
| Sampling and reporting | The byte Poisson sampler has one countdown fast path and one RNG draw per sampling hit. Allocation/live estimates share inclusion weights, preserve fractions until aggregation and retain physical addresses for offline symbolization. Statistical population tests pass. |
| Session/concurrency | Stop/restart generation checks, reporter-visible TLS admission, reentry suppression, fair drain budgets, cross-thread free removal and realloc rollback were traced with their tests. Both ignored pressure tests were explicitly executed; no stale worker live allocations were found. |
| Live metadata | Insertions are bounded/preallocated; removals can wait for a shard lock to avoid fabricated live entries. The membership filter is only a negative lookup shortcut; it is not a replacement for metadata removal. Reports copy shards separately, so they do not represent one stop-the-world instant. |
| Symbols/pprof | Frame resolution is shared within a report; mapping identity is revalidated on Linux. Optimized and source-enabled macOS tests preserve physical frames, source metadata when requested, live-object removal and standard profile sample types. Linux native capture is an explicit platform-specific mode. |
| Release boundaries | Dependency requirements live at the workspace root; every member inherits version 0.6.1. Three package archives were verified, including normalized profiling-package tests with matching local allocator/sys dependencies. Registry publication is outside this task. |

No new concrete allocator/profiler runtime defect was established in this pass.
The implemented improvement strengthens ABI maintenance coverage. Source-level
performance opportunities below need measurement before changing defaults.

### Performance diagnostics and priorities

The supplied benchmark-report controls passed. A one-second-per-scenario run
used portable capture, 64 B–64 KiB allocations and a shared macOS arm64 host.
The quality gate was enabled; throughput thresholds were diagnostic only.

| Scenario | Drained records | Record drop rate | Pending records | Periodic reports | Max report time | Sampled allocation p99 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Steady allocation, 1 MiB interval | 81,051 | 0.006169% | 0 | 17 | 975 us | 6,083 ns |
| Steady live heap, 1 MiB interval | 80,251 | 0.024916% | 0 | 17 | 1,049 us | 6,125 ns |

Both steady scenarios pass the record-quality gate, with zero live drops. The
allocation scenario still triggers the configured overhead warning; passing a
quality check does not mean that a 5% runtime-overhead target was met. The small
512-event post-workload recorder scenarios drop roughly 99% of allocation
records and are correctly marked LOSSY/QUALITY_WARN. Their apparent low cost
must not be used as sustainable profiling overhead evidence.

These are short diagnostics, not isolated A/B performance conclusions. There
is no runtime implementation change to compare in this pass, and the Linux-only
ABBA driver requires two isolated CPUs unavailable on this host. Its resource
gate was not bypassed. No speedup or production overhead percentage is claimed.
Raw output and the v4 history are in `target/review-061-quality/`; reproduce with
`MIMALLOC_BENCH_DURATION_MS=1000 MIMALLOC_BENCH_ENFORCE_QUALITY=1
bash scripts/mimalloc_benchmark_report.sh` and a fresh output directory.

Prioritized next work:

1. **Sampling cost under realistic traffic.** The steady diagnostics capture
   around 80,000 events/second. Compare sample intervals and stack depths under
   application accuracy/p99 budgets; on Linux GNU, compare Portable and Native
   with isolated same-binary controls and loss/drift gates. Keep the portable
   default until cross-platform evidence supports another policy.
2. **Live metadata budget.** The default 16,384-entry configuration reports
   15,826,944 bytes (about 15.1 MiB) of live-table payload, excluding hash-control
   bytes and headers. Entries retain fixed-depth stack keys, so metadata can be
   substantial even with few current live samples. Tune `max_live_samples` with
   drop counters first; investigate bounded stack interning or compact storage
   only with lifecycle/collision/concurrency and memory evidence.
3. **Reporting contention and phase costs.** Portable unwinding, reporter ring
   locks, live shard removal and loader/file metadata work are distinct costs.
   `last_pprof_encode_elapsed_micros` excludes aggregation and stack resolution.
   Measure whole-report latency and lock hold times before caching mappings or
   moving buffer allocations; retain fresh image identity and visible idle-thread
   records. The global recorder budget also excludes per-worker fixed TLS rings.
4. **Native allocator workload fit.** Continue Linux burst/idle, cross-thread
   producer-consumer, THP and cache-sensitive 64 KiB payload experiments with
   throughput, p95/p99, peak/idle RSS, page faults and reclaim costs. Native
   context abandonment is an opt-in tool, not a default memory-release policy.

### Validation

Local stable Rust 1.99.1 / macOS arm64 evidence:

- Default workspace tests pass: 42 allocator tests, 68 profiler unit tests,
  11 profiler behavior tests, optimized profile checks, missing-allocator
  rejection, standalone sys/startup tests, Windows source checks and doctests.
- `secure,debug`, `no_profile`, `secure,debug,no_profile` and all-feature tests
  pass. Both normally ignored profiler pressure tests pass when explicitly run.
- Optimized profile tests pass in ordinary release and source-enabled release
  (`CARGO_PROFILE_RELEASE_DEBUG=1`, no strip, source assertions enabled).
- Formatting, all-target checking, all-target/all-feature Clippy with warnings
  denied, rustdoc with warnings denied, source/API inventory, ABI projection and
  negative controls pass.
- Sys and allocator package builds pass. The normalized profiling archive passes
  all-feature tests and optimized profile validation using matching local path
  patches; this does not claim that 0.6.1 registry dependencies were published.
- All three metadata versions and internal requirements match 0.6.1. The single
  shared changelog is validated; the existing release workflow and tag behavior
  are unchanged.

### Historical reviews

Earlier results below belong to their original pins and package structures.
The former two-crate/native-profiler notes do not describe the independent Rust
profiling crate's capabilities or this pass's validation counts.

### Upstream and wrapper review — 2026-10-16

#### Result and scope

Both crates remain **0.6.0** with no declared Cargo MSRV. `git pull --ff-only`
was current and the starting workspace was clean. The cumulative changelog is
one `0.6.0` section dated 2026-10-16; there is no separate Unreleased section.
This delivery commits and pushes code only, without a tag or package publication.
The previous update's [full CI passed](https://github.com/houseme/rustfs-mimalloc/actions/runs/38589448844),
including Windows static CRT and clang-cl coverage.

The source advances from
[`4e64fce6`](https://github.com/microsoft/mimalloc/commit/4e64fce6248cb7247f66d900ee35c1b9e8ecc465)
to [`6f45cc52`](https://github.com/microsoft/mimalloc/commit/6f45cc52f01413f2d86fe3c7c3ed6c6a86bdd13a),
**31 commits** later. The latter was committed October 15 UTC / October 16 in
Asia/Shanghai. It is a fixed `dev3` development snapshot after the v3.5.4 interim
tag. The C version remains **30504**; the latest published upstream release is
still [v3.5.3](https://github.com/microsoft/mimalloc/releases/tag/v3.5.3).

#### Merged PRs and direct development

The live merged-PR search since October 14 returned three PRs. Closed proposals
were inspected separately; a direct incorporation is not reported as a merge.

| Item | Verified status and relevance |
| --- | --- |
| [#1396](https://github.com/microsoft/mimalloc/pull/1396) | Merged into dev3 October 14 UTC as `7e2e23fb`. Adds application-defined allocation/free hooks under `MI_TRACK_CUSTOM`. A runnable Rust example now verifies requested size, usable size and matching free metadata. |
| [#1428](https://github.com/microsoft/mimalloc/pull/1428) | Merged into dev3 October 14 UTC as `95572b93`. Tests array-reallocation growth, zero count and overflow preservation; also corrects the C++ test include. These are upstream test additions, not a new reallocation API. |
| [#1429](https://github.com/microsoft/mimalloc/pull/1429) | Merged into dev October 14 UTC. The equivalent dev3 fix is `097bde14`: diagnostics no longer attach GUI/detached processes to the parent console; the missing-stderr fallback uses `OutputDebugStringA`. |
| [#1408](https://github.com/microsoft/mimalloc/pull/1408) | Closed without GitHub merge status. Direct dev3 commits `5a9a79a4` and `a7875866` incorporate/refine natural-alignment size-class improvements. Unpadded zero-offset requests can avoid excess backing allocation. |
| [#1339](https://github.com/microsoft/mimalloc/pull/1339) | Closed without GitHub merge status. Direct commits `cf9c4e2b` and `a0c58a2f` add cache offsets and move 64 KiB blocks to large pages. This targets cache-set conflicts; the author's measurements are not measurements of this crate or host. |
| Windows RNG | `0c23e36d` and `80d7962f` adjust legacy loading and use documented ProcessPrng on Windows 8+, with RtlGenRandom fallback; UWP/Xbox keeps linked BCryptGenRandom. Existing CRT compatibility remains guarded by source-drift tests and CI. |
| Heap lifecycle / walking | Fix direct-OS-page deletion/destruction and make owned OS pages visible during heap walking. Track OS page count to skip unnecessary scans. Rust integration now forces direct OS allocation and checks live-block preservation on heap deletion. |
| Quiescent fork cleanup | Registers an atfork child handler to abandon pages belonging to vanished threads. Other threads must already be quiescent outside mimalloc. This is not unrestricted allocator use after arbitrary multithreaded Rust forks. |
| Inline linkage | `cee18e1c` fixes the upstream static-in-inline diagnostic seen at the prior pin. The new Cargo C build no longer emits those arena warnings. |

#### Public API delta and exposure

`mimalloc.h` adds exactly four public functions. `mimalloc-profile.h` and
`mimalloc-stats.h` are unchanged. Option IDs, the profiler callback table, heap
area layout and the numeric C source version are unchanged.

| New upstream API | Rust exposure and contract |
| --- | --- |
| `mi_thread_id_of` | Raw FFI and unsafe `MiMalloc::thread_id_of`. Accepts null or a live allocation; returns zero for null/abandoned/detached pages. The value is a page-owner snapshot, not a Rust `ThreadId`, synchronization primitive or proof that local-only freeing is valid. |
| `mi_heap_set_debug_fill_preserve` | Raw FFI and safe `Heap::set_debug_fill_preserve`. The setting is atomic and clamped to 1 MiB. Debug fills skip the prefix, but zero allocation, padding checks and free-list writes still apply. This does not extend object lifetime or permit freed-object reads. |
| `mi_theap_delete` | Raw unsafe FFI only. Owner-thread deletion abandons pages and preserves live allocations/the parent heap. Every cached context alias must be treated as invalid; reacquire through the heap. The upstream main-context special case retains its backing context. A method consuming one borrowed view would not invalidate other borrowed views, so no wrapper deletion method is added. |
| `mi_theap_quiescent_abandon` | Raw FFI and unsafe `ThreadHeap::quiescent_abandon` for the calling thread's view. Live blocks and context remain usable. Foreign-thread cleanup is raw-only and requires an owner quiescent outside mimalloc, a live parent heap and no concurrent heap/context deletion. It need not return memory immediately to the OS. |

The declarations and implementations were read together. In particular,
`src/heap/theap.c:513` temporarily clears `theap->tld` while abandoning pages;
its locks do not make concurrent owner allocation safe. The wrapper keeps
`ThreadHeap` lifetime, !Send and !Sync properties and documents the remaining
unsafe conditions. `src/heap/heap.c:31` stores the debug setting atomically,
which supports the safe setter on a borrowed live heap.

`cargo xtask check-api --json target/upstream-api-audit-20261016.json`
passes for **130 Rust function names and 45 option IDs**. All four newly declared
C APIs have bindings. The inventory still records 98 header-declared functions
outside the binding scope; name parity alone does not verify C ABI or linkage.
Structured statistics, legacy aliases, subprocess migration and experimental
arena persistence remain outside the wrapper scope. Actual calls verify the
new functions' linkage and behavior.

#### Custom tracking support

`rustfs-mimalloc/examples/custom_tracking.rs` supplies the exact two C symbols
required by upstream's internal tracking header. Enable them explicitly with:

```sh
CFLAGS=-DMI_TRACK_CUSTOM cargo run --release -p rustfs-mimalloc --example custom_tracking
```

The example was run in release/default mode and in debug with
`secure,debug,no_profile`. Both observed the allocation/free metadata and fail
if tracking is inactive. Hooks use atomics only, including during allocator
startup. Custom tracking requires no new Cargo feature or default hot-path
registration/dispatch. Applications must supply both hook symbols in every
final binary built with this C flag.

These hooks can run concurrently and must not allocate, panic or unwind.
Aligned requests can report the backing block instead of the adjusted user
pointer, and heap destruction does not emit one free hook per block
(`MI_TRACK_HEAP_DESTROY=0`). A hook event stream alone is not a complete leak
or Rust-object lifetime model. CI now runs the example on Linux/macOS/Windows
in both supported configurations.

#### Functional review and remaining optimization work

No new wrapper memory-safety defect was established in the reviewed global
allocator, owned/borrowed heaps or cached contexts. The main boundary risks in
this update are lifecycle aliases, quiescence and misleading owner-ID checks;
the APIs retain explicit unsafe contracts and regression coverage.

| Priority | Finding / next action |
| --- | --- |
| P1, covered | Raw context deletion invalidates aliases (`rustfs-mimalloc-sys/src/lib.rs:467`). Keep it out of the borrowed wrapper. The integration test makes it the default context, deletes it, checks default reset/live-block survival, and reacquires a replacement. |
| P1, covered | Foreign abandonment needs more than a lock (`src/heap/theap.c:513`). The regression uses a release/acquire handshake and an atomics-only owner wait, checks owner ID becomes zero, then resumes allocation with the same context. |
| P2, covered | Direct OS pages were missed by upstream heap lifecycle paths. A serial integration test temporarily disables arena allocation, verifies heap-delete survival and runs heap-destroy without reusing dead pointers. It restores the process-global option before later tests. |
| P1, known upstream concern | The static empty context still has `profile_disabled=true`; initialization copies it without clearing the flag. This pass verifies main-heap samples, not reliable worker/dedicated-heap profiling. Reproduce and repair worker activation before using pprof for multi-thread attribution; no new worker-profiling performance claim is made. |
| P2, measurement priority | Measure 64 KiB/cache-sensitive payload traversal after the cache-offset change, with working sets crossing cache levels. The included microbenchmarks measure allocation/free overhead and do not establish application cache benefits. |
| P2, measurement priority | Compare burst/idle producer-consumer workloads under different page-retention, purge and Linux THP policies using p95/p99, peak/idle RSS, faults and OS calls. Context abandonment is now an explicit tool for idle workers; measure its latency/reclaim costs before automatic use. |
| P2, API maintenance | Header name/option parity is useful but does not validate callback signatures or layout. Keep exercised ABI/link tests, and add targeted C/Rust layout/signature probes when structured ABI surfaces are introduced. |

The global allocator's Rust dispatch, alignment guarantees, general free path,
feature defaults, retention/purge policy and CPU architecture baseline are
unchanged. Imported upstream C behavior, including cache offsets, does change.

#### Performance experiment and rejected attribution

Frozen release executables compare the old and new pins with the same Rust
1.99.1 compiler, lockfile and default features. A1/B1/B2/A2 run in fresh processes,
50 samples, 1 second warm-up and 2 seconds measurement per case, with
`RAYON_NUM_THREADS=1`. No other task-owned build or benchmark ran concurrently.
The shared macOS arm64 host was not resource-isolated.

| Case | A1 | B1 | B2 | A2 | Unit | A / B drift | Decision |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `alloc_dealloc/mimalloc/64` | 15.870 | 8.450 | 7.628 | 8.145 | ns | 48.68% / 9.72% | Rejected |
| `alloc_dealloc/mimalloc/4096` | 38.003 | 20.842 | 29.292 | 28.336 | ns | 25.44% / 40.54% | Rejected |
| `alloc_dealloc/mimalloc/65536` | 33.660 | 24.946 | 44.310 | 43.782 | ns | 30.07% / 77.62% | Rejected |
| `aligned_alloc/mimalloc/256` | 24.794 | 7.686 | 10.438 | 19.953 | ns | 19.52% / 35.81% | Rejected |
| `aligned_alloc/mimalloc/4096` | 27.095 | 27.955 | 37.862 | 31.720 | ns | 17.07% / 35.44% | Rejected |
| `cross_thread_free_batch/mimalloc/4096` | 33.640 | 44.399 | 64.428 | 41.085 | us / 256 blocks | 22.13% / 45.11% | Rejected |

**All six comparisons fail the 5% repeatability gate.** Every improvement field
is null. The failures are retained; this round makes no throughput improvement
or regression attribution and does not rerun measurements to select a favorable
result. Source-level reduction of excess aligned backing allocation and cache
index changes are included; their workload benefit still needs controlled
measurement. Previous dated measurements below remain historical.

Raw intervals, logs, frozen-build provenance and decisions are under
`target/upstream-abba-20261016/`. Reproduce by freezing the `alloc` release
benchmark executable at each exact pin, then running identical filters in
A/B/B/A order with the parameters above and a 5% gate on both A1/A2 and B1/B2.
Do not compare timings collected while rebuilding or from different build modes.

#### Validation

On stable Rust 1.99.1 / macOS arm64:

- Default, `secure,debug`, `no_profile`, `secure,debug,no_profile` and all-feature
  tests passed: 42 wrapper tests, 6 doctests, 4 Windows source-compatibility tests,
  standalone startup and upstream API executables.
- Added lifecycle checks exercise owner IDs, cached context reuse after abandon,
  owner-thread delete/default reset, foreign-thread cleanup with explicit
  quiescence, and heap deletion/destruction with direct OS pages. Zero allocation
  remains zero with debug-preserve values 0, 16 and `usize::MAX`.
- All-target check, formatting, all-feature/all-target Clippy with warnings denied,
  rustdoc with warnings denied, both offline package build verifications and
  source parity passed. Wrapper packaging uses the temporary unpublished-sys
  path patch. Both packages still resolve to 0.6.0.
- Custom tracking example passed both runtime configurations with actual hooks
  active, in a separate target directory.
- Upstream CMake Debug/C tests `test-api`, `test-api-fill`, `test-arena`,
  `test-bitmap` and `test-fork` passed **5/5**. The fill test exercises prefix
  preservation directly; the fork test uses explicitly quiesced worker threads.
  These tests are added to Linux/macOS CI.

The prior commit's CI is confirmed green. The new commit's CI result is reported
separately after push; local checks do not establish Windows, Linux, musl or
older-toolchain execution at the new pin. No release/tag workflow is requested.

#### Historical reviews

The following sections retain earlier pins, results and limitations at their
original dates; they are not current validation or performance conclusions.

#### Upstream and wrapper review — 2026-10-14

##### Result and provenance

The workspace stays at **0.6.0**. The former Unreleased changelog is consolidated
under `0.6.0` dated 2026-10-14. This delivery commits and pushes code only; it
creates no release tag and publishes no package. `git pull --ff-only` reported
that the main repository was current. Existing `cc`/lockfile dependency updates
were retained and validated with Rust 1.99.1 stable. Cargo still declares no MSRV.

The source advances from
[`a28efddd`](https://github.com/microsoft/mimalloc/commit/a28efddd3658084937d285858772481f676c4045)
to [`4e64fce6`](https://github.com/microsoft/mimalloc/commit/4e64fce6248cb7247f66d900ee35c1b9e8ecc465),
34 upstream commits later. The new commit was recorded on October 14 UTC.
This is a fixed `dev3` development snapshot after the v3.5.4 interim tag;
`MI_MALLOC_VERSION` remains **30504**. The latest published upstream release
remains [v3.5.3](https://github.com/microsoft/mimalloc/releases/tag/v3.5.3),
and `main3` still points to its release merge at the time of this review.

##### Upstream changes and merged PR audit

| Item | Verified effect and disposition |
| --- | --- |
| [dc0bfd76](https://github.com/microsoft/mimalloc/commit/dc0bfd763b561f00ea715658b2ef60fea00c66c4) | Restore the conservative chunk-map bit after temporarily claiming bitmap bits, including failed claims. This prevents available ranges from disappearing from later searches under contention. Newly included. |
| [0e853a07](https://github.com/microsoft/mimalloc/commit/0e853a07c2c0b36bb0a3d344e59279eccf4c983d) | Republish the failing chunk during a multi-chunk huge-allocation rollback, as well as previously claimed chunks. Newly included. |
| [4e64fce6](https://github.com/microsoft/mimalloc/commit/4e64fce6248cb7247f66d900ee35c1b9e8ecc465) | Restrict the AVX2 bitmap path to 64-bit. Our build does not force AVX2 or an upgraded CPU baseline. Newly included. |
| Internal source reorganization | Allocation, arena, heap and utility code now occupy separate directories. Cargo still builds upstream's single `src/static.c`; Windows compatibility generation now reads/includes `heap/theap.c`. Newly included. |
| Immediate arena purge threshold | The default increases from 4 MiB to 32 MiB. This may reduce OS purge calls while retaining more memory; application throughput and RSS require measurement. Newly included. |
| [#1412](https://github.com/microsoft/mimalloc/pull/1412) | Merged October 5 UTC; adds the stats-merge threshold control. Already included in the old pin and already bound. |
| [#1420](https://github.com/microsoft/mimalloc/pull/1420) | Merged October 3 UTC; invalidates stale cached thread heaps on heap destruction and collects pending remote frees before resetting page usage. Already included; regression tests remain enabled. |
| [#1419](https://github.com/microsoft/mimalloc/pull/1419) | Merged October 3 UTC; clang C builds targeting MSVC use C11 atomics. Already included; Windows clang-cl CI remains enabled. |
| [#1416](https://github.com/microsoft/mimalloc/pull/1416), [#1418](https://github.com/microsoft/mimalloc/pull/1418) | Merged October 3 UTC into dev and carried into dev3; default-build usable-size linkage and self-contained bitmap headers. Already included. |

The latest merged-PR list was read independently of the commit history. There
are no newly merged PRs after the old pin among the recent upstream results;
the 34 added commits are development/refactor changes, not new release PRs.

##### Public API audit and implementation

`mimalloc.h` and `mimalloc-stats.h` are unchanged between the two pins.
`mimalloc-profile.h` changes only formatting and a documentation link.
There are **no newly added public C functions, option IDs or profiler ABI fields**
in this interval. The existing ABI's `on_snapshot` and mutable heap arguments
remain correctly represented.

The audit found useful existing allocation capabilities missing from Rust:

| Rust surface added | Behavior and contract |
| --- | --- |
| `MiMalloc::expand` | Reuse usable capacity without moving or copying. Null/failure preserves the original allocation. Padding-enabled builds reject expansion; added bytes are not initialized. |
| `MiMalloc::rezalloc`, `rezalloc_aligned` | Preserve initialized content and zero growth for originally zero-initialized allocations. Aligned variants retain the original power-of-two alignment. |
| `Heap::calloc`, `rezalloc`, `rezalloc_aligned`, `recalloc` | Checked array multiplication and zero-initialized growth. Failure, including overflow, leaves the original block valid. |
| `ThreadHeap::calloc`, `malloc_csize`, `zalloc_csize`, `realloc`, `rezalloc` | Extend existing cached worker contexts without repeated TLS lookup. Borrowed parent lifetime and thread affinity are retained; allocation methods remain unsafe. |
| 13 raw C bindings | `mi_expand`, `mi_rezalloc`, `mi_recalloc`, `mi_rezalloc_aligned`, `mi_heap_mallocn`, `mi_heap_malloc_small`, `mi_heap_zalloc_small`, `mi_heap_reallocn`, `mi_heap_rezalloc`, `mi_heap_recalloc`, `mi_heap_calloc_aligned`, `mi_heap_rezalloc_aligned`, `mi_heap_recalloc_aligned`. |

`cargo xtask check-api --json target/upstream-api-audit.json`
checks **126 Rust function names and 45 numeric option IDs** against the pinned
public headers. CI runs it on every change. The JSON inventory also lists
98 C exports outside the current binding scope. This checks source parity;
it does not independently prove C signatures, struct layout or linkability.
New allocation signatures were reviewed against the C declarations, and actual
calls exercise linkage, alignment, content preservation, zero growth and overflow.

Legacy libc/C++ compatibility aliases, subprocess migration/destruction,
experimental arena persistence/callback-managed memory and structured statistics
are still outside the wrapper scope. Thread-local aligned reallocation helpers
are **static internal C functions**, so they are not declared as exported FFI.
The changing `mi_stats_t` layout remains unmirrored; JSON/text diagnostics avoid
that extra ABI dependency. There is no new safe profiler owner while sampled
allocations and callbacks can outlive registration.

##### Review findings and optimization priorities

| Priority | Evidence and disposition |
| --- | --- |
| P1, fixed | Upstream removed `src/theap.c` and changed the static aggregator include. The prior Windows static-CRT generator would fail reading/patching it. Generator paths and source-drift tests now follow `heap/theap.c`; both CRT-mode source checks pass locally. Actual Windows startup is covered by CI. |
| P2, fixed | Sys constant-size free docs permitted over-aligned small blocks without naming their restriction. Heap alignment/reallocation and managed-arena contracts also omitted obligations. Documentation now states aligned-free routing, exclusive ownership, failure semantics, accurate flags and OS-region lifetime. |
| P2, improved | Manually copied FFI/option values had no automated full name/option inventory. The new header parity gate detects renamed/removed binding names and numeric option drift. Runtime tests still provide independent behavior evidence. |
| P1, open upstream | `_mi_theap_empty.profile_disabled` remains true and `_mi_theap_init` copies that template without clearing the flag. Dedicated-heap and worker sampling remains unreliable. Keep profiling experimental; first repair activation and prove worker sample coverage before using pprof to guide concurrency optimizations. |
| P2, next measurement | Linux producer/consumer and burst/idle workloads should compare purge thresholds, retention and THP using throughput, p95/p99, peak/idle RSS and page faults. The new 32 MiB purge threshold makes this more relevant. No Linux policy tuning is inferred from macOS allocator microbenchmarks. |
| P2, next measurement | Benchmark naturally aligned allocation routes against the current always-aligned `GlobalAlloc` route, and add cross-thread/large-alignment/realloc cases before changing dispatch. Never replace general frees with local-only frees: same-thread allocation does not prove current page ownership. |
| P3, caller optimization | Reuse `ThreadHeap` for workers alternating heaps; use constant-size helpers where the size is known, and try `expand` where capacity reuse avoids copying. Keep explicit opt-ins and validate application payload work; short single-heap loops need not benefit. |

No new safe-code memory defect was established in the reviewed global allocator
or heap ownership implementation. Raw-pointer operations remain subject to their
unsafe contracts. Windows, Linux, musl and 32-bit runtime behavior is not proven
by macOS host tests.

##### Performance evidence

Two release benchmark executables were frozen before measurement. A uses the
old upstream pin; B uses the new pin, the same stable compiler, lockfile,
default features and unchanged `GlobalAlloc` implementation. A1/B1/B2/A2 each
run in a fresh process with 50 samples, 1 second warm-up and 2 seconds measurement
per case. Statistical analysis uses one Rayon thread. No other build or benchmark
was run during these measurements. Both baseline and candidate repeatability
must remain within 5%; the macOS arm64 host is shared, not resource-isolated.

| Workload | A1 | B1 | B2 | A2 | A / B drift | Exploratory result |
| --- | --- | --- | --- | --- | --- | --- |
| 64 B alloc/free | 3.593 ns | 3.495 ns | 3.498 ns | 3.577 ns | 0.43% / 0.07% | 2.46% lower mean time |
| 4 KiB alloc/free | 8.473 ns | 7.939 ns | 8.310 ns | 8.567 ns | 1.11% / 4.68% | 4.65% lower mean time |
| 64 KiB alloc/free | 11.229 ns | 10.986 ns | 10.872 ns | 11.395 ns | 1.48% / 1.04% | 3.39% lower mean time |
| 4 KiB remote-free batch, 256 blocks | 13.034 us | 12.407 us | 12.103 us | 11.846 us | 9.11% / 2.45% | Baseline drift failed; no attribution |
| Two alternating heaps, cached, 64 B | 5.125 ns | 4.897 ns | 5.111 ns | 5.070 ns | 1.08% / 4.36% | 1.84% lower mean time |
| Two alternating heaps, lookup, 64 B | 14.078 ns | 14.557 ns | 14.458 ns | 14.401 ns | 2.29% / 0.68% | 1.88% higher mean time |

These small point-estimate differences are diagnostic, not a statistically
established release-wide speedup. The inconsistent cross-thread case is retained
with a null improvement; it was not rerun to select a favorable result. No RSS,
tail-latency, full-buffer or production workload benefit is claimed. The added
allocation APIs were not invoked by these existing benchmark loops, so this
experiment does not measure their individual benefit.

Raw logs, intervals, frozen-build provenance and the drift decisions remain in
`target/upstream-abba/{A1,B1,B2,A2}.log` and `target/upstream-abba/results.json`.
To repeat, build `cargo bench -p rustfs-mimalloc --bench alloc --no-run --locked`
at each pin, copy the emitted executable before switching pins, then run the
frozen executables in A/B/B/A order with `RAYON_NUM_THREADS=1`, `--sample-size 50`,
`--warm-up-time 1`, `--measurement-time 2`, `--noplot` and identical exact case
filters. Time reduction is `1 - (B1 + B2) / (A1 + A2)` only when both drift gates
pass. The benchmark directory is ignored and is not included in the package.

##### Validation

On stable Rust 1.99.1 / macOS arm64:

- Baseline tests passed before editing. After synchronization, default,
  `secure,debug`, `no_profile`, `secure,debug,no_profile` and all-feature tests
  passed: 40 wrapper unit tests, 6 doctests, 4 Windows source-compatibility tests,
  standalone startup and upstream API integration executables.
- Existing heap-destruction checks observed and validated 32 address replacements
  in each tested configuration. Main-heap profiler callbacks, pprof snapshots,
  disabled automatic profiling, malloc override and THP defaults remain covered.
- Formatting, all-target checking, all-feature Clippy with warnings denied,
  documentation with warnings denied, API parity and diff whitespace checks passed.
- Both 0.6.0 crates passed offline package build verification; wrapper verification
  used the temporary local sys dependency patch required before publication.
- Upstream CMake debug/C builds passed `test-api`, `test-arena`, and `test-bitmap`
  (3/3). These exercise the refactored arena/bitmap implementation independently
  of the Rust wrappers. The CMake build uses separate translation units; Cargo
  uses upstream's static aggregator.
- The Cargo C compiler emits two upstream `-Wstatic-in-inline` diagnostics in
  `arena.c`. Both builds and tests pass; upstream CMake explicitly suppresses
  this warning. No vendored source or CPU baseline was changed to hide it.

Cross-platform CI is triggered by the code push. Local success does not establish
Windows runtime startup, Linux/musl execution or older-toolchain compatibility;
those results must be read from the matching CI run. No tag or publication is
part of this delivery.

##### Historical reviews

The following sections retain prior evidence at their original pins and dates.
Their measurements and validation counts are historical, not current results.

##### Upstream and wrapper review — 2026-10-04

###### Current result

The crate version remains **0.6.0**, as requested. The three existing
`rust-version` removals are included; both workspace packages report no Cargo
Rust-version requirement. The compatibility CI job still tests Rust 1.96.0.
`git pull --ff-only` was up to date. The previous 0.6.0 commit's full CI run
[passed](https://github.com/houseme/rustfs-mimalloc/actions/runs/37008507453).

The submodule advances from v3.5.4 interim (`f8401bef`) to the fixed
[dev3 commit 8bd60cf0b8d0ff9086be5519b18d9843bf2ceeff](https://github.com/microsoft/mimalloc/commit/8bd60cf0b8d0ff9086be5519b18d9843bf2ceeff),
13 commits later. This is a fixed development commit, not a newly released
mimalloc version. `MI_MALLOC_VERSION` remains 30504. The latest full GitHub
Release and main3 still reference v3.5.3 at review time.

###### Profiling-free build follow-up

Added the opt-in `no_profile` feature, keeping default behavior unchanged. It
sets `MI_PROFILE=0` while retaining allocation alignment, zeroing, statistics,
error/output/deferred-free callbacks, and secure/debug checks. Guarded debug
allocations may still use sampling. `MiMalloc::profiling_enabled()` reads the
sys crate's `MI_PROFILE_ENABLED`, so it reports the linked mode even when another
dependency enables the sys feature through Cargo feature unification.

Raw profiler control/snapshot symbols remain available. Allocation/free hooks
produce no samples in this mode; explicitly invoked snapshot callbacks still
execute. Automatic `MIMALLOC_PROFILE` startup is disabled and tested in a child
process. Applications requiring profiling must leave `no_profile` off.

The initial `-DMI_PROFILE=0` probe failed to compile: the pinned upstream stub
for `mi_pprof_profiler_snapshot` takes `mi_profiler_t*`, while its forward
declaration takes `mi_pprof_profiler_t*`. The feature sets
`MI_PROFILE_USE_BUILTIN=1` to retain the compatible implementation; `MI_PROFILE=0`
still disables allocation sampling and automatic startup. No vendored source
was modified. Tests exercise both sampling modes instead of simply skipping
profiler coverage under the new feature.

`cargo xtask bench-profile-abba --offline --output target/profile-abba-run1`
builds and freezes two release executables before A1/B1/B2/A2 measurement. It
uses 50 samples, 3 seconds warm-up, 5 seconds measurement, one statistical
analysis thread and 5% baseline/candidate drift limits. Raw logs remain in
`target/perf-profile-off/feature-abba`; the failed compile and exploratory screen
preceded this formal feature-based run and are not used as speedup evidence.

A = default; B = no_profile. Point estimates on the macOS aarch64 host:

| Workload | A1 | B1 | B2 | A2 | Baseline / candidate drift | Result |
| --- | --- | --- | --- | --- | --- | --- |
| 64-byte alloc/free | 3.5717 ns | 3.6817 ns | 3.6911 ns | 3.5047 ns | 1.88% / 0.26% | 4.2% slower |
| 4 KiB alloc/free | 8.1380 ns | 7.7050 ns | 9.1241 ns | 8.3321 ns | 2.39% / 18.42% | Invalid comparison; no speedup claim |
| 64 KiB alloc/free | 10.852 ns | 9.4248 ns | 9.7034 ns | 11.175 ns | 2.98% / 2.96% | 13.2% lower time |
| 4 KiB cross-thread batch (256 blocks) | 15.368 us | 15.003 us | 15.077 us | 15.536 us | 1.09% / 0.49% | Point estimate 2.7% lower, overlapping intervals; no clear win established |

The single-thread cases do not touch the allocation payload; the cross-thread
case touches only its first byte. This is allocator-overhead evidence rather
than application or full-buffer processing throughput.

This is a build-mode tradeoff, not a universal speedup. The driver exits with a
failed gate for the inconsistent 4 KiB case and records its improvement as null;
that failure is retained. No default build or memory-retention policy changed.
Workloads dominated by tiny allocations should keep the default unless their
own measurements favor the new mode. Larger-allocation users may evaluate it
when profiling is unnecessary. Linux/Windows application throughput and RSS
have not been measured in this experiment.

Validation includes zero allocation callbacks with no_profile, retained explicit
snapshot callbacks, empty allocation snapshots, ignored environment startup,
statistics and secure/debug mode reporting, and direct sys-feature unification.
The existing cross-thread, heap destruction, alignment, zeroing and ThreadHeap
lifetime checks also run in the new mode. CI and release gates now cover the
feature, including secure/debug combinations and clang-cl/musl builds. Local
default, no_profile, secure/debug/no_profile, all-feature and release/no_profile
runs passed (36 unit tests, 6 doctests and the sys integration executable).
Clippy, all-feature rustdoc and both no_profile package builds also passed;
wrapper packaging used a temporary local registry patch for the sys crate.

###### Performance implementation follow-up

Added `Heap::thread_local()` and the borrowed `ThreadHeap` view. It caches the
upstream per-thread heap context, eliminating repeated TLS/cache lookups when
one worker alternates between heaps. The view occupies one pointer plus a
zero-sized lifetime marker, is neither Send nor Sync, and cannot outlive its
parent heap. Its allocation methods remain unsafe and preserve upstream
alignment/zeroing/OOM contracts. Allocations can be freed on another thread;
the view itself must not be used during thread-local destruction or after
mimalloc thread finalization.

The accepted experiment uses the public Rust APIs, two alternating heaps, and
two aligned allocation/free pairs per measured iteration. Build: release,
default features, the fixed upstream pin above. Each round runs in a fresh
process with 50 samples, 3 seconds warm-up and 5 seconds measurement per size.
Criterion statistical resampling uses one Rayon thread, outside the measured
loop. This avoids its default parallel analysis heating all cores between
neighboring measurements. The host is shared, so the driver requires both
baseline and candidate repeatability within 5%.

| Size | A1: Heap (ns) | B1: ThreadHeap (ns) | B2: ThreadHeap (ns) | A2: Heap (ns) | A drift | B drift | Time reduction |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 64 bytes | 13.512 | 4.7772 | 4.8020 | 13.716 | 1.51% | 0.52% | 64.8% |
| 4096 bytes | 25.249 | 16.302 | 16.112 | 26.100 | 3.37% | 1.17% | 36.9% |

Time reduction compares the mean of B1/B2 with the mean of A1/A2. These are
microbenchmark estimates for two alloc/free pairs, not production throughput
or the previous producer/consumer workload. Single-heap tests did not show a
stable advantage; callers should cache views where multiple heaps are active.
The default `GlobalAlloc` remains unchanged.

Reproduce with `cargo xtask bench-heap-abba --offline --output
target/heap-abba-run1` after dependencies are cached. The script writes logs
and JSON, preserves earlier output directories and rejects a speedup conclusion
when either drift gate fails. Raw measurements for this run remain under the
ignored `target/perf-2026-10-04` directory.

The earlier attempts are retained as negative evidence:

- Increasing `MIMALLOC_PAGE_FULL_RETAIN` to 16 reduced observed 4 KiB batch times,
  but baseline drift was 7.5%, outside the 5% gate. No policy change or validated
  speedup follows from that run. Higher retention also needs peak/idle RSS tests.
- The first public-API ABBA run with parallel statistical analysis failed: 64-byte
  baseline drift was 5.74%, and 4 KiB candidate drift was 9.14%. Its speedup
  fields are null. The accepted run above changed the measurement protocol
  explicitly; it did not discard these failures.
- External CPU sampling of the existing 4 KiB cross-thread batch identified
  `mi_page_queue_find_free_ex`, `mi_arenas_try_alloc` and fresh arena/page
  allocation paths. This is consistent with page lifecycle churn, beyond the
  cost of merely passing pointers through channels. It motivates isolated
  Linux RSS/latency experiments rather than a global retention-default change.

Correctness validation covers alternating heap ownership, small and over-aligned
allocation, zeroing, cross-thread freeing, and live allocations after parent
heap deletion. Compile-fail doctests verify parent lifetime, !Send and !Sync;
a runnable doctest checks the intended usage. Default, secure/debug, all-feature
and release validation passed (36 unit tests, 6 doctests, plus the sys integration
executable). Clippy, rustdoc and wrapper package verification also passed. The
version remains 0.6.0.

###### Newly merged upstream changes

| PR | Merge and effect on this crate |
| --- | --- |
| [#1420](https://github.com/microsoft/mimalloc/pull/1420) | Merged into dev3 on October 3 UTC. Clears cached thread-heap ownership during heap teardown, preventing a destroyed heap address reused by a new heap from matching a stale cache. Also collects cross-thread free lists before zeroing a destroyed page's used count. Both changes apply to the exposed heap API. |
| [#1419](https://github.com/microsoft/mimalloc/pull/1419) | Merged into dev3 on October 3 UTC. Clang targeting MSVC in C mode now uses C11 atomics. This corrects ARM64EC ordering and removes unnecessarily strong ARM64 operations. Our cc build compiles C, so the fix applies when clang-cl is selected. A Windows clang-cl job was added; ARM64/ARM64EC runtime performance is not measured locally. |
| [#1416](https://github.com/microsoft/mimalloc/pull/1416) | Merged into dev, then carried into dev3. The existing `mi_malloc_size` and `mi_malloc_usable_size` implementations are no longer conditional on malloc override. Their Rust declarations already existed, but linking a caller failed under the default feature set before this update. |
| [#1418](https://github.com/microsoft/mimalloc/pull/1418) | Merged into dev, then carried into dev3. Makes internal bitmap.h self-contained. No Rust public API change. |

###### API audit

The public headers `mimalloc.h`, `mimalloc-profile.h`, and `mimalloc-stats.h`
are byte-identical to the previous v3.5.4 pin. This round adds **no new upstream
public functions, option values, or ABI fields**. Existing bindings for the two
usable-size functions become usable in default builds after the upstream fix.

The wrapper's sys API additionally exposes three previously omitted, already
existing C functions: `mi_register_error`, `mi_register_output`, and
`mi_register_deferred_free`. They are unsafe process-wide registrations with
explicit concurrency, lifetime and no-unwind contracts. There is no safe global
callback wrapper, since a Rust-side lock cannot synchronize unrelated C calls.

###### Findings and changes

- **P1, fixed by upstream sync:** stale heap caches and pending cross-thread frees
  during heap destruction. The Rust integration executable now exercises these
  paths and reports whether the destroyed heap address was actually reused.
- **P1, fixed by upstream sync:** declared usable-size FFI functions missing from
  the default library. The new regression reproduced undefined symbols on the
  old source and passes with the new pin. Merely compiling the sys crate did not
  test unused extern declarations, so CI now calls both functions explicitly.
- **P1, still open upstream:** v3.5.4's `profile_disabled` initialization defect
  described in the previous review remains unchanged. Dedicated-heap and worker
  sampling remain unreliable. Profiling tests establish main-heap behavior only.
- **P2, coverage improved:** add clang-cl C11 CI coverage and a producer/consumer
  benchmark with explicit System and MiMalloc allocators. Each iteration frees
  a batch on another thread and reuses its pointer buffer. The result includes
  channel handoff and memory-touch costs; it is not isolated free-call latency.
- **Documentation corrected:** Cargo no longer declares an MSRV; release templates
  and READMEs no longer instruct maintainers to restore the removed field.

###### Performance conclusions and next steps

The sync mainly fixes correctness and platform-specific code generation; it does
not justify changing GlobalAlloc to a local-only free or changing global THP,
NUMA or purge defaults. Keep the existing alignment and cross-thread contracts.

Prioritize Linux producer/consumer and burst/idle tests with throughput, p95/p99,
RSS and page-fault measurements. Compare the two fixed upstream commits under
the same compiler and resource conditions before claiming a release speedup.
For ARM64/ARM64EC, validate actual clang-cl code generation and runtime behavior
on the target. Fix upstream profiler activation before relying on its worker
samples for those performance conclusions.

###### Upstream-sync validation and benchmark evidence

On macOS aarch64 / Rust 1.99.0, formatting, all-target checking, default,
`secure,debug`, all-feature and release tests, Clippy with warnings denied and
rustdoc all passed. The 33 wrapper tests and 2 doc-tests are supplemented by
standalone callback, usable-size and heap-destroy checks. Every tested
configuration observed and validated 32 destroyed-heap address replacements;
platforms that do not reuse an address explicitly report that test as
inconclusive. The old source failed to link the new usable-size regression,
providing negative-baseline evidence. Both crates also passed offline package
build verification, with the wrapper using a temporary local registry patch for
the sys crate.

Short Criterion cross-thread batches (256 allocations per iteration, reused
pointer buffer, one warm-up second, one measurement second, 30 samples):

| Object size | System batch time | MiMalloc batch time |
| --- | --- | --- |
| 64 bytes | 6.7423–6.8578 microseconds | 5.3677–5.5008 microseconds |
| 4096 bytes | 8.2873–8.4458 microseconds | 12.057–13.422 microseconds |

These intervals include allocation, first-byte writes, channel synchronization,
consumer reads and cross-thread frees. The 4 KiB mimalloc run had four outliers
among 30 samples. It motivates repeatable workload analysis rather than a
universal speedup claim. This comparison is against System on this host, not
an old-versus-new mimalloc measurement. No default allocator policy was changed.

###### Previous review — 2026-10-02

####### Baseline and upstream provenance

The workspace was clean and `git pull --ff-only` reported it up to date.
The previous submodule was v3.5.3 (`d4881d338125e1cb7c47ba4cfb398d6f7c0c8d45`).
This update pins [v3.5.4](https://github.com/microsoft/mimalloc/tree/v3.5.4),
commit `f8401befa675adb13b98decababd7fdc59572477`, which is 58 commits ahead.
The annotated tag says **interim**, dated September 30. At review time
[`main3` and the latest full GitHub Release](https://github.com/microsoft/mimalloc/releases/tag/v3.5.3)
still reference v3.5.3. The new pin matches `dev3` at review time.

Merged PRs and direct commits were checked separately:

| Upstream item | Verified status and relevance |
| --- | --- |
| [#1407](https://github.com/microsoft/mimalloc/pull/1407) | Merged into main3 September 17; releases v3.5.3, already in the old source tree. |
| [#1399](https://github.com/microsoft/mimalloc/pull/1399) | Merged into dev3 September 15; fixes process initialization with a TLS recursion guard, already included. |
| [#1401](https://github.com/microsoft/mimalloc/pull/1401) | Merged September 14; fixes over-aligned small frees, already included. |
| [#1384](https://github.com/microsoft/mimalloc/pull/1384) | Merged September 12; CMake multi-configuration handling, not this crate's cc build path. |
| [#1404](https://github.com/microsoft/mimalloc/pull/1404) | Closed without GitHub merge status; its exclusive child-arena fix was incorporated directly as d4881d33. Do not call this a merged PR. |
| v3.5.3 → v3.5.4 | Most new work is direct development commits: pprof, local small frees, allocation/free code generation, adaptive full-page retention, and cross-thread reclamation enabled by default. |

####### Public API delta

Comparing `mimalloc.h` and `mimalloc-profile.h` across the tags found exactly
five added C functions; all five now have Rust FFI declarations:

| API | Exposure and constraints |
| --- | --- |
| `mi_free_small_local`, `mi_free_small_local_nonnull` | Raw FFI and unsafe `MiMalloc` wrappers. A small allocation's page must still belong to the calling thread. The nullable Rust wrapper guards null because upstream asserts non-null in debug mode. |
| `mi_profiler_snapshot` | Raw experimental FFI. Callback state must remain alive, no unwinding across C. |
| `mi_pprof_profiler_new`, `mi_pprof_profiler_delete` | Raw experimental FFI. No safe owner wrapper is offered while sampled allocations/callbacks can outlive a handle. |

Also synchronized: `mi_profiler_t.on_snapshot`, its callback alias, mutable heap
arguments for the three existing profiler callbacks, and option values 48–51
(`profile_alloc_interval`, `profile_inuse_interval`, `profile_time_interval`,
`profile_sample_rate`). The byte-valued options use KiB internally; use
`option_get_size` for bytes. The time interval is in seconds.

Additional previously omitted APIs are exposed for aligned heap operations,
thread-local allocation/reallocation, option defaults/clamping, NUMA affinity
(raw, requires exclusive access), and diagnostic printing. The raw stats
structure is still intentionally not mirrored: v3.5.4 adds a counter to that
layout without changing MI_STAT_VERSION. JSON/text stats avoid that ABI hazard.
This is an audit of the new upstream API delta, not a claim that every legacy,
platform compatibility, deprecated, or C++ helper is wrapped.

####### Review findings and disposition

| Priority | Finding | Disposition |
| --- | --- | --- |
| P1 | Runtime option setters write non-atomic upstream storage while allocator paths read it. Safe setters allowed unsynchronized mutation. | Setters/toggles are now unsafe with startup/exclusive-access requirements; part of the 0.6.0 migration. A wrapper mutex alone cannot protect C allocator reads. |
| P1 | `override` did not define `MI_MALLOC_OVERRIDE`; the existing CI feature jobs could pass without intercepting malloc. | Fixed for non-Windows targets. An integration check allocates through Rust `System` and verifies mimalloc ownership. Windows static CRT behavior is retained. |
| P1 | **Upstream interim profiler limitation:** `_mi_theap_empty.profile_disabled` is true (`src/init.c`); `_mi_theap_init` copies it without clearing it (`src/theap.c`); `mi_malloc_generic_admin` skips activation for such theaps (`src/page.c`). | Dedicated-heap sampling remained at zero even after forcing over 1000 generic allocations. Main-heap activation by `mi_profiler_start` succeeds. Worker-thread/dedicated-heap coverage remains unreliable; documented and not promoted to a safe API. Upstream source stays unmodified. |
| P2 | `no_thp` only disabled explicit huge-page advice, leaving the runtime allow_thp default and purge granularity unchanged. | Also define `MI_DEFAULT_ALLOW_THP=0`; verify the effective default. Linux OS-level THP behavior still needs Linux execution. |
| P2 | Cargo tracked build.rs but not all included C/header files; a submodule-only update could reuse stale C objects. | Track both source trees and derive the exported version from the header. Runtime and build metadata are checked together. |
| P2 | New pprof code requires target-specific stack capture and file-output facilities normally detected by CMake. | Configure GNU Linux/macOS/Windows facilities and BSD libraries. musl has no automatic external unwinder, so stack traces may be empty. |
| P2 | Small-free contracts omitted over-alignment/page ownership constraints; borrowed heap handles omitted the heap's required lifetime. | Strengthen safety contracts, keep GlobalAlloc's general free path, and test aligned zero/reallocation plus immediate local frees. |
| P3 | Diagnostic output copied an already owned UTF-8 buffer; benchmarks claimed System comparison while only using the global mimalloc allocator. | Reuse the buffer and add explicit System plus generic/local small-free benchmark paths. |

####### Performance work to prioritize next

1. Measure v3.5.3 versus this fixed v3.5.4 pin on the same compiler and machine,
   including producer/consumer cross-thread frees, short-lived workers, and
   burst-then-idle workloads. Track throughput, p95/p99 latency, RSS, page faults,
   and reclamation, because cross-thread reclaim and full-page retention changed.
2. Compare `no_thp` and purge policies on Linux under real object-store workloads.
   Change defaults only with throughput, tail-latency and RSS evidence. Immediate
   purging can save memory while increasing OS calls and latency.
3. Consider cached thread-local heap handles for runtimes only after measuring
   TLS lookup costs. A safe handle must borrow its owner, be neither Send nor Sync,
   and prevent heap deletion while the handle is alive.
4. Fix and revalidate upstream profiler activation before using pprof as evidence
   for a multi-threaded performance conclusion. Keep local-free APIs out of the
   general GlobalAlloc path because same-thread allocation does not guarantee
   current page ownership.

Local microbenchmarks are diagnostic only; no application-level performance
improvement percentage is claimed. Linux, Windows, musl, MSRV and architecture
coverage are reported separately from macOS host validation.

####### Validation results

On the macOS aarch64 host with Rust 1.99.0:

- Formatting, workspace/all-target check, all-feature Clippy with warnings denied,
  and documentation build passed.
- Default, `secure,debug`, all-feature and release tests passed: 33 wrapper unit
  tests, 2 doc-tests, plus a standalone integration executable. The executable
  verifies real allocation/free/snapshot callbacks and nonempty pprof samples;
  feature builds also check System interception and the no-THP default.
- Both crates passed offline package build verification. Wrapper verification
  used a temporary local crates.io patch for the unpublished sys version.
- The 64-byte allocation/free microbenchmark (30 samples, 1 second warm-up and
  1 second measurement) measured generic free at 3.7744–3.7986 ns and the local
  wrapper at 3.9151–3.9705 ns. The new local path was slower in this short host
  experiment, so it was not substituted into GlobalAlloc. These intervals are
  Criterion estimates, not a production throughput claim or an old/new release
  comparison.

A separate 64-byte aligned allocation/free comparison measured explicit Rust
`System` at 9.0860–9.3001 ns and `MiMalloc` at 3.7535–3.8591 ns under the same
short sampling settings. This is a single-thread hot-cache microbenchmark, not
a v3.5.3-to-v3.5.4 improvement measurement.

Cross-platform and MSRV execution remains the responsibility of the CI matrix;
local compilation does not verify those targets.
