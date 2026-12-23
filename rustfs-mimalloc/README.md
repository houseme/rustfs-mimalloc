# rustfs-mimalloc

[![Crates.io](https://img.shields.io/crates/v/rustfs-mimalloc.svg)](https://crates.io/crates/rustfs-mimalloc)
[![Documentation](https://docs.rs/rustfs-mimalloc/badge.svg)](https://docs.rs/rustfs-mimalloc)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](../LICENSE)

High-performance [mimalloc](https://github.com/microsoft/mimalloc) V3 global allocator for Rust.

## Quick Start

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

## Features

| Feature | Description |
|---------|-------------|
| `secure` | Metadata guards, checked frees, randomized free lists and delayed reuse (MI_SECURE=4) |
| `secure_basic` | Metadata guards and encoded free lists (MI_SECURE=1) |
| `secure_checked` | Basic protections plus checked frees and stronger free-list encoding (MI_SECURE=2) |
| `debug` | mimalloc debug checks |
| `debug_in_debug` | Auto-enable `debug` in Cargo debug builds |
| `override` | Override system `malloc`/`free` on non-Windows targets |
| `local_dynamic_tls` | Use local-dynamic TLS model |
| `no_thp` | Disable Transparent Huge Pages |
| `no_profile` | Compile out allocation profiling and automatic pprof startup |

Cargo feature unification selects the highest enabled secure level.

## API

For JSON statistics, `MiMalloc::stats_json_owned()` and
`Heap::stats_json_owned()` return a `MiString`. Borrow UTF-8 with
`as_str()` or native bytes with `as_c_str()`. The existing
`stats_json()` methods return a Rust `String`.

For periodic collection, `stats_json_into(&mut [u8])` borrows its JSON
result from the supplied buffer and returns `None` when that buffer is too
small. `stats_print_into(&mut Vec<u8>)` clears and reuses the vector without
growing it. It returns `false` when capacity truncates the output.

### Allocator

`MiMalloc` implements `GlobalAlloc` with upstream-mirroring dispatch: layouts
that fit mimalloc's native guarantees take the ordinary `mi_malloc`/
`mi_zalloc`/`mi_realloc` fast path, genuinely over-aligned layouts use the
aligned APIs, and `dealloc` routes through `mi_free_size_aligned` so small
frees hit the page-metadata fast path.

Rust 1.100 stable and later support `std::alloc::Allocator` for `MiMalloc`,
`&Heap` and `MiMallocExcess`. `MiMalloc` and `&Heap` report the requested
size. `MiMallocExcess` reports the usable capacity from mimalloc. Zeroed
allocations and zeroed growth initialize all returned bytes.

```rust
use rustfs_mimalloc::{MiMallocExcess, heap::Heap};

let heap = Heap::new().unwrap();
let mut local = Vec::new_in(&heap);
local.push(42);

let mut excess = Vec::new_in(MiMallocExcess);
excess.extend_from_slice(b"payload");
```

### Native pprof profiler

`rustfs_mimalloc::pprof::PprofProfiler` wraps the native pprof profiler
(`mi_pprof_profiler_new`) with RAII start/stop/snapshot/drop ordering, writing
C-side sampled protobuf or text snapshots at a fraction of the cost of
Rust-side unwinding. `attach` and `attach_subproc` are unsafe because callers
must quiesce callbacks before Drop. Each subprocess supports up to four
profiler registrations by default. Retargeting and Drop stop sampling and
detach this profiler's own registration. See the module documentation.

### Callback registration

`rustfs_mimalloc::callback` offers safe `register_error`/`register_output`/
`register_deferred_free` (plus `clear_*` restores) over the raw
`mi_register_*` APIs, accepting `&'static` closures with panics contained and
re-registration races eliminated.

### Stats & Options

```rust
use rustfs_mimalloc::MiMalloc;
use rustfs_mimalloc_sys::mi_option_t;

let version = MiMalloc::version();       // 30704 = v3.7.4 development snapshot
let json    = MiMalloc::stats_json();    // stats as JSON
let text    = MiMalloc::stats_print();   // stats as text
let info    = MiMalloc::process_info();  // ProcessInfo struct

// Configure before starting other threads.
unsafe { MiMalloc::option_set(mi_option_t::mi_option_purge_delay, 0); }
```

### Small Allocation And Free Fast Paths

`MiMalloc::malloc_csize`, `zalloc_csize`, `wmalloc_small`, `wzalloc_small`,
`free_csize`, `free_csize_nonnull`, `free_small`, and `free_small_nonnull`
expose mimalloc V3's small, word-size, and constant-size fast paths. These
APIs are unsafe: the pointer must come from mimalloc, and the caller must
preserve the original allocation size contract.

`MiMalloc::free_csize_aligned` and `free_csize_aligned_nonnull` additionally
preserve the correct free path when the original allocation was over-aligned.

### Migration from 0.5

The submodule is pinned to upstream **dev3 (`cce0fb43`)**, with C version
30704. The latest official release is v3.7.3. QSBR's experimental constructor is raw sys FFI
and requires a host runtime adapter; ordinary builds return null/ENOSYS. It has
no owning `Heap` wrapper. The deprecated guarded-precise control retains ID 31
and the old Rust names. Precise placement is selected by the native
`MI_UNSAFE_GUARDED_PRECISE=1` build control. Preserve alignment requirements.
Reclaim-on-free options now affect heaps created after configuration; use the
environment in environment-enabled builds to configure the main heap at startup.
`MiMalloc::expand` can grow eligible pages without moving the block.
`MiMalloc` and `Heap` expose `malloc_reserve` and `zalloc_reserve` for
best-effort in-place growth. Resize allocations through their original heap.
`MiMalloc::rezalloc{,_aligned}`, `Heap::rezalloc{,_aligned}` and
`Heap::recalloc` preserve content and zero growth for originally zeroed blocks.
Use `rezalloc_sized` or `rezalloc_aligned_sized` on `MiMalloc`, `Heap`
or `ThreadHeap` to pass an explicit prefix length for ordinary allocations.
Unsafe `ThreadHeap::alloc` and `ThreadHeap::alloc_zeroed` accept a Rust
`Layout` and skip explicit aligned allocation when ordinary alignment
suffices. Keep the worker context live, check for null and use
`Heap::dealloc` with the original layout or `mi_free` for cleanup.
Ordinary layouts up to `MI_SMALL_SIZE_MAX` use native small allocation.

If a queue already holds many same-layout blocks, hand each consumer a
contiguous range of allocation indices. Unsafe `Heap::dealloc_batch` accepts
an iterator of unique, non-null, exclusively owned live pointers and their exact original layout.
It preserves order and does not wait to accumulate a batch. Do not delay a
single free just to form a run. Partitioning is the caller's responsibility.

At a worker idle boundary, unsafe `ThreadHeap::collect(false)` performs
normal collection on the cached owner context. Use `true` selectively under
memory pressure or before long idle periods. Forced collection can purge
shared arenas and incur page faults on reuse. Keep the owner initialized
and never collect from allocator callbacks or TLS destructors.

`ThreadHeap::{calloc,malloc_csize,zalloc_csize,realloc,rezalloc}` reuse the cached
worker context. Check raw pointer results for null and follow each method's
initialization, alignment and lifetime requirements.

The latest sync adds unsafe `MiMalloc::thread_id_of`, safe
`Heap::set_debug_fill_preserve` and unsafe `ThreadHeap::quiescent_abandon`.
Owner IDs are snapshots, debug prefix preservation does not extend object
lifetimes, and abandonment keeps live blocks and the context usable. Raw
`mi_theap_delete` invalidates every cached view and is intentionally not a
method on the borrowed wrapper. The `custom_tracking` example demonstrates
application hooks enabled with `CFLAGS=-DMI_TRACK_CUSTOM`; default builds
leave them disabled.

Runtime option setters and toggles are now unsafe because upstream storage is not atomic; configure
before starting threads or exclude all concurrent mimalloc access. The raw
profiler ABI adds `on_snapshot` and changes callback heap pointers to mutable.

`free_small_local{,_nonnull}` requires a small page still owned by the calling
thread. `Heap::zalloc_aligned` and `Heap::realloc_aligned` add aligned heap
operations. `good_size`, `options_print` and clamped/default option access add
diagnostics and tuning support.

`MiMalloc::arenas_purge()` processes pending arena purges in the main
subprocess immediately. `mi_option_arena_purge_immediate_size` can release
large freed arena ranges without making all purges immediate; by default, the
threshold is 32 MiB. `mi_option_stats_merge_threshold` tunes when thread-heap
stats merge into the parent heap; its upstream default is 4 MiB. This reduces
merge frequency but delays parent-heap statistics. Configure
`MIMALLOC_STATS_MERGE_THRESHOLD=512KiB` before startup for the previous default,
or `0` to disable threshold-based merges.

The raw pprof APIs remain experimental. Dedicated heaps and workers can sample
after lazy activation through native generic-allocation maintenance. Nested
callback allocations are suppressed from sampling; callbacks must not unwind.
Native snapshots now use Unix-epoch
nanoseconds and report elapsed duration. See the repository's
[review](https://github.com/houseme/rustfs-mimalloc/blob/main/UPSTREAM_REVIEW.md).

`ArenaId::contains(ptr)` queries address membership without reading `ptr`.
`ArenaId::area()` returns `(start, reserved_bytes)`, including allocator metadata
and possibly uncommitted pages. The result must not be used as a Rust slice or
freed as an allocation. Both queries also have raw sys bindings.

### Threadpool Hint

```rust
rustfs_mimalloc::set_current_thread_in_threadpool();
```

Call this from custom thread-pool worker threads to set mimalloc's current-thread threadpool marker.

### Heap & Arena

The following layout-based methods are available in the 0.8.2 source.
Small ordinary requests use the native small-object entry points.

```rust
use core::alloc::Layout;
use rustfs_mimalloc::heap::Heap;

let heap = Heap::new().unwrap();
let layout = Layout::from_size_align(128, 64).unwrap();
let ptr = heap.alloc_zeroed(layout);
assert!(!ptr.is_null());
// SAFETY: Allocation succeeded and the original layout is unchanged.
unsafe {
    assert_eq!(*ptr, 0);
    heap.dealloc(ptr, layout);
}
heap.delete();
```

`Heap::alloc` leaves the bytes uninitialized. `Heap::dealloc` supports a
remote free when the caller owns the block and knows its original layout.
`ArenaId::as_raw` returns a borrowed native handle for sys calls.

Heap introspection takes closures instead of raw C callbacks — the walk
reports page areas plus live blocks (area-level visits carry `None`), and
returning `false` stops it early. The quiescence requirement (no concurrent
allocation into or free from the heap during the walk) keeps the entry
points `unsafe`:

```rust,no_run
use rustfs_mimalloc::heap::Heap;

let heap = Heap::new().unwrap();
let mut live = 0usize;
unsafe {
    heap.visit_blocks(true, &mut |_area, block, size| {
        if block.is_some() { live += size; }
        true // false stops the walk
    });
}
println!("{live} bytes in live blocks");
heap.delete();
```

Cached `ThreadHeap` views offer the same `visit_blocks` plus a safe
`merge_stats_to_parent()` so long-lived worker contexts appear in
`Heap::stats_json()` without waiting for thread exit.
`Heap::merge_stats_to_subproc()` transfers the counters already accumulated
on the heap and clears the transferred values. Other workers must merge
their own thread-local counters first if those are needed in the snapshot.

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

## Rust Toolchain Compatibility

Cargo manifests intentionally omit `rust-version`. CI and release validation
use stable Rust.

## License

Apache-2.0.

Release notes are maintained in the shared
[workspace changelog](https://github.com/houseme/rustfs-mimalloc/blob/main/CHANGELOG.md).

### Cached aligned buffer growth

`ThreadHeap::realloc_aligned` and `rezalloc_aligned` use the cached worker
context without another heap TLS lookup. Both require a live, exclusively owned
mimalloc block (or null), a nonzero power-of-two alignment, and an initialized
calling-thread context. Failure preserves the original block. `rezalloc_aligned`
requires original zero initialization and zeroes growth. Keep the borrowed heap
alive and free successful results through mimalloc.

`Heap::thread_local()` retains its `Option` return type. Upstream now documents
that its context lookup never returns null: it can return an empty context on
initialization failure or after thread teardown. `Some` therefore does not
establish allocation readiness; always check allocation results for null.

### Releasing a worker heap

`unsafe Heap::release_current_thread()` releases the caller's context and makes
future allocations from that heap on the caller return null. Discard all cached
`ThreadHeap` aliases on that thread first. Live blocks remain valid for frees on
any thread. The operation is idempotent and main heaps ignore it. Release worker
contexts before deleting a heap that still has remote frees in flight.

With `secure`, native environment options are limited to `show_stats`, `verbose`
and `allow_thp` by default. Use the programmatic option APIs before concurrent
allocation to configure other settings.
