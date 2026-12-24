//! Low-level FFI bindings to [mimalloc](https://github.com/microsoft/mimalloc) V3.
//!
//! Pinned to upstream v3.7.3 commit `b6d7aea7` (C version 30703).
//!
//! For a safe wrapper, use the `rustfs-mimalloc` crate.
//!
//! # Safety policy
//! Raw `extern "C"` declarations carry their safety requirements in prose on
//! the declarations whose contracts go beyond the obvious "live handle, null
//! checked" defaults (heap lifetime, callback lifetime, owner-thread
//! contexts, quiescence). Rules that apply uniformly across the whole
//! surface, and are not repeated per declaration:
//!
//! - Every opaque handle parameter must be a live object of the matching
//!   type (or null where a declaration says null is meaningful) for the
//!   whole call, and must not race concurrent destruction.
//! - Allocation results must be null-checked and freed through a compatible
//!   mimalloc free function; sizes/alignments passed to sized/aligned APIs
//!   must match the original allocation contract.
//! - Usable-size output pointers in the `mi_u*` family may be null. Otherwise
//!   they must point to writable size storage outside the allocation being
//!   freed or resized. Read allocation and reallocation outputs on success.
//!   Usable capacity follows [`mi_usable_size`], including padding and offsets.
//! - Thread-local context APIs (`mi_theap_*`) are owner-thread only unless a
//!   declaration documents otherwise.
//! - Visitor and callback functions must not unwind and must honor the
//!   re-entrancy constraints stated on the registering function.
//!
//! The `unsafe` wrapper functions in the `rustfs-mimalloc` crate document
//! the combined requirements for their wrapped entry points.
//!
//! The opt-in `no_profile` feature disables allocation/free sampling and
//! automatic `MIMALLOC_PROFILE` startup. Raw profiler control functions remain
//! linked, and explicitly requested snapshot callbacks still execute, but
//! allocations do not produce profiling samples. Statistics and security/debug
//! checks remain available. Check [`MI_PROFILE_ENABLED`] for the linked crate's mode.

#![no_std]
#![allow(non_camel_case_types)]

// ── Type aliases ────────────────────────────────────────────────────────────

pub use core::ffi::{c_char, c_int, c_long, c_void};

pub type size_t = usize;

// ── Constants ──────────────────────────────────────────────────────────────

/// Numeric mimalloc version from the bundled C header.
pub const MI_MALLOC_VERSION: c_int = match c_int::from_str_radix(env!("RUST_MIMALLOC_VERSION"), 10)
{
    Ok(version) => version,
    Err(_) => panic!("mimalloc build supplied an invalid version"),
};

/// Statistics format version, reported as `stat_version` in JSON.
pub const MI_STAT_VERSION: c_int = 7;

/// Whether this build supports allocation profiling (independent of whether
/// a profiler has been enabled at runtime).
pub const MI_PROFILE_ENABLED: bool = !cfg!(feature = "no_profile");

/// Maximum word count for mimalloc's small allocation fast path.
pub const MI_SMALL_WSIZE_MAX: size_t = 128;

/// Maximum byte size for mimalloc's small allocation fast path.
pub const MI_SMALL_SIZE_MAX: size_t = MI_SMALL_WSIZE_MAX * core::mem::size_of::<size_t>();

/// Statistics bin for pages holding a single block, including small
/// over-aligned allocations promoted to a singleton page.
pub const MI_BIN_SINGLETON: size_t = 73;
/// Compatibility name for [`MI_BIN_SINGLETON`].
pub const MI_BIN_HUGE: size_t = MI_BIN_SINGLETON;

/// Maximum user data bytes stored inline with a sampled profiling allocation.
pub const MI_PROFILE_SAMPLE_DATA_MAX_SIZE: size_t = 1024;
/// Required version field for the native profiling hook table.
pub const MI_PROFILE_VERSION: size_t = 2;

// ── Opaque types ────────────────────────────────────────────────────────────

#[repr(C)]
pub struct mi_heap_t {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct mi_theap_t {
    _opaque: [u8; 0],
}

/// Opaque heap page passed to a page profiler for the duration of a callback.
#[repr(C)]
pub struct mi_page_t {
    _opaque: [u8; 0],
}

/// Subprocess identifier. Opaque handle — do not access fields directly.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mi_subproc_id_t {
    _id: *mut c_void,
}

/// Arena identifier. Opaque handle.
pub type mi_arena_id_t = *mut c_void;

// ── Option enum ─────────────────────────────────────────────────────────────
//
// Kept in sync with the pinned `mi_option_e` in `mimalloc.h`.

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum mi_option_t {
    mi_option_show_errors = 0,
    mi_option_show_stats = 1,
    mi_option_verbose = 2,
    mi_option_arena_eager_commit = 4,
    mi_option_purge_decommits = 5,
    mi_option_allow_large_os_pages = 6,
    mi_option_reserve_huge_os_pages = 7,
    mi_option_reserve_huge_os_pages_at = 8,
    mi_option_reserve_os_memory = 9,
    mi_option_purge_delay = 15,
    mi_option_use_numa_nodes = 16,
    mi_option_disallow_os_alloc = 17,
    mi_option_os_tag = 18,
    mi_option_max_errors = 19,
    mi_option_max_warnings = 20,
    mi_option_destroy_on_exit = 22,
    mi_option_arena_reserve = 23,
    mi_option_arena_purge_mult = 24,
    mi_option_disallow_arena_alloc = 26,
    mi_option_retry_on_oom = 27,
    mi_option_guarded_min = 29,
    mi_option_guarded_max = 30,
    /// Legacy ID 31. The upstream runtime control is deprecated.
    /// Precise placement is selected with the native MI_UNSAFE_GUARDED_PRECISE build control.
    mi_option_guarded_precise = 31,
    mi_option_guarded_sample_rate = 32,
    mi_option_guarded_sample_seed = 33,
    mi_option_generic_collect = 34,
    /// Heap-creation reclaim-on-free policy: -1 disables, 0 restricts reclaim to
    /// the originating context (default), and 1 allows other contexts.
    mi_option_page_reclaim_on_free = 35,
    mi_option_page_full_retain = 36,
    mi_option_page_max_candidates = 37,
    mi_option_max_vabits = 38,
    mi_option_pagemap_commit = 39,
    mi_option_page_commit_on_demand = 40,
    mi_option_page_max_reclaim = 41,
    mi_option_page_cross_thread_max_reclaim = 42,
    /// Transparent huge pages: 0 disables, 1 allows, 2 also avoids splitting
    /// on purge. Linux defaults to 2, Android to 0. An explicit minimal purge
    /// size overrides the purge policy.
    mi_option_allow_thp = 43,
    mi_option_arena_purge_min_size = 44,
    mi_option_arena_max_object_size = 45,
    mi_option_arena_is_numa_local = 46,
    mi_option_stats_merge_on_collect = 47,
    mi_option_profile_alloc_interval = 48,
    mi_option_profile_inuse_interval = 49,
    mi_option_profile_time_interval = 50,
    mi_option_profile_sample_rate = 51,
    /// Bytes allocated/freed between thread-heap stats merges (default 4 MiB).
    /// Zero disables threshold-based merging; smaller values update parent
    /// statistics sooner at the cost of more frequent merges.
    mi_option_stats_merge_threshold = 52,
    mi_option_arena_purge_immediate_size = 53,
    /// Memory tagging mode (default 1). Effective only in a native MTE build
    /// on supported hardware/OS; setting this option does not enable MI_MTE.
    /// Linux modes: 2 = synchronous, 3 = asynchronous, 4 = preferred checks.
    mi_option_mte = 54,
    /// Reallocation threshold in KiB for reserving OS memory for later growth.
    /// Zero disables this policy.
    mi_option_remap_threshold = 55,
    /// Allow OS allocations to grow into adjacent virtual address space.
    mi_option_os_extend = 56,
}

impl mi_option_t {
    /// Upstream V3.6 spelling of [`Self::mi_option_guarded_precise`].
    /// The old enum variant remains available, including through glob imports.
    #[allow(non_upper_case_globals)]
    pub const mi_option_unsafe_guarded_precise: Self = Self::mi_option_guarded_precise;

    /// Current upstream spelling of the deprecated option at ID 31.
    #[allow(non_upper_case_globals)]
    pub const mi_option_deprecated_unsafe_guarded_precise: Self = Self::mi_option_guarded_precise;

