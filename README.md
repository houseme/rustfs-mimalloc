# rustfs-mimalloc

[![Crates.io](https://img.shields.io/crates/v/rustfs-mimalloc.svg)](https://crates.io/crates/rustfs-mimalloc)
[![Documentation](https://docs.rs/rustfs-mimalloc/badge.svg)](https://docs.rs/rustfs-mimalloc)
[![CI](https://github.com/houseme/rustfs-mimalloc/actions/workflows/ci.yml/badge.svg)](https://github.com/houseme/rustfs-mimalloc/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](#rust-toolchain-compatibility)

High-performance [mimalloc](https://github.com/microsoft/mimalloc) V3 global allocator for Rust.

## Overview

`rustfs-mimalloc` provides Rust bindings to Microsoft's mimalloc V3 memory allocator (v3.7.3 development snapshot, commit `d47fc76a`). Drop-in replacement for the system allocator with excellent multi-threaded performance.

Release notes for all three crates are maintained in [CHANGELOG.md](CHANGELOG.md).

Repository maintenance and release validation use the unpublished Rust
[xtask tool](xtask/README.md). Run cargo xtask help from the repository root.

### Why this crate?

- **V3 only** — exclusively targets mimalloc V3, no multi-version complexity
- **Layout alignment** — dispatches by allocation size and alignment while preserving Rust's layout guarantees
- **Zero indirection** — `#[inline(always)]` hot path, no intermediate function calls
- **Cross-platform** — Linux, macOS, Windows, ARM, RISC-V, musl
- **Comprehensive API** — stats, options, heap/arena management
- **Issue-informed** — addresses [40+ known issues](https://github.com/purpleprotocol/mimalloc_rust/issues) from the reference implementation

## Quick Start

The crates.io examples use the published 0.8.1 release. This repository contains the 0.8.2 source.

```toml
[dependencies]
rustfs-mimalloc = "0.8.1"
```

```rust
use rustfs_mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

fn main() {
    let v = vec![1, 2, 3, 4, 5];
    println!("{:?}", v);
}
```

## Sampled Rust heap profiling

The optional companion [rustfs-mimalloc-profiling](rustfs-mimalloc-profiling)
provides `SamplingAllocator<A: GlobalAlloc>` and an exclusive `Profiler` session.
Its default core is allocator-neutral: applications select either
`mimalloc::MiMalloc` or `rustfs_mimalloc::MiMalloc`. An opt-in `rustfs-allocator`
feature retains `SamplingMiMalloc::new()`. The base allocator does not depend on
the profiling crate. See the companion README for usage and migration.

## Features

| Feature | Default | Description |
|---------|:-------:|-------------|
| `secure` | | Metadata guards, checked frees, randomized free lists and delayed reuse (MI_SECURE=4) |
| `secure_basic` | | Metadata guards and encoded free lists (MI_SECURE=1) |
| `secure_checked` | | Basic protections plus checked frees and stronger free-list encoding (MI_SECURE=2) |
| `debug` | | mimalloc debug checks |
| `debug_in_debug` | | Auto-enable `debug` in Cargo debug builds |
| `override` | | Override system `malloc`/`free` on non-Windows targets |
| `local_dynamic_tls` | | Use local-dynamic TLS model (fixes polars compatibility) |
| `no_thp` | | Disable Transparent Huge Pages on Linux/Android |
| `no_profile` | | Compile out allocation profiling and automatic pprof startup |

All stats, options, heap, and arena APIs are available without any feature flag.
If multiple secure features are enabled, the highest selected level applies.

## API

### Global Allocator

```rust
use rustfs_mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;
```

Implements `GlobalAlloc` with layout-aware dispatch and sized deallocation.
Rust 1.100 stable and later also expose the standard `Allocator` API for
`MiMalloc`, `&Heap` and `MiMallocExcess`. Use `MiMallocExcess` when
containers should receive the full usable capacity.

```rust
use rustfs_mimalloc::MiMallocExcess;

let mut buffer = Vec::new_in(MiMallocExcess);
buffer.extend_from_slice(b"mimalloc");
```

### Statistics & Diagnostics

Use `MiMalloc::stats_json_owned()` or `Heap::stats_json_owned()` to borrow
JSON directly from a mimalloc-owned buffer. Use `stats_json()` when a Rust
`String` is needed.

For repeated collection, `stats_json_into()` writes JSON into a caller-owned
slice. `stats_print_into()` reuses a byte vector up to its current capacity.

For polling process metrics such as RSS, committed memory and page faults,
`MiMalloc::process_info()` returns those fields directly as a Rust struct.
On Linux it reads current RSS from `/proc/self/statm` when available, and
on macOS the commit fields report the physical footprint when available.

```rust
use rustfs_mimalloc::MiMalloc;
use rustfs_mimalloc_sys::mi_option_t;

// Version: 30703 = v3.7.3 development snapshot
let version = MiMalloc::version();

// Stats as JSON
let json = MiMalloc::stats_json();

// Stats in human-readable text
let text = MiMalloc::stats_print();

// Process memory info (struct)
let info = MiMalloc::process_info();
println!("Peak RSS: {} bytes", info.peak_rss);

// Process memory info (text)
let text = MiMalloc::process_info_print();

// Merge this thread's main-heap statistics into the subprocess
MiMalloc::stats_reset();
```

### Runtime Options

```rust
use rustfs_mimalloc::MiMalloc;
use rustfs_mimalloc_sys::mi_option_t;

// Return memory to OS immediately (default delay: 10ms)
// Configure before starting other threads.
unsafe { MiMalloc::option_set(mi_option_t::mi_option_purge_delay, 0); }

// Read an option
let delay = MiMalloc::option_get(mi_option_t::mi_option_purge_delay);

// Toggle
unsafe {
    MiMalloc::option_enable(mi_option_t::mi_option_show_errors);
    MiMalloc::option_disable(mi_option_t::mi_option_show_errors);
}
```

### Small Allocation And Free Fast Paths

```rust
use core::ptr::NonNull;
use rustfs_mimalloc::{MI_SMALL_SIZE_MAX, MiMalloc};

unsafe {
    let ptr = NonNull::new(MiMalloc::malloc_csize(64)).expect("allocation failed");
    assert!(64 <= MI_SMALL_SIZE_MAX);
    MiMalloc::free_csize_nonnull(ptr, 64);
}
```

Use `MiMalloc::malloc_csize`, `zalloc_csize`, `wmalloc_small`, `wzalloc_small`,
`free_csize`, `free_csize_nonnull`, `free_small`, and `free_small_nonnull` only
when the original allocation size contract is known and the pointer is managed
by mimalloc. These mirror mimalloc V3.5.4's small, word-size, and constant-size
fast paths for language runtimes and other allocation-heavy systems.

Use `MiMalloc::free_csize_aligned` or `free_csize_aligned_nonnull` when both
the original size and alignment are known. They preserve the small-free fast
path only when the allocation is not over-aligned, avoiding incorrect routing
for small allocations with a larger alignment.

### Upstream APIs and migration

The submodule pins dev3 commit `d47fc76a`, a v3.7.3 development snapshot after
official release v3.7.2. Its numeric C version is **30703**. The pin
includes thread-heap teardown fixes, collection from threads without a heap
context, and more consistent heap statistics during teardown and merging.
It also lets heap visitor callbacks allocate and free under the documented
concurrency and lifetime constraints.
The default Windows TLS model uses Win32 keys for allocator thread-local
state during MinGW thread cleanup.
Recent dev3 changes improve native aligned-allocation inlining, update OS
memory reclamation, and extend the macOS `override` path to typed malloc.
Large alignment requests can now use exclusive arenas or eligible arenas
when direct OS allocation is disabled.
The current pin also batches eligible cross-thread frees and supports
multiple native profilers with independent detachment. Raw profiling
tables use the v2 layout and `MI_PROFILE_VERSION` starting in 0.8.0.
Aligned allocation samples report the returned pointer and requested size.
Statistics group single-block pages under `MI_BIN_SINGLETON`, including
over-aligned small requests. `MI_BIN_HUGE` remains a compatibility alias.
Use `rezalloc_sized` or `rezalloc_aligned_sized` on `MiMalloc`, `Heap`
and `ThreadHeap` to preserve an explicit prefix and zero growth, even
from an ordinary allocation. The sys crate also exposes element-count and
offset-aligned variants and the thread-heap parent lookup.
`MiMalloc` and `Heap` offer `malloc_reserve` and `zalloc_reserve` for
best-effort in-place growth. Reallocate through the original heap. The sys
crate also exposes page-accounting callbacks and controls for remapping and
adjacent OS extension.
[Pinned source](https://github.com/microsoft/mimalloc/commit/d47fc76a7c9a010a1d81cbdc98e5276e86eaf055)

Use `MiMalloc::malloc_with_usable_size`, `zalloc_with_usable_size` or
`realloc_aligned_with_usable_size` when a buffer needs its usable capacity
after allocation. `MiMalloc::allocated_size` reports the full internal
block size for diagnostics. Use the reported usable size to bound writes.

The 0.8.2 source includes the official Rust sys binding targets from both
main3 and the pinned dev3 tree. Use `cargo xtask check-api` for the native
symbol inventory and `cargo xtask check-abi` for signatures and layouts.
The raw profiler's `user_data` array now declares the maximum payload size.
Rebuild consumers and use `mi_profiler_sample_data_t::payload` to access
only the bytes supplied with each callback. Never delete or destroy a heap
inside a profiler callback. See the [upstream review](UPSTREAM_REVIEW.md).

Existing `mi_option_allow_thp` supports 0 (disable), 1 (allow) and 2
(also avoid splitting during purge). Linux defaults to 2 and Android to 0.
An explicit minimum purge size takes precedence. Native pprof attachment is
unsafe and requires callback quiescence before Drop. Each subprocess has its
own registration, which the wrapper tracks through detach and retargeting.

The v3.7.0 refresh keeps the complete public API compatible: no exported
function, option ID, or layout changed. Native improvements inherited in this
release include lock-free bitmap updates for common page operations, free-list
extension without touching beyond the requested size, exact-fit block offsets,
a medium-size bin boundary, doubled page retire cycles (16 to 32), large pages
disabled by default, atomic option state for concurrent readers, and
concurrent-safe callback registration (deferred-free, output, error) with
documented re-registration semantics. Windows startup and ARM64EC CMake fixes
from the previous pin remain included, as do integer-based page metadata
lookup on ARM64 and native QSBR's per-heap delayed-singleton queue (host
QSBR adapter still required through the experimental raw constructor).

The 0.7.5 source also includes acquire bitmap loads that synchronize heap
deletion with concurrent page releases. Its API additions include
`mi_thread_heap_release` and unsafe `Heap::release_current_thread()`, allowing
workers to retire their heap contexts while outstanding blocks remain valid
for frees. Discard the worker's cached contexts before release.

The cached-context APIs include raw `mi_theap_realloc_aligned` / `mi_theap_rezalloc_aligned`
and `ThreadHeap::{realloc_aligned,rezalloc_aligned}`. Cache a context once per
heap/worker to avoid repeated TLS heap lookup, including aligned buffer growth.
The methods preserve content and alignment; zeroed reallocation requires an
originally zero-initialized block. Failure leaves the original allocation valid.
These remain unsafe pointer APIs. No measured throughput improvement is claimed.

The public `mi_option_mte` (ID 54) controls native memory tagging only when
mimalloc was compiled with MTE and the hardware/OS supports it. Default Cargo
builds keep native MTE/PAC disabled; changing this option cannot enable them.
See the [sys build controls](rustfs-mimalloc-sys/README.md#native-mte-and-pac-controls).
The upstream range also fixes pthread-key creation, subprocess TLS destruction,
small-alignment realloc of offset pointers, and heap-visitor page ownership.
Existing option IDs, callback signatures and exposed layouts remain unchanged.

Earlier updates added deferred fork-child cleanup and the 4 MiB stats merge
threshold. With native environment controls enabled, configure
`MIMALLOC_STATS_MERGE_THRESHOLD=512KiB` before startup for
more frequent parent-heap statistics, or `0` to disable threshold-based merging.

`MiMalloc::free_sized(ptr, size)` and
`MiMalloc::free_aligned_sized(ptr, alignment, size)` expose these unsafe APIs.
Sizes and alignment must match the original allocation; the C23 aligned form
places alignment before size. GlobalAlloc still uses its general free path.

Earlier updates added experimental QSBR primitives, native pprof
OOM/reentrancy fixes and hashed small-page offsets. Remote free now uses one
weak acquire-release CAS; the earlier release-only branch was rolled back.
Statistics merging skips zero current/peak updates. The immediate-purge
threshold for large ranges remains 32 MiB.
See [the upstream and performance review](UPSTREAM_REVIEW.md) for the PR audit,
verification results, and remaining optimization opportunities.

- `MiMalloc::expand` resizes in place, including growth beyond usable
  capacity on eligible single-block pages. Failure keeps the block valid.
- `MiMalloc::rezalloc{,_aligned}` and `Heap::rezalloc{,_aligned}` preserve
  existing content and zero growth for blocks originally zero-initialized.
  `Heap::calloc` and `recalloc` check multiplication overflow.
- `ThreadHeap::{calloc,malloc_csize,zalloc_csize,realloc,rezalloc,realloc_aligned,rezalloc_aligned}` extend cached
  worker contexts. They remain unsafe raw allocation operations with the same
  parent-heap and thread-context lifetime requirements.

`ArenaId::contains` checks address membership (including subarenas), and
`ArenaId::area` returns the reserved range including allocator metadata. These
queries grant no ownership, allocation validity or permission to access memory.

`MI_ARENA_PURGE_ON_FREE=1` can be passed through target `CFLAGS` to let arena
frees process expired purges. It is disabled by default; measure RSS and tail
latency before enabling it for a workload.

Audit the binding names and option IDs against the pinned C headers with
`cargo xtask check-api --json target/upstream-api-audit.json`.
The inventory records unbound C exports; name parity does not verify the ABI.

The current option spelling is
`mi_option_t::mi_option_deprecated_unsafe_guarded_precise` at ID 31. The older
Rust names remain available. Precise placement uses the native build control
`MI_UNSAFE_GUARDED_PRECISE=1` and can violate Rust alignment requirements.
`mi_option_page_reclaim_on_free` now initializes each heap's policy; configure it
before creating a heap. Environment-enabled builds can configure the main
heap before process startup, which can exist before Rust `main` runs. The default is `0`, meaning
reclaim into the originating thread context only; `1` enables reclaim across
contexts and `-1` disables reclaim on free.

Raw `mi_heap_new_qsbr` is declared in `mimalloc/qsbr.h`. It returns null/ENOSYS in
ordinary builds. Enabled single-source builds require custom host C metadata and
four runtime-provided reclamation hooks; the crate supplies no reader protocol
or Cargo QSBR feature. Protected heaps reject ordinary `mi_heap_delete` and need
terminal destruction only after all readers and mutators have stopped. There is
no owning Rust `Heap` constructor for this experimental mode. QSBR delays page
release; it does not make reading freed Rust objects or arbitrary block reuse safe.
Protected full pages now follow `mi_option_page_full_retain`. The last free of
a delayed abandoned page can initialize a receiving context for the same heap,
even with nonempty reclaim disabled. Runtime adapters must exclude late TLS
destructor frees after mimalloc shutdown. Fresh allocation retries if reclaim
releases an empty page; these are native lifecycle changes, not new public APIs.

Native environment options now accept hexadecimal integers (`0x2A`) and reject
zero-padded decimal integers (`042`), retaining their default on invalid input.
Size suffixes now scale correctly: `32KiB` means 32,768 bytes. Recheck values
that compensated for the previous K-suffix bug. Native profiling now actually
defaults to 512 KiB samples and a 1 GiB automatic snapshot interval when enabled.
The bounded integer parser is internal and adds no public Rust API.

The latest upstream THP changes read PMD size from
`/sys/kernel/mm/transparent_hugepage/hpage_pmd_size`. Ordinary mappings at least
as large as detected PMD pages above 8 MiB receive `MADV_NOHUGEPAGE`, independent
of positive-advice alignment checks. Missing/invalid PMD data falls back to 2 MiB.
[PR #1431](https://github.com/microsoft/mimalloc/pull/1431) was closed without a
GitHub merge; related changes landed as direct commits. RSS and latency need deployment-kernel
validation. Linux/Android `no_thp` builds now use upstream source directly: PR #1445
fixes the dangling conditional `else`. Compile-time THP suppression and
oversized-page negative advice remain covered by native probes.

`cargo xtask check-abi` also compiles C projections of the
Rust extern signatures, callbacks and three exposed `repr(C)` layouts against
the pinned headers. `cargo xtask test-abi` verifies that
intentional ABI mutations fail the gate. The GCC/Clang check uses the host C
ABI and the bindings' supported C-compatible type subset; it does not check
inline Rust helpers, link every symbol, or establish cross-target/runtime
safety. Runtime integration tests remain required.

- Unsafe `MiMalloc::thread_id_of` returns a snapshot of a page's mimalloc owner,
  or zero for null/abandoned/detached pages. It is not a Rust `ThreadId` and
  does not establish the preconditions for local-only free operations.
- `Heap::set_debug_fill_preserve` atomically adjusts how much of a block is
  skipped by debug pattern filling. Free-list metadata can still overwrite the
  prefix; this does not permit reading freed Rust objects.
- Unsafe `ThreadHeap::quiescent_abandon` abandons the current worker's pages
  while retaining live blocks and the reusable context. Raw `mi_theap_delete`
  additionally invalidates the context and **every cached alias**; it has no
  wrapper deletion method. Reacquire through `Heap::thread_local` after deletion.

Custom allocation tracking from upstream [#1396](https://github.com/microsoft/mimalloc/pull/1396)
uses application-defined `mi_track_malloc_hook` and `mi_track_free_hook` symbols:

```sh
CFLAGS=-DMI_TRACK_CUSTOM cargo run --release -p rustfs-mimalloc --example custom_tracking
```

See [the example](rustfs-mimalloc/examples/custom_tracking.rs) for exact ABI and
metadata. Hooks can run concurrently and during startup; they must not allocate,
panic or unwind. Aligned allocations can report their backing block rather than
the adjusted pointer; heap destruction does not report each freed block. This is
a C build opt-in, not a runtime registration API or a complete leak detector.
Default builds leave it disabled. A multithreaded fork child that only calls
`exec` or `_exit` does not run allocator cleanup. Continued allocation in the
child still requires other threads to have been quiescent outside mimalloc at
the fork; this does not make unrestricted Rust code safe in that child.
On macOS, upstream's early child repair requires malloc-zone override (the
`override` feature); Objective-C runtime fork restrictions still apply.

- `MiMalloc::free_small_local{,_nonnull}` exposes the new thread-local free fast
  path. These unsafe functions require a small allocation whose page is **still
  owned by the calling thread**. They are unsuitable for general cross-thread
  frees and are not used by `GlobalAlloc`.
- `mi_profiler_snapshot` and `mi_pprof_profiler_{new,delete}` are available as
  experimental raw FFI, together with all four `mi_option_profile_*` controls.
  The profiler ABI adds `on_snapshot`; allocation/free callbacks now receive
  `*mut mi_heap_t`. Update custom `mi_profiler_t` initializers accordingly.
- `Heap::zalloc_aligned` and `Heap::realloc_aligned` preserve requested alignment.
  `MiMalloc::good_size`, `options_print`, `option_get_clamp`, and default option
  setters support capacity planning and diagnostics.
- `MiMalloc::arenas_purge()` immediately processes pending arena purges for the
  main subprocess. It can issue OS memory calls and should be used where the
  release of delayed arena memory is worth the added latency. Configure
  `mi_option_arena_purge_immediate_size` to eagerly purge large freed ranges, or
  `mi_option_stats_merge_threshold` to tune thread-heap statistics merging.
- Option setters/toggles are now **unsafe**: upstream storage is not atomic.
  Configure before starting other threads or exclude all concurrent mimalloc
  access; a mutex around setters alone is insufficient.

To collect a built-in heap profile, start the application with
`MIMALLOC_PROFILE=/path/to/profile` (protobuf), or a name ending in `.heap`
(text). Sampling is inactive unless enabled.

**Native profiling activation:** dedicated heaps and worker contexts can now
sample after their generic-allocation maintenance cycle observes an enabled
profiler. The integration test checks caller/worker dedicated heaps and nested
`on_alloc` suppression after that lazy activation. This does not establish
complete multi-thread profiling coverage. Custom profilers must remain alive
until sampling is stopped, the profiler is detached, all sampled allocations
are freed, and callbacks have finished. The owned `pprof::PprofProfiler`
wrapper requires unsafe attachment and callback quiescence before drop.

Backtraces are configured for macOS, GNU Linux and Windows. Native pprof
on Linux musl uses the compiler unwinder. FreeBSD/DragonFly require
`libexecinfo` and `libutil`.

### Diagnostic Callbacks

The sys crate exposes upstream's existing `mi_register_error`,
`mi_register_output`, and `mi_register_deferred_free` functions. These are raw,
unsafe APIs: register without concurrent allocator activity, keep callback state
alive until unregistration and completion of in-flight calls, and do not unwind
through C. Prefer `MiMalloc::stats_print` / `options_print` when a process-wide
callback is unnecessary.

### Threadpool Hint

```rust
rustfs_mimalloc::set_current_thread_in_threadpool();
```

Call this from custom thread-pool worker threads to tell mimalloc that the
current thread can run arbitrary tasks. This is a thin wrapper around mimalloc
V3's `mi_thread_set_in_threadpool()` API.

### Heap Management

In the 0.8.2 source, `Heap::alloc` and `Heap::alloc_zeroed` accept a
`Layout` and return a raw pointer. Pair successful calls with
`Heap::dealloc` using the exact original layout.

```rust
use rustfs_mimalloc::heap::Heap;
use std::alloc::Layout;

// Create a custom heap
let heap = Heap::new().expect("failed to create heap");

let layout = Layout::from_size_align(128, 64).unwrap();
let ptr = heap.alloc(layout);
assert!(!ptr.is_null());
// SAFETY: The block is live and the size and alignment match.
unsafe {
    core::ptr::write_bytes(ptr, 0xAB, 128);
    heap.dealloc(ptr, layout);
}

// Delete heap (moves live blocks to main heap)
heap.delete();
```

Use `ThreadHeap::merge_stats_to_parent` on each worker, then
`Heap::merge_stats_to_subproc` to transfer the heap counters. Collecting
an unused heap no longer creates a thread-local context for it.

### Arena Management

```rust
use rustfs_mimalloc::heap;

// Reserve a memory arena
let arena = heap::reserve_os_memory(1024 * 1024 * 64, true, true, true)
    .expect("failed to reserve arena");

// Create a heap in the arena
let heap = heap::Heap::new_in_arena(arena).expect("failed to create heap");
```

## Comparison with `mimalloc` crate

| Aspect | `rustfs-mimalloc` | `mimalloc` crate |
|--------|-------------------|-------------------|
| mimalloc version | V3 only (v3.7.3 development, `d47fc76a`) | V2/V3 (configurable) |
| Alignment | Layout-aware native dispatch | Conditional |
| TLS model | Configurable | Forced `initial-exec` |
| Stats API | JSON + text + struct | JSON only |
| Options API | Full get/set/enable/disable | Partial |
| Heap API | Full (create/delete/destroy/alloc) | Basic |
| Arena API | Full (reserve/manage) | Basic |
| Cargo MSRV declaration | None. CI uses stable | 1.46.0 |

## Design Decisions

### V3 Only

This crate exclusively targets mimalloc V3. Key improvements over V2:

- Metadata separated from heap objects (better cache behavior)
- Improved arena management with exclusive arenas
- Guard page support for debugging
- Theap (thread-local heap) API for fine-grained control
- Better multi-threaded performance

### Allocation Alignment

`GlobalAlloc` uses ordinary native allocation when alignment is at most 16
and either fits a machine word or is covered by the requested size. Larger
layout requirements use the aligned APIs. Reallocation uses the original
layout's alignment and the new size to choose its native entry point. Deallocation
forwards the original size and alignment to `mi_free_sized_aligned`.

The standard `Allocator` API also permits a change in alignment. During
growth and shrinkage, `MiMalloc`, `MiMallocExcess` and `&Heap` use ordinary
reallocation for word alignment and below. These allocators never return
offset blocks. For higher alignment, both the old layout and the native
guarantee for the new size must suffice to take this path. The raw
`realloc_aligned_with_usable_size` API also accepts offset blocks and checks
the actual address before attempting ordinary reallocation.

For small requests with unchanged alignment up to 4096 bytes, the
`MiMalloc` allocator can reuse spare capacity left by alignment. It checks
the native usable size and current heap before asking mimalloc to resize in place.
If the native allocator declines, normal aligned reallocation still applies.
Callers must always use the returned pointer after a successful resize.

### Resize benchmarks and cross-thread stress

```sh
cargo bench --locked -p rustfs-mimalloc --bench alloc -- 'allocator_resize/'
cargo test --locked --release -p rustfs-mimalloc --test allocator_stress -- --ignored --nocapture
cargo test --locked --release -p rustfs-mimalloc --features secure,debug,no_profile --test allocator_stress -- --ignored --nocapture
```

Each `allocator_resize` iteration grows and shrinks one live block. The cases
cover 8- and 16-byte alignment, size-class changes and a 4096-byte alignment
control. Compare identical cases on the same host with the same build flags.

The default test suite runs a short mixed workload. The ignored stress test
uses 1, 2, 4 and 8 producer/consumer pairs with bounded channels. It checks
zeroing, alignment and prefix preservation across two remote resizes per
block, including sizes around `MI_SMALL_SIZE_MAX`. Throughput includes
worker startup, transfers and verification. The consumer p99 measures
resizing, checking and releasing a batch of 64 blocks after receipt.
RSS is sampled after each run and peak RSS covers the entire process.

### Platform TLS Models

Linux and FreeBSD use `initial-exec` for performance by default. Enable `local_dynamic_tls` for dynamic-loading compatibility. macOS retains upstream's pthread TLS implementation; the feature does not switch it to compiler thread locals.

## Platform Support

| OS | Architecture | Status |
|----|-------------|--------|
| Linux | x86_64, aarch64, arm, riscv64 | ✅ Tested in CI |
| macOS | x86_64, aarch64 | ✅ Tested in CI |
| Windows | x86_64, aarch64 | ✅ Tested in CI |
| FreeBSD | x86_64 | ✅ Should work |
| Linux (musl) | x86_64 | ✅ Tested in CI |

### Windows Static CRT

For an MSVC binary that must not depend on `vcruntime140.dll` or `ucrtbase.dll`,
enable Rust's static CRT target feature for the final binary. The build script
passes the matching `/MT` setting to mimalloc through `cc`; do not add a
conflicting `/MD` flag manually.

```toml
# .cargo/config.toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

This is validated in the Windows CI matrix.

## Builds Without Allocation Profiling

Applications that do not need sampled heap profiles can opt out at build time:

```toml
[dependencies]
rustfs-mimalloc = { version = "0.8.1", features = ["no_profile"] }
```

This removes profiling sampling from allocation/free paths and disables
`MIMALLOC_PROFILE` automatic startup. Allocation alignment, zeroing, statistics,
error/output/deferred-free callbacks, and `secure`/`debug` checks remain
available. Debug builds may still sample guarded allocations for debugging.

Use `MiMalloc::profiling_enabled()` to query the linked allocator's capability.
Cargo features unify across dependencies: enabling `no_profile` anywhere disables
allocation profiling for that linked allocator. Leave it off when profiling is
required. It is off by default. Benchmark your workload before enabling it:
local tests improved 64 KiB allocations but slightly slowed 64-byte allocations;
no reliable 4 KiB single-thread gain was established.

Raw profiler control symbols remain available for ABI compatibility. Explicit
snapshot callbacks still run, but profiles contain no allocation samples. The
feature changes sampling capability; it does not change page-retention, purging,
NUMA or thread-local heap ownership policies.

Reproduce default versus `no_profile` measurements with
`cargo xtask bench-profile-abba --offline --output target/profile-abba-run1`.
The driver freezes both builds before measuring A1/B1/B2/A2 and records per-workload
drift checks; omit `--offline` if dependencies are not cached.

## Cached Thread-local Heap Views

When one worker frequently alternates between several heaps, cache a view for
that worker to avoid repeating mimalloc's TLS lookup on each allocation:

```rust
use rustfs_mimalloc::heap::Heap;

let heap = Heap::new().expect("heap allocation failed");
let local = heap.thread_local().expect("thread context unavailable");
unsafe {
    let ptr = local.zalloc_aligned(4096, 64);
    assert!(!ptr.is_null());
    // Use the block, then free it normally (also permitted on another thread).
    rustfs_mimalloc_sys::mi_free(ptr.cast());
}
```

`ThreadHeap` borrows its parent heap and is neither `Send` nor `Sync`. Its
`malloc`, `zalloc`, `malloc_aligned` and `zalloc_aligned` methods return raw
pointers with the same allocation contracts as the parent heap. Keep the view
on its creating thread, create it outside hot loops, and do not use it from
thread-local destructors or after explicit mimalloc thread finalization. Dropping the view does
not free blocks; deleting its parent preserves live allocations in the main
heap. This API does not change `GlobalAlloc` or global page-retention settings.

The `heap_lookup` benchmark is a single-heap control; `heap_switching`
alternates two heaps. Run reproducible comparisons with:

```sh
cargo xtask bench-heap-abba --output target/heap-abba-run1
```

The script records A1/B1/B2/A2 in fresh processes and rejects speedup conclusions
if either baseline drift or candidate drift exceeds 5%. Add `--offline` when
all Cargo dependencies are already cached. Results are local microbenchmarks,
not a guarantee of production throughput.

## Rust Toolchain Compatibility

The workspace and member manifests intentionally omit `rust-version`. CI
and release validation use stable Rust. Dependencies may declare their own
minimum Rust versions.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE).

The mimalloc C library is licensed under the MIT License. See [rustfs-mimalloc-sys/c_src/mimalloc/LICENSE](rustfs-mimalloc-sys/c_src/mimalloc/LICENSE).

### Worker heap release and environment policy

`unsafe Heap::release_current_thread()` exposes upstream `mi_thread_heap_release`.
It permanently disables allocations from that heap on the caller. Discard every
cached `ThreadHeap` and raw context alias on that thread before calling it.
Existing blocks stay valid and can be freed from any thread. Workers can release
contexts before heap deletion while remote frees finish. Main heaps ignore the
operation. For temporary idleness, `ThreadHeap::quiescent_abandon` retains a
usable context.

The `secure` feature inherits upstream's `MI_SECURE_ENV=1` default. Environment
options are restricted to `show_errors`, `show_stats`, `verbose` and `allow_thp`, and automatic
native profiling startup is restricted. Configure other options programmatically
before concurrent allocator use. Advanced target `CFLAGS` can set
`MI_SECURE_ENV=0`, with native secure-mode restrictions still applied.
The allocator-neutral Rust profiler starts through its existing Rust session API.