    /// Deprecated upstream alias for [`Self::mi_option_arena_purge_min_size`].
    #[allow(non_upper_case_globals)]
    pub const mi_option_minimal_purge_size: Self = Self::mi_option_arena_purge_min_size;

    /// Upstream legacy spelling of [`Self::mi_option_allow_large_os_pages`].
    #[allow(non_upper_case_globals)]
    pub const mi_option_large_os_pages: Self = Self::mi_option_allow_large_os_pages;

    /// Upstream legacy spelling of [`Self::mi_option_arena_eager_commit`].
    #[allow(non_upper_case_globals)]
    pub const mi_option_eager_region_commit: Self = Self::mi_option_arena_eager_commit;

    /// Upstream legacy spelling of [`Self::mi_option_purge_decommits`].
    #[allow(non_upper_case_globals)]
    pub const mi_option_reset_decommits: Self = Self::mi_option_purge_decommits;

    /// Upstream legacy spelling of [`Self::mi_option_purge_delay`].
    #[allow(non_upper_case_globals)]
    pub const mi_option_reset_delay: Self = Self::mi_option_purge_delay;

    /// Upstream legacy spelling of [`Self::mi_option_disallow_os_alloc`].
    #[allow(non_upper_case_globals)]
    pub const mi_option_limit_os_alloc: Self = Self::mi_option_disallow_os_alloc;

    /// Compatibility alias for the former Rust binding name.
    #[allow(non_upper_case_globals)]
    pub const mi_option_collect_merges_stats: Self = Self::mi_option_stats_merge_on_collect;
}

// ── Heap area (for visiting blocks) ─────────────────────────────────────────

#[repr(C)]
pub struct mi_heap_area_t {
    pub blocks: *mut c_void,
    pub reserved: size_t,
    pub committed: size_t,
    pub used: size_t,
    pub block_size: size_t,
    pub full_block_size: size_t,
    pub reserved1: *mut c_void,
}

// ── Callback types ──────────────────────────────────────────────────────────

pub type mi_output_fun = unsafe extern "C" fn(msg: *const c_char, arg: *mut c_void);
pub type mi_error_fun = unsafe extern "C" fn(err: c_int, arg: *mut c_void);
pub type mi_deferred_free_fun = unsafe extern "C" fn(force: bool, heartbeat: u64, arg: *mut c_void);
/// Receives a null data pointer when the profiler has no free hook.
/// Otherwise use [`mi_profiler_sample_data_t::payload`] for the writable extent.
/// Profiler callbacks must not unwind or delete or destroy heaps.
pub type mi_profiler_on_alloc_fun = unsafe extern "C" fn(
    profiler: *mut mi_profiler_t,
    profiler_data: *mut mi_profiler_sample_data_t,
    ptr: *mut c_void,
    requested_size: size_t,
    bytes_sample_rate: size_t,
    bytes_since_last_sample: u64,
    heap: *mut mi_heap_t,
) -> size_t;
/// May run on another thread. Only read bytes initialized by the allocation
/// hook. Heap deletion waits for outstanding free callbacks, so callbacks
/// must not delete or destroy heaps.
pub type mi_profiler_on_free_fun = unsafe extern "C" fn(
    profiler: *mut mi_profiler_t,
    profiler_data: *mut mi_profiler_sample_data_t,
    ptr: *mut c_void,
    heap: *mut mi_heap_t,
);
pub type mi_profiler_on_snapshot_fun = unsafe extern "C" fn(profiler: *mut mi_profiler_t);
/// Page accounting event reported by [`mi_profiler_on_page_fun`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum mi_on_page_event_t {
    /// A fresh page is requested. The page pointer is null.
    MI_ON_PAGE_RESERVE = 0,
    /// A page is acquired or its committed size increased.
    MI_ON_PAGE_ACQUIRE = 1,
    /// A page is released or its old committed size is replaced.
    MI_ON_PAGE_RELEASE = 2,
}

/// Reports a heap page event, possibly concurrently and while sampling is
/// stopped. Balance acquisitions against releases. A false return can veto
/// a fresh page reservation or acquisition. Releases, page transfers and
/// accounting for an in-place grow ignore the return value.
/// Acquire and release sizes exclude uncommitted reservations. In-place
/// growth releases the old size and acquires the new size.
///
/// The callback may allocate from other heaps. It must avoid allocating from
/// or freeing to the profiled heap on the calling thread, and must not unwind.
/// A non-null page pointer is valid only for the callback.
pub type mi_profiler_on_page_fun = unsafe extern "C" fn(
    profiler: *mut mi_profiler_t,
    event: mi_on_page_event_t,
    page_full_size: size_t,
    block_size: size_t,
    page: *const mi_page_t,
    heap: *mut mi_heap_t,
) -> bool;
pub type mi_block_visit_fun = unsafe extern "C" fn(
    heap: *const mi_heap_t,
    area: *const mi_heap_area_t,
    block: *mut c_void,
    block_size: size_t,
    arg: *mut c_void,
) -> bool;
pub type mi_heap_visit_fun = unsafe extern "C" fn(heap: *mut mi_heap_t, arg: *mut c_void) -> bool;
/// Experimental backing-memory callback for [`mi_manage_memory`]. A commit
/// must make the range accessible and report whether it is zeroed. Return
/// false on failure. Never unwind or recursively enter the allocator.
pub type mi_commit_fun_t = unsafe extern "C" fn(
    commit: bool,
    start: *mut c_void,
    size: size_t,
    is_zero: *mut bool,
    user_arg: *mut c_void,
) -> bool;

// ── Profiling ───────────────────────────────────────────────────────────────

/// Maximum layout declared by `mimalloc-profile.h`.
///
/// Actual callback records can be shorter. Never form a reference to the
/// entire struct or array from a callback pointer. Use [`Self::payload`].
#[repr(C)]
pub struct mi_profiler_sample_data_t {
    pub user_data_size: size_t,
    pub user_data: [*mut c_void; MI_PROFILE_SAMPLE_DATA_MAX_SIZE / size_of::<*mut c_void>()],
}

impl mi_profiler_sample_data_t {
    /// Return the possibly uninitialized payload for this callback, or
    /// `None` if no data record was supplied. Native capacity is rounded to
    /// pointer size and can differ from the requested sample data size.
    ///
    /// # Safety
    /// Pass null or the live data pointer supplied by mimalloc. Only access
    /// the result during this callback, respecting aliasing and initialization.
    #[inline]
    pub unsafe fn payload(
        data: *mut Self,
    ) -> Option<core::ptr::NonNull<[core::mem::MaybeUninit<u8>]>> {
        let data = core::ptr::NonNull::new(data)?;
        // SAFETY: The size prefix is always initialized. The backing record
        // ends after this many payload bytes, possibly at the payload start.
        unsafe {
            let len = data.cast::<size_t>().read();
            let start = data
                .cast::<core::mem::MaybeUninit<u8>>()
                .add(core::mem::offset_of!(Self, user_data));
            Some(core::ptr::NonNull::slice_from_raw_parts(start, len))
        }
    }
}

/// Experimental mimalloc profiling hook table. Its callbacks must not
/// delete or destroy heaps, including by dropping an owning Rust handle.
#[repr(C)]
pub struct mi_profiler_t {
    pub version: size_t,
    /// Optional NUL-terminated name that stays live through detachment.
    pub name: *const c_char,
    pub reserved: *mut c_void,
    pub sample_data_size: size_t,
    pub initial_sample_rate: size_t,
    /// Use a deterministic sample rate in place of Poisson sampling.
    pub use_fixed_sample_rate: bool,
    pub on_alloc: Option<mi_profiler_on_alloc_fun>,
    pub on_free: Option<mi_profiler_on_free_fun>,
    pub reserved1: *mut c_void,
    pub on_snapshot: Option<mi_profiler_on_snapshot_fun>,
    pub on_page: Option<mi_profiler_on_page_fun>,
    pub reserved3: *mut c_void,
}

impl Default for mi_profiler_t {
    fn default() -> Self {
        Self {
            version: MI_PROFILE_VERSION,
            name: core::ptr::null(),
            reserved: core::ptr::null_mut(),
            sample_data_size: 0,
            initial_sample_rate: 0,
            use_fixed_sample_rate: false,
            on_alloc: None,
            on_free: None,
            reserved1: core::ptr::null_mut(),
            on_snapshot: None,
            on_page: None,
            reserved3: core::ptr::null_mut(),
        }
    }
}

// ── Standard malloc interface ───────────────────────────────────────────────

unsafe extern "C" {
    pub fn mi_malloc(size: size_t) -> *mut c_void;
    pub fn mi_calloc(count: size_t, size: size_t) -> *mut c_void;
    pub fn mi_realloc(p: *mut c_void, newsize: size_t) -> *mut c_void;
    /// Consumes a live allocation even on failure. Do not reuse or free
    /// `p` after this call, including when the result is null.
    pub fn mi_reallocf(p: *mut c_void, newsize: size_t) -> *mut c_void;
    pub fn mi_free(p: *mut c_void);
    pub fn mi_strdup(s: *const c_char) -> *mut c_char;
    /// Read up to `n` accessible bytes or the first NUL. Free with [`mi_free`].
    pub fn mi_strndup(s: *const c_char, n: size_t) -> *mut c_char;
    /// Pass a NUL-terminated path and either a writable platform-sized
    /// realpath buffer or null. Only free a result allocated by mimalloc.
    #[cfg(not(target_os = "wasi"))]
    pub fn mi_realpath(fname: *const c_char, resolved_name: *mut c_char) -> *mut c_char;
}

// ── Extended allocation ─────────────────────────────────────────────────────

unsafe extern "C" {
    pub fn mi_malloc_small(size: size_t) -> *mut c_void;
    pub fn mi_zalloc_small(size: size_t) -> *mut c_void;
    pub fn mi_wmalloc_small(wsize: size_t) -> *mut c_void;
    pub fn mi_wzalloc_small(wsize: size_t) -> *mut c_void;
    pub fn mi_zalloc(size: size_t) -> *mut c_void;
    /// Allocate `size` bytes with a best-effort reservation for in-place growth
    /// up to the total size `reserve`. Use `mi_usable_size` for accessible bytes.
    pub fn mi_malloc_reserve(size: size_t, reserve: size_t) -> *mut c_void;
    /// As [`mi_malloc_reserve`], with the requested bytes zero-initialized.
    pub fn mi_zalloc_reserve(size: size_t, reserve: size_t) -> *mut c_void;
    pub fn mi_mallocn(count: size_t, size: size_t) -> *mut c_void;
    pub fn mi_reallocn(p: *mut c_void, count: size_t, size: size_t) -> *mut c_void;
    /// Resize in place, returning null on failure without freeing or moving `p`.
    pub fn mi_expand(p: *mut c_void, newsize: size_t) -> *mut c_void;
    /// Only valid for null or blocks originally allocated with zero initialization.
    pub fn mi_rezalloc(p: *mut c_void, newsize: size_t) -> *mut c_void;
    /// As `mi_rezalloc`, with checked multiplication of `count` and `size`.
    pub fn mi_recalloc(p: *mut c_void, count: size_t, size: size_t) -> *mut c_void;
    /// Zero-initialized reallocation retaining the original power-of-two alignment.
    pub fn mi_rezalloc_aligned(p: *mut c_void, newsize: size_t, alignment: size_t) -> *mut c_void;
    pub fn mi_usable_size(p: *const c_void) -> size_t;
    /// Total allocator block size, including any padding or alignment overhead.
    /// Pass null or a live allocation. Use `mi_usable_size` for accessible bytes.
    pub fn mi_allocated_size(p: *const c_void) -> size_t;
    /// Snapshot of the allocation page's current owner, or zero for null,
    /// detached or abandoned pages. Not a Rust `ThreadId` or an ownership lock.
    /// A non-null pointer must be a live mimalloc allocation; its owner can change.
    /// QSBR-enabled host adapters may retain the previous owner on abandonment.
    pub fn mi_thread_id_of(p: *const c_void) -> size_t;
    pub fn mi_good_size(size: size_t) -> size_t;
    /// Free with the original requested size.
    ///
    /// # Safety
    /// `p` must be null or a live mimalloc allocation, and `size` must be the
    /// size used for the allocation. Debug builds assert the size fits; a
    /// mismatched size on a real pointer is an allocator contract violation.
    pub fn mi_free_size(p: *mut c_void, size: size_t);
    /// C23 sized free. Non-null `p` must have been allocated with exactly `size`
    /// and ordinary alignment. For aligned allocations use `mi_free_aligned_sized`.
    ///
    /// # Safety
    /// [`mi_free_size`]'s requirements apply; a non-null pointer with an
    /// incorrect size or non-ordinary alignment is undefined behavior in
    /// release builds.
    pub fn mi_free_sized(p: *mut c_void, size: size_t);
    /// C23 aligned sized free; note alignment precedes size, unlike
    /// `mi_free_size_aligned`. Both must match the original allocation.
    ///
    /// # Safety
    /// [`mi_free_sized`]'s requirements apply, with `alignment` also required
    /// to match the allocation's alignment.
    pub fn mi_free_aligned_sized(p: *mut c_void, alignment: size_t, size: size_t);
    /// Free a small-page allocation, skipping the page-size dispatch.
    ///
    /// # Safety
    /// `p` must be null or a live allocation on a small page; freeing a
    /// non-small or non-mimalloc pointer is undefined behavior.
    pub fn mi_free_small(p: *mut c_void);
    /// As `mi_free_small`, additionally requiring a non-null pointer.
    ///
    /// # Safety
    /// [`mi_free_small`]'s requirements apply; `p` must additionally be
    /// non-null (upstream asserts this even in debug builds).
    pub fn mi_free_small_nonnull(p: *mut c_void);
    /// The non-null allocation must be on a small page still owned by the calling thread.
    /// Allocation on this thread alone does not prove current page ownership.
    ///
    /// # Safety
    /// [`mi_free_small`]'s requirements apply, and the owning page must
    /// belong to the calling thread's context at the time of the call.
    pub fn mi_free_small_local(p: *mut c_void);
    /// As `mi_free_small_local`, additionally requiring a non-null pointer.
    ///
    /// # Safety
    /// [`mi_free_small_local`]'s requirements apply; `p` must additionally
    /// be non-null.
    pub fn mi_free_small_local_nonnull(p: *mut c_void);
    /// Free with the original requested size and alignment.
    ///
    /// # Safety
    /// `p` must be null or a live mimalloc allocation whose size and
    /// alignment match the call exactly; small allocations with a larger
    /// alignment route through the generic free (matching upstream), so only
    /// the arguments' correctness is the caller's responsibility.
    pub fn mi_free_size_aligned(p: *mut c_void, size: size_t, alignment: size_t);
    /// Free a block with its original requested size and alignment.
    ///
    /// # Safety
    /// The requirements of [`mi_free_size_aligned`] apply.
    pub fn mi_free_sized_aligned(p: *mut c_void, size: size_t, alignment: size_t);
    /// Free an aligned allocation by its alignment alone.
    ///
    /// # Safety
    /// `p` must be null or a live mimalloc allocation allocated with exactly
    /// `alignment`; upstream ignores the value in release builds.
    pub fn mi_free_aligned(p: *mut c_void, alignment: size_t);
}

// Old extent is explicit so the input can come from an ordinary allocation.
unsafe extern "C" {
    /// Preserve up to `oldsize` bytes and zero the rest of the requested result.
    /// On failure, the original allocation remains live.
    ///
    /// # Safety
    /// `p` must be null or a live, exclusively owned mimalloc block. Pass the
    /// prefix length to preserve in `oldsize` and use the returned pointer
    /// after success. Any uninitialized bytes retained in the prefix stay
    /// uninitialized.
    pub fn mi_rezalloc_sized(p: *mut c_void, oldsize: size_t, newsize: size_t) -> *mut c_void;
    /// Use element counts with [`mi_rezalloc_sized`]. A new count overflow
    /// returns null and preserves the input block.
    pub fn mi_recalloc_sized(
        p: *mut c_void,
        oldcount: size_t,
        newcount: size_t,
        size: size_t,
    ) -> *mut c_void;
    /// As [`mi_rezalloc_sized`], with power-of-two alignment.
    pub fn mi_rezalloc_aligned_sized(
        p: *mut c_void,
        oldsize: size_t,
        newsize: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// As [`mi_rezalloc_sized`], with power-of-two alignment at `p + offset`.
    pub fn mi_rezalloc_aligned_at_sized(
        p: *mut c_void,
        oldsize: size_t,
        newsize: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// As [`mi_recalloc_sized`], with power-of-two alignment.
    pub fn mi_recalloc_aligned_sized(
        p: *mut c_void,
        oldcount: size_t,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// As [`mi_recalloc_sized`], with power-of-two alignment at `p + offset`.
    pub fn mi_recalloc_aligned_at_sized(
        p: *mut c_void,
        oldcount: size_t,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;

    /// As [`mi_rezalloc_sized`], using the supplied heap.
    pub fn mi_heap_rezalloc_sized(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        oldsize: size_t,
        newsize: size_t,
    ) -> *mut c_void;
    /// As [`mi_recalloc_sized`], using the supplied heap.
    pub fn mi_heap_recalloc_sized(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        oldcount: size_t,
        newcount: size_t,
        size: size_t,
    ) -> *mut c_void;
    /// As [`mi_rezalloc_aligned_sized`], using the supplied heap.
    pub fn mi_heap_rezalloc_aligned_sized(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        oldsize: size_t,
        newsize: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// As [`mi_rezalloc_aligned_at_sized`], using the supplied heap.
    pub fn mi_heap_rezalloc_aligned_at_sized(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        oldsize: size_t,
        newsize: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// As [`mi_recalloc_aligned_sized`], using the supplied heap.
    pub fn mi_heap_recalloc_aligned_sized(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        oldcount: size_t,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// As [`mi_recalloc_aligned_at_sized`], using the supplied heap.
    pub fn mi_heap_recalloc_aligned_at_sized(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        oldcount: size_t,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;

    /// As [`mi_rezalloc_sized`], using the supplied thread heap.
    pub fn mi_theap_rezalloc_sized(
        theap: *mut mi_theap_t,
        p: *mut c_void,
        oldsize: size_t,
        newsize: size_t,
    ) -> *mut c_void;
    /// As [`mi_rezalloc_aligned_sized`], using the supplied thread heap.
    pub fn mi_theap_rezalloc_aligned_sized(
        theap: *mut mi_theap_t,
        p: *mut c_void,
        oldsize: size_t,
        newsize: size_t,
        alignment: size_t,
    ) -> *mut c_void;
}

// ── Allocation with usable-size outputs ─────────────────────────────────────
unsafe extern "C" {
    pub fn mi_umalloc(size: size_t, usable_size: *mut size_t) -> *mut c_void;
    pub fn mi_uzalloc(size: size_t, usable_size: *mut size_t) -> *mut c_void;
    pub fn mi_ucalloc(count: size_t, size: size_t, usable_size: *mut size_t) -> *mut c_void;
    pub fn mi_umalloc_small(size: size_t, usable_size: *mut size_t) -> *mut c_void;
    pub fn mi_uzalloc_small(size: size_t, usable_size: *mut size_t) -> *mut c_void;
    pub fn mi_umalloc_aligned(
        size: size_t,
        alignment: size_t,
        usable_size: *mut size_t,
    ) -> *mut c_void;
    pub fn mi_uzalloc_aligned(
        size: size_t,
        alignment: size_t,
        usable_size: *mut size_t,
    ) -> *mut c_void;
    /// Resize a live allocation or allocate for null. Failure preserves the old block.
    pub fn mi_urealloc(
        p: *mut c_void,
        newsize: size_t,
        usable_size_pre: *mut size_t,
        usable_size_post: *mut size_t,
    ) -> *mut c_void;
    /// As `mi_urealloc`, with a nonzero power-of-two output alignment.
    pub fn mi_urealloc_aligned(
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
        usable_size_pre: *mut size_t,
        usable_size_post: *mut size_t,
    ) -> *mut c_void;
    /// Report usable size before freeing a live allocation. Null reports zero.
    pub fn mi_ufree(p: *mut c_void, usable_size: *mut size_t);
}

/// Convert a byte size to a mimalloc machine-word count.
///
/// Unlike the upstream C macro `(size + word - 1) / word`, which wraps for
/// sizes above `SIZE_MAX - word + 1`, `div_ceil` cannot overflow. Such sizes
/// are rejected by every caller (the helpers gate on
/// [`MI_SMALL_SIZE_MAX`]), so results differ only at nonsensical inputs
/// where the Rust value is the mathematically correct one.
#[inline]
pub const fn mi_wsize_from_size(size: size_t) -> size_t {
    size.div_ceil(core::mem::size_of::<size_t>())
}

/// Allocate when the size is statically known by the caller.
///
/// This mirrors mimalloc's inline `mi_malloc_csize` helper.
///
/// # Safety
/// The returned pointer must be checked for null and freed with a compatible
/// mimalloc free API. The caller is responsible for honoring raw allocation
/// pointer aliasing and lifetime rules.
#[inline]
pub unsafe fn mi_malloc_csize(size: size_t) -> *mut c_void {
    if size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_wmalloc_small(mi_wsize_from_size(size)) }
    } else {
        unsafe { mi_malloc(size) }
    }
}

/// Allocate zeroed memory when the size is statically known by the caller.
///
/// This mirrors mimalloc's inline `mi_zalloc_csize` helper.
///
/// # Safety
/// The returned pointer must be checked for null and freed with a compatible
/// mimalloc free API. The caller is responsible for honoring raw allocation
/// pointer aliasing and lifetime rules.
#[inline]
pub unsafe fn mi_zalloc_csize(size: size_t) -> *mut c_void {
    if size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_wzalloc_small(mi_wsize_from_size(size)) }
    } else {
        unsafe { mi_zalloc(size) }
    }
}

/// Free an allocation when the size is statically known by the caller.
///
/// This mirrors mimalloc's inline `mi_free_csize` helper.
///
/// # Safety
///
/// `p` must be null or a valid mimalloc allocation, and `size` must be the
/// allocation size used for the corresponding allocation. Small allocations
/// must not be over-aligned; use [`mi_free_csize_aligned`] for aligned allocations.
#[inline]
pub unsafe fn mi_free_csize(p: *mut c_void, size: size_t) {
    if size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_free_small(p) };
    } else {
        unsafe { mi_free(p) };
    }
}

/// Free a non-null allocation when the size is statically known by the caller.
///
/// This mirrors mimalloc's inline `mi_free_csize_nonnull` helper.
///
/// # Safety
///
/// `p` must be a non-null valid mimalloc allocation, and `size` must be the
/// allocation size used for the corresponding allocation. Small allocations
/// must not be over-aligned; use [`mi_free_csize_aligned_nonnull`] for aligned allocations.
#[inline]
pub unsafe fn mi_free_csize_nonnull(p: *mut c_void, size: size_t) {
    if size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_free_small_nonnull(p) };
    } else {
        unsafe { mi_free(p) };
    }
}

/// Free an allocation when its size and alignment are statically known.
///
/// This mirrors mimalloc's inline `mi_free_csize_aligned` helper. Over-aligned
/// small allocations must use the general free path, which this helper selects
/// when `alignment > size`.
///
/// # Safety
/// `p` must be null or a valid mimalloc allocation. `size` and `alignment`
/// must match the corresponding allocation contract.
#[inline]
pub unsafe fn mi_free_csize_aligned(p: *mut c_void, size: size_t, alignment: size_t) {
    if alignment <= size && size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_free_small(p) };
    } else {
        unsafe { mi_free(p) };
    }
}

/// Free a non-null allocation when its size and alignment are statically known.
///
/// This mirrors mimalloc's inline `mi_free_csize_aligned_nonnull` helper.
///
/// # Safety
/// `p` must be a non-null valid mimalloc allocation. `size` and `alignment`
/// must match the corresponding allocation contract.
#[inline]
pub unsafe fn mi_free_csize_aligned_nonnull(p: *mut c_void, size: size_t, alignment: size_t) {
    if alignment <= size && size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_free_small_nonnull(p) };
    } else {
        unsafe { mi_free(p) };
    }
}

// ── Aligned allocation ──────────────────────────────────────────────────────

unsafe extern "C" {
    pub fn mi_malloc_aligned(size: size_t, alignment: size_t) -> *mut c_void;
    pub fn mi_zalloc_aligned(size: size_t, alignment: size_t) -> *mut c_void;
    pub fn mi_calloc_aligned(count: size_t, size: size_t, alignment: size_t) -> *mut c_void;
    pub fn mi_realloc_aligned(p: *mut c_void, newsize: size_t, alignment: size_t) -> *mut c_void;
}

// ── Offset-aligned allocation (payload after an in-block header) ───────────

unsafe extern "C" {
    /// Allocate with the byte at `offset` guaranteed `alignment`-aligned.
    /// Useful when a block stores an inline header before the aligned payload.
    pub fn mi_malloc_aligned_at(size: size_t, alignment: size_t, offset: size_t) -> *mut c_void;
    pub fn mi_zalloc_aligned_at(size: size_t, alignment: size_t, offset: size_t) -> *mut c_void;
    pub fn mi_calloc_aligned_at(
        count: size_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// As `mi_realloc_aligned`, keeping the byte at `offset` aligned.
    pub fn mi_realloc_aligned_at(
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// Only valid for null or originally zero-initialized blocks.
    pub fn mi_rezalloc_aligned_at(
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// As `mi_rezalloc_aligned_at`, with checked multiplication of `newcount`
    /// and `size`.
    pub fn mi_recalloc_aligned_at(
        p: *mut c_void,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
}

// ── Process & thread lifecycle ──────────────────────────────────────────────

unsafe extern "C" {
    pub fn mi_collect(force: bool);
    /// Explicit process initialization for hosts that control allocator startup.
    pub fn mi_process_init();
    /// Final process teardown. Only for the embedding runtime after all
    /// allocator users and callbacks have stopped, including TLS destructors.
    pub fn mi_process_done();
    /// Initialize the current thread's allocation context.
    pub fn mi_thread_init();
    /// End allocator use on the current thread. Invalidate all cached
    /// contexts first and ensure no later use, including from destructors.
    pub fn mi_thread_done();
    pub fn mi_thread_set_in_threadpool();
    pub fn mi_version() -> c_int;
    pub fn mi_is_redirected() -> bool;
    /// Print process diagnostics to the registered output destination.
    pub fn mi_process_info_print();
    pub fn mi_process_info_print_out(out: Option<mi_output_fun>, arg: *mut c_void);
    pub fn mi_process_info(
        elapsed_msecs: *mut size_t,
        user_msecs: *mut size_t,
        system_msecs: *mut size_t,
        current_rss: *mut size_t,
        peak_rss: *mut size_t,
        current_commit: *mut size_t,
        peak_commit: *mut size_t,
        page_faults: *mut size_t,
    );
}

// ── Heaps ───────────────────────────────────────────────────────────────────

unsafe extern "C" {
    /// Create a first-class heap, returning null on allocation or TLS failure.
    /// Release a successful result through [`mi_heap_delete`] or [`mi_heap_destroy`].
    ///
    /// # Safety
    /// The returned handle may be shared across threads (first-class heaps
    /// accept allocations from any thread), but deleting/destroying it must
    /// exclude every concurrent use, including cached thread-local views.
    pub fn mi_heap_new() -> *mut mi_heap_t;
    /// Experimental QSBR constructor from `mimalloc/qsbr.h`.
    ///
    /// Ordinary builds have no QSBR runtime adapter: this reports ENOSYS and
    /// returns null. Enabling QSBR requires host-defined C metadata and hooks
    /// embedded in the single-source build. It delays page release, not block
    /// reuse, and does not make freed Rust objects readable. Protected heaps
    /// reject `mi_heap_delete`; destroy them only after every reader and mutator
    /// has stopped. The last free on a delayed abandoned page can initialize
    /// the receiving thread's context; do not free these allocations from late
    /// TLS destructors after mimalloc thread shutdown. There is deliberately
    /// no owning `Heap` wrapper for them.
    pub fn mi_heap_new_qsbr() -> *mut mi_heap_t;
    /// Delete the heap, moving its live blocks to the main heap.
    ///
    /// # Safety
    /// `heap` must be a live, non-null handle with no concurrent access and
    /// no cached thread-local context views anywhere. The main heap is
    /// unaffected by this call (deleting it is a no-op there). All pointers
    /// allocated from the heap remain valid and frees on any thread keep
    /// working, but the handle itself is invalid afterwards. Never call this
    /// or [`mi_heap_destroy`] from a profiler callback. Deletion waits for
    /// in-flight sampled frees before releasing heap metadata.
    pub fn mi_heap_delete(heap: *mut mi_heap_t);
    /// Release the calling thread's context and permanently disable its heap
    /// allocations. Existing blocks remain valid and may be freed on any thread.
    /// Discard all cached contexts for this heap on the caller before calling.
    /// Main heaps ignore this operation. Keep the heap alive during the call.
    pub fn mi_thread_heap_release(heap: *mut mi_heap_t);
    /// Destroy the heap, freeing its live blocks.
    ///
    /// # Safety
    /// [`mi_heap_delete`]'s requirements apply, and every pointer allocated
    /// from the heap becomes dangling the moment the call returns: nothing
    /// may read, write or free them afterwards. Main heaps are unaffected.
    pub fn mi_heap_destroy(heap: *mut mi_heap_t);
    /// Collect the caller's context if present. No new context is created
    /// for this heap solely to perform collection.
    pub fn mi_heap_collect(heap: *mut mi_heap_t, force: bool);
    pub fn mi_heap_main() -> *mut mi_heap_t;
    pub fn mi_heap_of(p: *const c_void) -> *mut mi_heap_t;
    pub fn mi_heap_contains(heap: *const mi_heap_t, p: *const c_void) -> bool;
    pub fn mi_any_heap_contains(p: *const c_void) -> bool;
    /// Test whether the address is in a mimalloc heap region. This does not
    /// establish that it points to the start of a live allocation.
    #[deprecated(note = "use `mi_any_heap_contains`")]
    pub fn mi_is_in_heap_region(p: *const c_void) -> bool;
    /// Call only while no thread accesses the heap (including its allocations).
    pub fn mi_heap_set_numa_affinity(heap: *mut mi_heap_t, numa_node: c_int);
    /// Atomically preserve up to 1 MiB of each block from debug-pattern filling.
    /// This does not preserve freed objects: free-list metadata can overwrite them.
    /// `heap` must be a live non-null handle. Obtain the main handle with `mi_heap_main`.
    pub fn mi_heap_set_debug_fill_preserve(heap: *mut mi_heap_t, preserve: size_t);
    /// Never returns null. On initialization failure or after thread teardown,
    /// returns an empty context whose allocations fail. Owner-thread use only.
    pub fn mi_heap_theap(heap: *mut mi_heap_t) -> *mut mi_theap_t;
    /// Obtain the calling thread's context for a live heap.
    /// See [`mi_heap_theap`] for the lifetime and empty-context contract.
    pub fn mi_heap_get_theap(heap: *mut mi_heap_t) -> *mut mi_theap_t;
    /// Get the parent heap of a live thread context, or null for an empty
    /// context. The returned heap belongs to mimalloc.
    ///
    /// # Safety
    /// `theap` must be a valid context on its owning thread. Keep the context
    /// and its heap alive while using the returned pointer.
    pub fn mi_theap_get_heap(theap: *const mi_theap_t) -> *mut mi_heap_t;

    pub fn mi_heap_malloc(heap: *mut mi_heap_t, size: size_t) -> *mut c_void;
    pub fn mi_heap_zalloc(heap: *mut mi_heap_t, size: size_t) -> *mut c_void;
    /// As [`mi_malloc_reserve`], using the supplied live heap.
    pub fn mi_heap_malloc_reserve(
        heap: *mut mi_heap_t,
        size: size_t,
        reserve: size_t,
    ) -> *mut c_void;
    /// As [`mi_zalloc_reserve`], using the supplied live heap.
    pub fn mi_heap_zalloc_reserve(
        heap: *mut mi_heap_t,
        size: size_t,
        reserve: size_t,
    ) -> *mut c_void;
    pub fn mi_heap_calloc(heap: *mut mi_heap_t, count: size_t, size: size_t) -> *mut c_void;
    pub fn mi_heap_mallocn(heap: *mut mi_heap_t, count: size_t, size: size_t) -> *mut c_void;
    /// `size` must not exceed [`MI_SMALL_SIZE_MAX`]; no extra alignment is implied.
    pub fn mi_heap_malloc_small(heap: *mut mi_heap_t, size: size_t) -> *mut c_void;
    /// As `mi_heap_malloc_small`, zero-initializing the returned block.
    pub fn mi_heap_zalloc_small(heap: *mut mi_heap_t, size: size_t) -> *mut c_void;
    pub fn mi_heap_realloc(heap: *mut mi_heap_t, p: *mut c_void, newsize: size_t) -> *mut c_void;
    /// As [`mi_reallocf`], on the original heap. Failure also consumes `p`.
    pub fn mi_heap_reallocf(heap: *mut mi_heap_t, p: *mut c_void, newsize: size_t) -> *mut c_void;
    /// Copy a NUL-terminated string into this heap.
    pub fn mi_heap_strdup(heap: *mut mi_heap_t, s: *const c_char) -> *mut c_char;
    /// As [`mi_strndup`], allocating from this heap.
    pub fn mi_heap_strndup(heap: *mut mi_heap_t, s: *const c_char, n: size_t) -> *mut c_char;
    /// As [`mi_realpath`], allocating from this heap when the output is null.
    #[cfg(not(target_os = "wasi"))]
    pub fn mi_heap_realpath(
        heap: *mut mi_heap_t,
        fname: *const c_char,
        resolved_name: *mut c_char,
    ) -> *mut c_char;
    /// Experimental utilization hint for a live allocation. Use only
    /// while the owning page and its allocation queue are quiescent.
    pub fn mi_unsafe_heap_page_is_under_utilized(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        perc_threshold: size_t,
    ) -> bool;
    pub fn mi_heap_reallocn(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        count: size_t,
        size: size_t,
    ) -> *mut c_void;
    /// Only valid for null or blocks originally allocated with zero initialization.
    pub fn mi_heap_rezalloc(heap: *mut mi_heap_t, p: *mut c_void, newsize: size_t) -> *mut c_void;
    /// As `mi_heap_rezalloc`, with checked multiplication of `count` and `size`.
    pub fn mi_heap_recalloc(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        count: size_t,
        size: size_t,
    ) -> *mut c_void;
    pub fn mi_heap_malloc_aligned(
        heap: *mut mi_heap_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    pub fn mi_heap_zalloc_aligned(
        heap: *mut mi_heap_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    pub fn mi_heap_realloc_aligned(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// Checked zeroed array allocation; `alignment` must be a nonzero power of two.
    pub fn mi_heap_calloc_aligned(
        heap: *mut mi_heap_t,
        count: size_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// Only valid for null or zero-initialized blocks with the given alignment.
    pub fn mi_heap_rezalloc_aligned(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// As `mi_heap_rezalloc_aligned`, with checked multiplication of `count` and `size`.
    pub fn mi_heap_recalloc_aligned(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        count: size_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;

    /// Allocate from this heap with the byte at `offset` `alignment`-aligned.
    pub fn mi_heap_malloc_aligned_at(
        heap: *mut mi_heap_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    pub fn mi_heap_zalloc_aligned_at(
        heap: *mut mi_heap_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    pub fn mi_heap_calloc_aligned_at(
        heap: *mut mi_heap_t,
        count: size_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// As `mi_heap_realloc_aligned`, keeping the byte at `offset` aligned.
    pub fn mi_heap_realloc_aligned_at(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// Only valid for null or originally zero-initialized blocks.
    pub fn mi_heap_rezalloc_aligned_at(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    /// As `mi_heap_rezalloc_aligned_at`, with checked multiplication of
    /// `newcount` and `size`.
    pub fn mi_heap_recalloc_aligned_at(
        heap: *mut mi_heap_t,
        p: *mut c_void,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
}

// ── Thread-local heaps ──────────────────────────────────────────────────────

unsafe extern "C" {
    /// The returned handle belongs to the calling thread; do not send it to another thread.
    pub fn mi_theap_get_default() -> *mut mi_theap_t;
    pub fn mi_theap_set_default(theap: *mut mi_theap_t) -> *mut mi_theap_t;
    /// Configure guarded sampling on this thread context when compiled in.
    /// Rate zero disables it. A zero seed selects a random starting point.
    pub fn mi_theap_guarded_set_sample_rate(
        theap: *mut mi_theap_t,
        sample_rate: size_t,
        seed: size_t,
    );
    /// Limit guarded allocations to the inclusive byte-size range.
    pub fn mi_theap_guarded_set_size_bound(theap: *mut mi_theap_t, min: size_t, max: size_t);
    pub fn mi_theap_collect(theap: *mut mi_theap_t, force: bool);
    /// Owner-thread only. Abandons pages while preserving live allocations and
    /// the parent heap. Invalidates this handle and every cached `ThreadHeap`
    /// alias; reacquire a context through `mi_heap_theap` before reuse. Upstream
    /// retains the current thread's main context as a special case.
    pub fn mi_theap_delete(theap: *mut mi_theap_t);
    /// Abandon pages, preserving live allocations and this context for reuse.
    /// The owner must be the caller or quiescent outside mimalloc. Exclude
    /// concurrent heap/context deletion and keep the parent heap alive.
    pub fn mi_theap_quiescent_abandon(theap: *mut mi_theap_t);
    pub fn mi_theap_calloc(theap: *mut mi_theap_t, count: size_t, size: size_t) -> *mut c_void;
    pub fn mi_theap_malloc_aligned(
        theap: *mut mi_theap_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    pub fn mi_theap_zalloc_aligned(
        theap: *mut mi_theap_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// Owner-thread aligned reallocation. On failure, non-null `p` stays valid.
    /// `alignment` must be a nonzero power of two; keep the context initialized.
    pub fn mi_theap_realloc_aligned(
        theap: *mut mi_theap_t,
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// As `mi_theap_realloc_aligned`, for null or originally zero-initialized
    /// blocks only. Preserves existing contents and zeroes growth.
    pub fn mi_theap_rezalloc_aligned(
        theap: *mut mi_theap_t,
        p: *mut c_void,
        newsize: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    pub fn mi_theap_realloc(theap: *mut mi_theap_t, p: *mut c_void, newsize: size_t)
    -> *mut c_void;
    /// Only valid for blocks originally allocated with zero initialization.
    pub fn mi_theap_rezalloc(
        theap: *mut mi_theap_t,
        p: *mut c_void,
        newsize: size_t,
    ) -> *mut c_void;
    pub fn mi_theap_malloc(theap: *mut mi_theap_t, size: size_t) -> *mut c_void;
    pub fn mi_theap_zalloc(theap: *mut mi_theap_t, size: size_t) -> *mut c_void;
    pub fn mi_theap_malloc_small(theap: *mut mi_theap_t, size: size_t) -> *mut c_void;
    pub fn mi_theap_zalloc_small(theap: *mut mi_theap_t, size: size_t) -> *mut c_void;
    pub fn mi_theap_wmalloc_small(theap: *mut mi_theap_t, wsize: size_t) -> *mut c_void;
    pub fn mi_theap_wzalloc_small(theap: *mut mi_theap_t, wsize: size_t) -> *mut c_void;

    /// C++-semantics allocation APIs. An installed C++ new-handler may throw;
    /// callers must not allow foreign exceptions to cross into Rust.
    pub fn mi_theap_alloc_new(theap: *mut mi_theap_t, size: size_t) -> *mut c_void;
    pub fn mi_theap_alloc_new_n(theap: *mut mi_theap_t, count: size_t, size: size_t)
    -> *mut c_void;
    pub fn mi_theap_alloc_new_nothrow(theap: *mut mi_theap_t, size: size_t) -> *mut c_void;
}

/// Allocate from a thread-local heap when the size is statically known.
///
/// This mirrors mimalloc's inline `mi_theap_malloc_csize` helper.
///
/// # Safety
/// `theap` must be non-null and valid for the calling thread. The returned
/// pointer must be checked for null and freed with a compatible mimalloc free
/// API.
#[inline]
pub unsafe fn mi_theap_malloc_csize(theap: *mut mi_theap_t, size: size_t) -> *mut c_void {
    if size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_theap_wmalloc_small(theap, mi_wsize_from_size(size)) }
    } else {
        unsafe { mi_theap_malloc(theap, size) }
    }
}

/// Allocate zeroed memory from a thread-local heap when the size is statically known.
///
/// This mirrors mimalloc's inline `mi_theap_zalloc_csize` helper.
///
/// # Safety
/// `theap` must be non-null and valid for the calling thread. The returned
/// pointer must be checked for null and freed with a compatible mimalloc free
/// API.
#[inline]
pub unsafe fn mi_theap_zalloc_csize(theap: *mut mi_theap_t, size: size_t) -> *mut c_void {
    if size <= MI_SMALL_SIZE_MAX {
        unsafe { mi_theap_wzalloc_small(theap, mi_wsize_from_size(size)) }
    } else {
        unsafe { mi_theap_zalloc(theap, size) }
    }
}

// ── Arena management ────────────────────────────────────────────────────────

unsafe extern "C" {
    /// Reserve huge OS pages across NUMA nodes. The timeout is in milliseconds.
    pub fn mi_reserve_huge_os_pages_interleave(
        pages: size_t,
        numa_nodes: size_t,
        timeout_msecs: size_t,
    ) -> c_int;
    /// Reserve huge OS pages on the specified NUMA node.
    pub fn mi_reserve_huge_os_pages_at(
        pages: size_t,
        numa_node: c_int,
        timeout_msecs: size_t,
    ) -> c_int;
    /// As [`mi_reserve_huge_os_pages_at`], with optional exclusivity.
    /// A non-null output must be writable for one arena identifier.
    pub fn mi_reserve_huge_os_pages_at_ex(
        pages: size_t,
        numa_node: c_int,
        timeout_msecs: size_t,
        exclusive: bool,
        arena_id: *mut mi_arena_id_t,
    ) -> c_int;
    /// Reserve non-exclusive native memory. Zero indicates success.
    pub fn mi_reserve_os_memory(size: size_t, commit: bool, allow_large: bool) -> c_int;
    pub fn mi_reserve_os_memory_ex(
        size: size_t,
        commit: bool,
        allow_large: bool,
        exclusive: bool,
        arena_id: *mut mi_arena_id_t,
    ) -> c_int;
    /// Transfer an exclusively owned OS region to the allocator. Its backing
    /// must outlive the arena, and all commitment, pinning, and zeroing flags
    /// must be accurate. Unpinned regions must support native memory operations.
    pub fn mi_manage_os_memory(
        start: *mut c_void,
        size: size_t,
        is_committed: bool,
        is_pinned: bool,
        is_zero: bool,
        numa_node: c_int,
    ) -> bool;
    /// As [`mi_manage_os_memory`], with optional exclusive use. A non-null
    /// output must be writable for one arena identifier.
    pub fn mi_manage_os_memory_ex(
        start: *mut c_void,
        size: size_t,
        is_committed: bool,
        is_pinned: bool,
        is_zero: bool,
        numa_node: c_int,
        exclusive: bool,
        arena_id: *mut mi_arena_id_t,
    ) -> bool;
    /// As [`mi_manage_os_memory_ex`], with an experimental commit callback.
    /// Its code and state must stay valid for concurrent calls throughout
    /// the arena's lifetime. Do not unwind across the C boundary.
    pub fn mi_manage_memory(
        start: *mut c_void,
        size: size_t,
        is_committed: bool,
        is_pinned: bool,
        is_zero: bool,
        numa_node: c_int,
        exclusive: bool,
        commit_fun: Option<mi_commit_fun_t>,
        commit_fun_arg: *mut c_void,
        arena_id: *mut mi_arena_id_t,
    ) -> bool;
    pub fn mi_arena_min_alignment() -> size_t;
    pub fn mi_arena_min_size() -> size_t;
    pub fn mi_arena_max_object_size() -> size_t;
    /// Query the arena's reserved region, including allocator metadata.
    /// `arena_id` must be valid; `size` may be null or writable for one size_t.
    pub fn mi_arena_area(arena_id: mi_arena_id_t, size: *mut size_t) -> *mut c_void;
    /// Test address membership without reading the pointed-to memory.
    /// `arena_id` must be valid; `p` need not be an allocated block.
    pub fn mi_arena_contains(arena_id: mi_arena_id_t, p: *const c_void) -> bool;
    /// Print the main heap's arena layout. Pauses arena purging temporarily.
    /// Use on a quiescent allocator, outside callbacks. Concurrent activity
    /// can make the diagnostic output inconsistent.
    pub fn mi_arenas_print();
    /// Same diagnostic and restrictions as [`mi_arenas_print`].
    pub fn mi_debug_show_arenas();
    pub fn mi_arenas_purge();
    pub fn mi_heap_new_in_arena(arena_id: mi_arena_id_t) -> *mut mi_heap_t;
}

// ── Options ─────────────────────────────────────────────────────────────────

unsafe extern "C" {
    pub fn mi_option_is_enabled(option: mi_option_t) -> bool;
    pub fn mi_option_enable(option: mi_option_t);
    pub fn mi_option_disable(option: mi_option_t);
    pub fn mi_option_get(option: mi_option_t) -> c_long;
    pub fn mi_option_get_size(option: mi_option_t) -> size_t;
    pub fn mi_option_set(option: mi_option_t, value: c_long);
    pub fn mi_option_get_clamp(option: mi_option_t, min: c_long, max: c_long) -> c_long;
    pub fn mi_option_set_default(option: mi_option_t, value: c_long);
    pub fn mi_option_set_enabled(option: mi_option_t, enable: bool);
    pub fn mi_option_set_enabled_default(option: mi_option_t, enable: bool);
    /// Print current options to the registered output destination.
    pub fn mi_options_print();
    pub fn mi_options_print_out(out: Option<mi_output_fun>, arg: *mut c_void);
}

// ── Process-wide callbacks ─────────────────────────────────────────────────

unsafe extern "C" {
    /// Install an error callback; `None` restores the default handler.
    ///
    /// Register only while no other thread can report allocator errors. The
    /// callback and `arg` must outlive registration and all in-flight calls.
    /// Callbacks may run concurrently and must not unwind into C.
    pub fn mi_register_error(callback: Option<mi_error_fun>, arg: *mut c_void);
    /// Install an output callback; registration can immediately flush buffered
    /// output. `None` restores stderr. Register with no concurrent output or
    /// registration, keep callback state alive, and never unwind into C.
    pub fn mi_register_output(callback: Option<mi_output_fun>, arg: *mut c_void);
    /// Register a deferred-free callback, or `None` to unregister it. Exclude
    /// concurrent allocator activity during registration. The callback must
    /// support concurrent calls, retain valid state, and must not unwind.
    pub fn mi_register_deferred_free(callback: Option<mi_deferred_free_fun>, arg: *mut c_void);
}

// ── Experimental profiling ─────────────────────────────────────────────────

unsafe extern "C" {
    /// Attach and stop the profiler, or detach all profilers for a null pointer.
    /// Free callbacks cover samples from this attachment generation.
    /// Attach a page callback before the heap's first allocation and keep it
    /// attached until deletion or destruction to balance acquire and release.
    ///
    /// # Safety
    /// Use a live heap and a valid [`MI_PROFILE_VERSION`] table. Keep the table,
    /// name and callback state live and immutable until detachment and callback
    /// quiescence, except for reserved state managed by mimalloc. Exclude
    /// concurrent registration changes involving the same profiler or target.
    pub fn mi_heap_profile(heap: *mut mi_heap_t, profiler: *mut mi_profiler_t) -> bool;
    /// Detach this heap's matching profiler, or all profilers if null.
    /// Detachment does not wait for in-flight callbacks.
    pub fn mi_heap_profile_detach(heap: *mut mi_heap_t, profiler: *mut mi_profiler_t) -> bool;
    pub fn mi_heap_profile_disable(heap: *mut mi_heap_t);
    /// Register on the subprocess and its eligible heaps. A null pointer
    /// detaches all profilers. See [`mi_heap_profile`] for the table contract.
    pub fn mi_subproc_profile(subproc_id: mi_subproc_id_t, profiler: *mut mi_profiler_t) -> bool;
    /// Detach just this profiler from the subprocess and its heaps, or all
    /// profilers if null. The caller must still quiesce callbacks.
    pub fn mi_subproc_profile_detach(
        subproc_id: mi_subproc_id_t,
        profiler: *mut mi_profiler_t,
    ) -> bool;
    pub fn mi_profile(profiler: *mut mi_profiler_t) -> bool;
    /// As [`mi_subproc_profile_detach`], for the main subprocess.
    pub fn mi_profile_detach(profiler: *mut mi_profiler_t) -> bool;
    /// Start sampling. Returns whether the profiler was already running —
    /// this is **not** a success flag; starting an already-running profiler
    /// returns early with `true` and changes nothing.
    pub fn mi_profiler_start(profiler: *mut mi_profiler_t) -> bool;
    /// Stop allocation sampling, returning the previous running state.
    /// Free callbacks continue for sampled blocks until the profiler is detached.
    pub fn mi_profiler_stop(profiler: *mut mi_profiler_t) -> bool;
    /// Invokes the snapshot callback; callback state must remain alive and must not unwind.
    pub fn mi_profiler_snapshot(profiler: *mut mi_profiler_t);
    /// Creates an experimental pprof profiler. The file name is a NUL-terminated
    /// string. Stop and detach the profiler, then free all sampled allocations
    /// and quiesce its callbacks before deleting it.
    pub fn mi_pprof_profiler_new(
        initial_threshold: size_t,
        base_file_name: *const c_char,
        alloc_interval_size: size_t,
        inuse_interval_size: size_t,
        time_interval_secs: size_t,
    ) -> *mut mi_profiler_t;
    pub fn mi_pprof_profiler_delete(profiler: *mut mi_profiler_t);
    /// Create a Linux USDT profiler and disable automatic USDT activation.
    /// Zero uses the configured default sample rate. Returns null when USDT
    /// support is unavailable or allocation fails.
    pub fn mi_usdt_profiler_new(sample_rate: size_t) -> *mut mi_profiler_t;
    /// Delete a USDT profiler. Stop, detach and quiesce all callbacks first.
    pub fn mi_usdt_profiler_delete(profiler: *mut mi_profiler_t);
}

// ── POSIX-compatible ────────────────────────────────────────────────────────

unsafe extern "C" {
    /// Checked free. A mimalloc pointer must still be live and exclusively owned.
    pub fn mi_cfree(p: *mut c_void) -> bool;
    /// Microsoft-compatible [`mi_expand`], setting errno on failure.
    pub fn mi__expand(p: *mut c_void, newsize: size_t) -> *mut c_void;
    pub fn mi_malloc_good_size(size: size_t) -> size_t;
    /// Allocate with OS page alignment.
    pub fn mi_valloc(size: size_t) -> *mut c_void;
    /// Allocate with OS page alignment and round the size up to a page.
    pub fn mi_pvalloc(size: size_t) -> *mut c_void;
    /// C11 argument order. Pass a nonzero power-of-two alignment first.
    pub fn mi_aligned_alloc(alignment: size_t, size: size_t) -> *mut c_void;
    /// Checked product. A failure preserves the old allocation.
    pub fn mi_reallocarray(p: *mut c_void, count: size_t, size: size_t) -> *mut c_void;
    /// Pass a writable pointer to a pointer (`void **`) containing null or
    /// a live allocation. On success updates the slot. Zero total frees the
    /// old block and clears the slot. Errors preserve the slot.
    pub fn mi_reallocarr(ptrp: *mut c_void, count: size_t, size: size_t) -> c_int;
    /// For null or an originally zero-initialized aligned block. Zeroes
    /// growth beyond the previous usable capacity.
    pub fn mi_aligned_recalloc(
        p: *mut c_void,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
    ) -> *mut c_void;
    /// As [`mi_aligned_recalloc`] with the alignment applied at a byte offset.
    pub fn mi_aligned_offset_recalloc(
        p: *mut c_void,
        newcount: size_t,
        size: size_t,
        alignment: size_t,
        offset: size_t,
    ) -> *mut c_void;
    pub fn mi_posix_memalign(p: *mut *mut c_void, alignment: size_t, size: size_t) -> c_int;
    pub fn mi_memalign(alignment: size_t, size: size_t) -> *mut c_void;
    pub fn mi_malloc_size(p: *const c_void) -> size_t;
    pub fn mi_malloc_usable_size(p: *const c_void) -> size_t;
}

// ── Statistics ──────────────────────────────────────────────────────────────

unsafe extern "C" {
    pub fn mi_stats_get_json(buf_size: size_t, buf: *mut c_char) -> *mut c_char;
    pub fn mi_stats_print_out(out: Option<mi_output_fun>, arg: *mut c_void);
    /// Merge the calling thread's main-heap counters into the subprocess.
    /// This legacy entry point does not clear process-wide statistics.
    pub fn mi_stats_reset();
    /// Compatibility export with the same behavior as [`mi_stats_reset`].
    #[deprecated(note = "use mi_stats_reset or the explicit heap statistics merge APIs")]
    pub fn mi_stats_merge();
    /// Native block size for a statistics bin, or zero when out of range.
    pub fn mi_stats_get_bin_size(bin: size_t) -> size_t;
    pub fn mi_heap_stats_get_json(
        heap: *mut mi_heap_t,
        buf_size: size_t,
        buf: *mut c_char,
    ) -> *mut c_char;
    pub fn mi_heap_stats_print_out(
        heap: *mut mi_heap_t,
        out: Option<mi_output_fun>,
        arg: *mut c_void,
    );
    /// Merge accumulated heap statistics into its subprocess and clear the
    /// heap counters. The heap handle must remain live for the call.
    pub fn mi_heap_stats_merge_to_subproc(heap: *mut mi_heap_t);
    /// Aggregate subprocess statistics as JSON. Free the returned string
    /// with `mi_free` when the caller passes a null buffer. A non-null
    /// buffer must be writable for `buf_size` bytes.
    pub fn mi_subproc_stats_get_json(
        subproc_id: mi_subproc_id_t,
        buf_size: size_t,
        buf: *mut c_char,
    ) -> *mut c_char;
    /// Print aggregated subprocess statistics through the supplied callback.
    pub fn mi_subproc_stats_print_out(
        subproc_id: mi_subproc_id_t,
        out: Option<mi_output_fun>,
        arg: *mut c_void,
    );
    /// Print statistics for each heap and the subprocess separately. The
    /// callback must not reenter operations that acquire the subprocess's
    /// heap-list lock, including heap creation, deletion or visitation.
    pub fn mi_subproc_heap_stats_print_out(
        subproc_id: mi_subproc_id_t,
        out: Option<mi_output_fun>,
        arg: *mut c_void,
    );
    pub fn mi_theap_stats_merge_to_heap(theap: *mut mi_theap_t);
}

// ── Subprocesses ────────────────────────────────────────────────────────────

unsafe extern "C" {
    /// The initial subprocess containing the main thread's heaps.
    pub fn mi_subproc_main() -> mi_subproc_id_t;
    /// The subprocess that owns the calling thread.
    pub fn mi_subproc_current() -> mi_subproc_id_t;
    /// Create a new subprocess. Call `mi_subproc_add_current_thread` on a
    /// freshly created thread before it allocates.
    pub fn mi_subproc_new() -> mi_subproc_id_t;
    /// Destroy a subprocess created with `mi_subproc_new`, including its
    /// main heap, pages and arenas. All threads must be quiescent and no
    /// heap handles, allocations or arena identifiers may be used afterwards.
    pub fn mi_subproc_destroy(subproc: mi_subproc_id_t);
    /// Attach the calling thread to `subproc`. Call right after thread creation,
    /// before the thread allocates.
    pub fn mi_subproc_add_current_thread(subproc: mi_subproc_id_t);
    /// Visit all heaps of `subproc`. Return `false` from `visitor` to stop
    /// early. Only valid while subprocess threads are quiescent. The visitor
    /// may create or delete heaps. Heaps created during the walk may be skipped.
    ///
    /// `visitor` must be non-null: upstream dereferences it unconditionally
    /// and every subprocess owns at least its main heap, so [`None`]
    /// always crashes the process. Unlike [`mi_heap_visit_blocks`], a null
    /// visitor is not a supported no-op here.
    pub fn mi_subproc_visit_heaps(
        subproc: mi_subproc_id_t,
        visitor: Option<mi_heap_visit_fun>,
        arg: *mut c_void,
    ) -> bool;
}

// ── Heap block visitors ─────────────────────────────────────────────────────

unsafe extern "C" {
    /// Visit the live blocks of `heap`. With `visit_blocks`, the visitor also
    /// receives each block; otherwise it is called once per heap area. Other
    /// threads must avoid allocating in or freeing from `heap` during the walk.
    /// The visitor may allocate and free, and must keep the visited heap alive.
    /// Mutation may change which blocks in directly OS-backed pages are visited.
    pub fn mi_heap_visit_blocks(
        heap: *mut mi_heap_t,
        visit_blocks: bool,
        visitor: Option<mi_block_visit_fun>,
        arg: *mut c_void,
    ) -> bool;
    /// Visit only the abandoned pages of `heap`, under the same visitor and
    /// concurrency rules as [`mi_heap_visit_blocks`].
    pub fn mi_heap_visit_abandoned_blocks(
        heap: *mut mi_heap_t,
        visit_blocks: bool,
        visitor: Option<mi_block_visit_fun>,
        arg: *mut c_void,
    ) -> bool;
    /// Visit the live blocks of a cached thread-local context. Owner-thread
    /// or quiescent-context use only, like the other `mi_theap_*` APIs.
    ///
    /// A null visitor returns `false`. The visitor may allocate or free while
    /// keeping the context and its parent heap alive.
    pub fn mi_theap_visit_blocks(
        theap: *const mi_theap_t,
        visit_blocks: bool,
        visitor: Option<mi_block_visit_fun>,
        arg: *mut c_void,
    ) -> bool;
}
