//! Stats, options, version, and process information APIs.

use crate::{MiMalloc, MiString, ordinary_alloc_covers};
use core::ffi::{CStr, c_void};
use core::ptr::NonNull;

/// Mark the current thread as part of a thread pool for mimalloc.
///
/// This is a safe wrapper around mimalloc V3's `mi_thread_set_in_threadpool`.
/// The upstream API takes no pointers, only updates the current thread's
/// mimalloc thread-local state, and is intended to be called by custom
/// thread-pool worker threads. Repeated calls keep the same threadpool marker.
#[inline]
pub fn set_current_thread_in_threadpool() {
    unsafe { rustfs_mimalloc_sys::mi_thread_set_in_threadpool() }
}

/// Process memory information returned by [`MiMalloc::process_info`].
///
/// Memory sizes are in bytes. The peak values are at least the corresponding
/// current values in each snapshot.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessInfo {
    pub elapsed_msecs: usize,
    pub user_msecs: usize,
    pub system_msecs: usize,
    /// Resident set size. Linux reads `/proc/self/statm` when available.
    pub current_rss: usize,
    pub peak_rss: usize,
    /// Process memory charge. macOS uses the physical footprint when available.
    /// Linux estimates the value from memory committed by mimalloc.
    pub current_commit: usize,
    pub peak_commit: usize,
    pub page_faults: usize,
}

impl MiMalloc {
    /// Whether the linked allocator supports allocation profiling.
    ///
    /// Returns false with the sys crate's `no_profile` feature, including when
    /// another dependency enables it through Cargo feature unification.
    /// Statistics, error/output callbacks, and security checks are independent.
    #[inline]
    pub const fn profiling_enabled() -> bool {
        rustfs_mimalloc_sys::MI_PROFILE_ENABLED
    }

    /// mimalloc version as `major * 10000 + minor * 100 + patch`.
    #[inline]
    pub fn version() -> i32 {
        unsafe { rustfs_mimalloc_sys::mi_version() }
    }

    /// Collect the calling thread's default allocation context, or purge the
    /// main subprocess arenas when the thread has no initialized context.
    ///
    /// This does not collect every worker or guarantee a process-wide RSS drop.
    #[inline]
    pub fn collect(force: bool) {
        unsafe { rustfs_mimalloc_sys::mi_collect(force) }
    }

    /// Immediately purge pending arena ranges in the main subprocess.
    ///
    /// This can issue operating-system memory calls and may add latency. It is
    /// useful for idle services that need to release delayed arena purges.
    #[inline]
    pub fn arenas_purge() {
        unsafe { rustfs_mimalloc_sys::mi_arenas_purge() }
    }

    /// Usable size of an allocated block (may be larger than requested).
    ///
    /// # Safety
    /// `ptr` must have been allocated by mimalloc.
    #[inline]
    pub unsafe fn usable_size(ptr: *const u8) -> usize {
        unsafe { rustfs_mimalloc_sys::mi_usable_size(ptr as *const c_void) }
    }

    /// Return the total allocator block size, including padding and alignment overhead.
    ///
    /// # Safety
    /// Pass null or a live mimalloc allocation. Only [Self::usable_size]
    /// describes the bytes accessible from the pointer.
    #[inline]
    pub unsafe fn allocated_size(ptr: *const u8) -> usize {
        unsafe { rustfs_mimalloc_sys::mi_allocated_size(ptr.cast()) }
    }

    /// Allocate and return the usable byte capacity in the same native call.
    ///
    /// # Safety
    /// Free successful allocations with a compatible mimalloc free function.
    /// The returned bytes must be initialized before reading.
    #[inline]
    pub unsafe fn malloc_with_usable_size(size: usize) -> Option<(NonNull<u8>, usize)> {
        let mut usable = 0;
        let ptr = unsafe { rustfs_mimalloc_sys::mi_umalloc(size, &mut usable) };
        NonNull::new(ptr.cast()).map(|ptr| (ptr, usable))
    }

    /// Allocate zeroed memory and return the usable byte capacity.
    ///
    /// # Safety
    /// Free successful allocations with a compatible mimalloc free function.
    /// Only the first `size` bytes are guaranteed to be initialized.
    #[inline]
    pub unsafe fn zalloc_with_usable_size(size: usize) -> Option<(NonNull<u8>, usize)> {
        let mut usable = 0;
        let ptr = unsafe { rustfs_mimalloc_sys::mi_uzalloc(size, &mut usable) };
        NonNull::new(ptr.cast()).map(|ptr| (ptr, usable))
    }

    /// Resize a block with the requested alignment and return its new usable capacity.
    /// The block must belong to the current default heap. Failure leaves it valid.
    /// When ordinary reallocation satisfies the alignment, it also returns
    /// the usable capacity without a separate size lookup.
    ///
    /// # Safety
    /// Pass null or a live, exclusively owned mimalloc block and a nonzero
    /// power-of-two alignment. On success use the returned pointer in place of
    /// the old pointer. Initialize newly allocated bytes before reading them.
    #[inline]
    pub unsafe fn realloc_aligned_with_usable_size(
        ptr: *mut u8,
        new_size: usize,
        alignment: usize,
    ) -> Option<(NonNull<u8>, usize)> {
        let mut usable = 0;
        let ptr = unsafe {
            // Offset allocations can be misaligned even at word granularity.
            if ordinary_alloc_covers(alignment, new_size)
                && alignment.is_power_of_two()
                && ptr.addr() & (alignment - 1) == 0
            {
                rustfs_mimalloc_sys::mi_urealloc(
                    ptr.cast(),
                    new_size,
                    core::ptr::null_mut(),
                    &mut usable,
                )
            } else {
                rustfs_mimalloc_sys::mi_urealloc_aligned(
                    ptr.cast(),
                    new_size,
                    alignment,
                    core::ptr::null_mut(),
                    &mut usable,
                )
            }
        };
        NonNull::new(ptr.cast()).map(|ptr| (ptr, usable))
    }

    /// Snapshot of the allocation page's current mimalloc owner identifier.
    ///
    /// Returns zero for null, abandoned or detached pages. The value is not a
    /// Rust `ThreadId` and does not authorize local-only frees: page ownership
    /// can change after the query.
    /// Experimental QSBR adapters can retain a previous owner for abandoned
    /// pages; ordinary builds have no such adapter.
    ///
    /// # Safety
    /// `ptr` must be null or a live mimalloc allocation. Keep the allocation and
    /// its heap alive throughout the call; exclude concurrent destruction.
    #[inline]
    pub unsafe fn thread_id_of(ptr: *const u8) -> usize {
        unsafe { rustfs_mimalloc_sys::mi_thread_id_of(ptr.cast()) }
    }

    /// Allocation size class for a requested byte count, useful for capacity planning.
    /// This is a hint; it does not allocate memory or increase an existing allocation.
    #[inline]
    pub fn good_size(size: usize) -> usize {
        unsafe { rustfs_mimalloc_sys::mi_good_size(size) }
    }

    /// Resize a block without moving it. Eligible single-block pages can grow
    /// beyond their current usable capacity when native in-place growth succeeds.
    ///
    /// Returns `ptr` on success or null on failure. Failure leaves the original
    /// allocation valid.
    /// This does not initialize newly exposed bytes.
    ///
    /// # Safety
    /// `ptr` must be null or a live mimalloc allocation exclusively owned by
    /// the caller. Preserve its alignment and use the resized allocation's
    /// size if freeing it with a sized free API.
    #[inline]
    pub unsafe fn expand(ptr: *mut u8, new_size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_expand(ptr.cast(), new_size).cast() }
    }

    /// Allocate `size` uninitialized bytes with a best-effort reservation for
    /// growth to `reserve` bytes total. Only the initial allocation is usable
    /// until it is successfully grown. Returns null on allocation failure.
    ///
    /// # Safety
    /// Initialize bytes before reading them and free the result with `mi_free`.
    #[inline]
    pub unsafe fn malloc_reserve(size: usize, reserve: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_malloc_reserve(size, reserve).cast() }
    }

    /// As [`Self::malloc_reserve`], with the requested bytes zero-initialized.
    ///
    /// # Safety
    /// Free the result with `mi_free`. Only the requested bytes are initialized.
    #[inline]
    pub unsafe fn zalloc_reserve(size: usize, reserve: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_zalloc_reserve(size, reserve).cast() }
    }

    /// Reallocate a zero-initialized block, zeroing any added capacity.
    ///
    /// # Safety
    /// `ptr` must be null or a live, exclusively owned mimalloc allocation that
    /// was originally zero-initialized. For an over-aligned block use
    /// [`Self::rezalloc_aligned`]. Check the result for null: failure preserves
    /// the original block; success invalidates the old pointer. Free with `mi_free`.
    #[inline]
    pub unsafe fn rezalloc(ptr: *mut u8, new_size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_rezalloc(ptr.cast(), new_size).cast() }
    }

    /// Resize a live block and zero bytes beyond the saved prefix.
    /// Returns null on failure and leaves the original block live.
    ///
    /// Pair this with [`Self::malloc_reserve`] when a buffer has a known
    /// growth limit. Growth may commit fresh zeroed pages in place.
    ///
    /// ```
    /// use rustfs_mimalloc::MiMalloc;
    /// use rustfs_mimalloc_sys::mi_free;
    ///
    /// const INITIAL: usize = 512 * 1024;
    /// const GROWN: usize = 2 * 1024 * 1024;
    /// const LIMIT: usize = 4 * 1024 * 1024;
    ///
    /// // SAFETY: Initialize the preserved prefix, grow through the same heap,
    /// // and free whichever pointer remains live.
    /// unsafe {
    ///     let original = MiMalloc::malloc_reserve(INITIAL, LIMIT);
    ///     assert!(!original.is_null());
    ///     original.write_bytes(0x5a, INITIAL);
    ///     let grown = MiMalloc::rezalloc_sized(original, INITIAL, GROWN);
    ///     if grown.is_null() {
    ///         mi_free(original.cast());
    ///         panic!("buffer growth failed");
    ///     }
    ///     assert_eq!(grown.read(), 0x5a);
    ///     assert_eq!(grown.add(INITIAL).read(), 0);
    ///     assert_eq!(grown.add(GROWN - 1).read(), 0);
    ///     mi_free(grown.cast());
    /// }
    /// ```
    ///
    /// # Safety
    /// Pass null or a live, exclusively owned mimalloc block. Set `old_size`
    /// to the prefix length to preserve. Retained uninitialized bytes stay
    /// uninitialized. Use the returned pointer after success and free it
    /// with `mi_free`.
    #[inline]
    pub unsafe fn rezalloc_sized(ptr: *mut u8, old_size: usize, new_size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_rezalloc_sized(ptr.cast(), old_size, new_size).cast() }
    }

    /// As [Self::rezalloc_sized], with a nonzero power-of-two alignment.
    ///
    /// # Safety
    /// The ownership and initialization requirements of
    /// [Self::rezalloc_sized] apply.
    #[inline]
    pub unsafe fn rezalloc_aligned_sized(
        ptr: *mut u8,
        old_size: usize,
        new_size: usize,
        alignment: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_rezalloc_aligned_sized(
                ptr.cast(),
                old_size,
                new_size,
                alignment,
            )
            .cast()
        }
    }

    /// Reallocate zero-initialized memory while retaining its alignment.
    ///
    /// # Safety
    /// [`Self::rezalloc`]'s ownership and initialization requirements apply.
    /// `alignment` must be a nonzero power of two matching the original block.
    #[inline]
    pub unsafe fn rezalloc_aligned(ptr: *mut u8, new_size: usize, alignment: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_rezalloc_aligned(ptr.cast(), new_size, alignment).cast() }
    }

    /// Convert a byte size to a mimalloc machine-word count.
    ///
    /// This mirrors mimalloc's `mi_wsize_from_size` helper for the word-size
    /// small allocation fast paths.
    #[inline]
    pub const fn wsize_from_size(size: usize) -> usize {
        rustfs_mimalloc_sys::mi_wsize_from_size(size)
    }

    /// Allocate a mimalloc block when the allocation size is known.
    ///
    /// For small sizes this uses mimalloc's word-size small-allocation fast path.
    ///
    /// # Safety
    /// The returned raw pointer must be checked for null and eventually freed
    /// with a compatible mimalloc free API.
    #[inline]
    pub unsafe fn malloc_csize(size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_malloc_csize(size) as *mut u8 }
    }

    /// Allocate a zeroed mimalloc block when the allocation size is known.
    ///
    /// For small sizes this uses mimalloc's word-size small-allocation fast path.
    ///
    /// # Safety
    /// The returned raw pointer must be checked for null and eventually freed
    /// with a compatible mimalloc free API.
    #[inline]
    pub unsafe fn zalloc_csize(size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_zalloc_csize(size) as *mut u8 }
    }

    /// Allocate a small block by machine-word count.
    ///
    /// # Safety
    /// `wsize` must not exceed [`crate::MI_SMALL_WSIZE_MAX`] and is measured
    /// in `usize` machine words, not bytes. The returned raw
    /// pointer must be checked for null and eventually freed with a compatible
    /// mimalloc free API.
    #[inline]
    pub unsafe fn wmalloc_small(wsize: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_wmalloc_small(wsize) as *mut u8 }
    }

    /// Allocate a zeroed small block by machine-word count.
    ///
    /// # Safety
    /// `wsize` must not exceed [`crate::MI_SMALL_WSIZE_MAX`] and is measured
    /// in `usize` machine words, not bytes. The returned raw
    /// pointer must be checked for null and eventually freed with a compatible
    /// mimalloc free API.
    #[inline]
    pub unsafe fn wzalloc_small(wsize: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_wzalloc_small(wsize) as *mut u8 }
    }

    /// Free a mimalloc block when the allocation size is known.
    ///
    /// For small sizes this uses mimalloc's small-free fast path.
    ///
    /// # Safety
    /// `ptr` must be null or a valid mimalloc allocation, and `size` must be
    /// the allocation size used for the corresponding allocation. For aligned
    /// allocations use [`Self::free_csize_aligned`] instead.
    #[inline]
    pub unsafe fn free_csize(ptr: *mut u8, size: usize) {
        unsafe { rustfs_mimalloc_sys::mi_free_csize(ptr as *mut c_void, size) }
    }

    /// C23 sized free for an allocation with ordinary alignment.
    ///
    /// # Safety
    /// `ptr` must be null or an exclusively owned mimalloc block allocated with
    /// exactly `size`. For aligned allocations use [`Self::free_aligned_sized`].
    #[inline]
    pub unsafe fn free_sized(ptr: *mut u8, size: usize) {
        unsafe { rustfs_mimalloc_sys::mi_free_sized(ptr.cast(), size) }
    }

    /// C23 aligned sized free. Alignment precedes size in this API.
    ///
    /// # Safety
    /// `ptr` must be null or an exclusively owned mimalloc block; `alignment`
    /// and `size` must exactly match the original allocation contract.
    #[inline]
    pub unsafe fn free_aligned_sized(ptr: *mut u8, alignment: usize, size: usize) {
        unsafe { rustfs_mimalloc_sys::mi_free_aligned_sized(ptr.cast(), alignment, size) }
    }

    /// Free a non-null mimalloc block when the allocation size is known.
    ///
    /// For small sizes this uses mimalloc's non-null small-free fast path.
    ///
    /// # Safety
    /// `ptr` must be a valid mimalloc allocation, and `size` must be the
    /// allocation size used for the corresponding allocation. For aligned
    /// allocations use [`Self::free_csize_aligned_nonnull`] instead.
    #[inline]
    pub unsafe fn free_csize_nonnull(ptr: NonNull<u8>, size: usize) {
        unsafe { rustfs_mimalloc_sys::mi_free_csize_nonnull(ptr.as_ptr() as *mut c_void, size) }
    }

    /// Free a mimalloc block when its allocation size and alignment are known.
    ///
    /// For non-over-aligned small allocations this uses mimalloc's small-free
    /// fast path. Over-aligned allocations use the general free path.
    ///
    /// # Safety
    /// `ptr` must be null or a valid mimalloc allocation. `size` and
    /// `alignment` must match the corresponding allocation contract.
    #[inline]
    pub unsafe fn free_csize_aligned(ptr: *mut u8, size: usize, alignment: usize) {
        unsafe { rustfs_mimalloc_sys::mi_free_csize_aligned(ptr as *mut c_void, size, alignment) }
    }

    /// Free a non-null mimalloc block when its allocation size and alignment are known.
    ///
    /// # Safety
    /// `ptr` must be a valid mimalloc allocation. `size` and `alignment` must
    /// match the corresponding allocation contract.
    #[inline]
    pub unsafe fn free_csize_aligned_nonnull(ptr: NonNull<u8>, size: usize, alignment: usize) {
        unsafe {
            rustfs_mimalloc_sys::mi_free_csize_aligned_nonnull(
                ptr.as_ptr() as *mut c_void,
                size,
                alignment,
            )
        }
    }

    /// Free a small mimalloc block.
    ///
    /// # Safety
    /// `ptr` must be null or a valid mimalloc allocation whose allocation size
    /// is less than or equal to [`crate::MI_SMALL_SIZE_MAX`], obtained through
    /// a small-allocation API. Over-aligned allocations require an aligned free.
    #[inline]
    pub unsafe fn free_small(ptr: *mut u8) {
        unsafe { rustfs_mimalloc_sys::mi_free_small(ptr as *mut c_void) }
    }

    /// Free a non-null small mimalloc block.
    ///
    /// # Safety
    /// `ptr` must be a valid mimalloc allocation whose allocation size is less
    /// than or equal to [`crate::MI_SMALL_SIZE_MAX`], obtained through a
    /// small-allocation API. Over-aligned allocations require an aligned free.
    #[inline]
    pub unsafe fn free_small_nonnull(ptr: NonNull<u8>) {
        unsafe { rustfs_mimalloc_sys::mi_free_small_nonnull(ptr.as_ptr() as *mut c_void) }
    }

    /// Free a small allocation from a page owned by the calling thread.
    ///
    /// # Safety
    /// `ptr` must come from a mimalloc small-allocation API and its page must
    /// still be owned by the calling thread. Allocation on this thread alone
    /// does not establish this: collection or heap deletion can abandon pages.
    /// Do not use this for arbitrary `GlobalAlloc` or cross-thread frees.
    #[inline]
    pub unsafe fn free_small_local_nonnull(ptr: NonNull<u8>) {
        unsafe { rustfs_mimalloc_sys::mi_free_small_local_nonnull(ptr.as_ptr().cast()) }
    }

    /// Free a local small allocation, accepting null as a no-op.
    ///
    /// # Safety
    /// A non-null `ptr` must meet [`Self::free_small_local_nonnull`]'s contract.
    #[inline]
    pub unsafe fn free_small_local(ptr: *mut u8) {
        // Upstream's nullable variant routes null through pointer validation
        // (an error report in debug builds); the non-null variant asserts
        // `p != NULL`. The guard makes null a quiet no-op in every build.
        if let Some(ptr) = NonNull::new(ptr) {
            unsafe { Self::free_small_local_nonnull(ptr) }
        }
    }

    /// Collect process memory information, including OS statistics when available.
    ///
    /// On Linux, the call opens and reads `/proc/self/statm` to obtain current RSS.
    pub fn process_info() -> ProcessInfo {
        let mut info = ProcessInfo::default();
        unsafe {
            rustfs_mimalloc_sys::mi_process_info(
                &mut info.elapsed_msecs,
                &mut info.user_msecs,
                &mut info.system_msecs,
                &mut info.current_rss,
                &mut info.peak_rss,
                &mut info.current_commit,
                &mut info.peak_commit,
                &mut info.page_faults,
            );
        }
        info
    }

    // ── Stats ───────────────────────────────────────────────────────────────

    /// Allocation statistics as JSON. Returns empty string on failure.
    pub fn stats_json() -> String {
        Self::stats_json_owned()
            .map(|json| json.as_c_str().to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Allocation statistics as JSON in a native buffer. Returns `None` on
    /// failure. Borrow or parse the bytes without copying into a Rust string.
    pub fn stats_json_owned() -> Option<MiString> {
        unsafe {
            MiString::from_raw(rustfs_mimalloc_sys::mi_stats_get_json(
                0,
                core::ptr::null_mut(),
            ))
        }
    }

    /// Write JSON statistics into a caller-provided buffer and borrow the result.
    /// Returns `None` if the buffer is empty or too small, or native reporting fails.
    pub fn stats_json_into(buffer: &mut [u8]) -> Option<&CStr> {
        crate::ffi::write_mimalloc_json(buffer, |size, bytes| unsafe {
            rustfs_mimalloc_sys::mi_stats_get_json(size, bytes)
        })
    }

    /// Allocation statistics in mimalloc's human-readable text format.
    pub fn stats_print() -> String {
        crate::ffi::collect_mimalloc_output(|out, arg| unsafe {
            rustfs_mimalloc_sys::mi_stats_print_out(out, arg);
        })
    }

    /// Clear and reuse a caller's byte buffer for text statistics without growing it.
    /// Returns `false` if the output was truncated to the buffer capacity.
    pub fn stats_print_into(buffer: &mut Vec<u8>) -> bool {
        crate::ffi::write_mimalloc_output(buffer, |out, arg| unsafe {
            rustfs_mimalloc_sys::mi_stats_print_out(out, arg);
        })
    }

    /// Merge this thread's main-heap counters into the subprocess.
    /// Despite its historical name this does not erase global totals.
    #[inline]
    pub fn stats_reset() {
        unsafe { rustfs_mimalloc_sys::mi_stats_reset() }
    }

    /// Process memory information in mimalloc's human-readable text format.
    pub fn process_info_print() -> String {
        crate::ffi::collect_mimalloc_output(|out, arg| unsafe {
            rustfs_mimalloc_sys::mi_process_info_print_out(out, arg);
        })
    }

    // ── Options ─────────────────────────────────────────────────────────────

    /// Check if an option is enabled.
    #[inline]
    pub fn option_is_enabled(option: rustfs_mimalloc_sys::mi_option_t) -> bool {
        unsafe { rustfs_mimalloc_sys::mi_option_is_enabled(option) }
    }

    /// Get an option value.
    #[inline]
    pub fn option_get(option: rustfs_mimalloc_sys::mi_option_t) -> rustfs_mimalloc_sys::c_long {
        unsafe { rustfs_mimalloc_sys::mi_option_get(option) }
    }

    /// Get an option value as size (bytes).
    #[inline]
    pub fn option_get_size(option: rustfs_mimalloc_sys::mi_option_t) -> usize {
        unsafe { rustfs_mimalloc_sys::mi_option_get_size(option) }
    }

    /// Set an option value.
    ///
    /// ```rust
    /// use rustfs_mimalloc::MiMalloc;
    /// use rustfs_mimalloc_sys::mi_option_t;
    ///
    /// // Return memory to OS immediately
    /// // At startup, before other threads can access mimalloc.
    /// unsafe { MiMalloc::option_set(mi_option_t::mi_option_purge_delay, 0); }
    /// ```
    ///
    /// # Safety
    /// Upstream option storage is not atomic. Configure options before starting
    /// other threads, or otherwise exclude every concurrent mimalloc access.
    /// Values must preserve active allocation contracts and alignment.
    /// Precise guarded placement is controlled by the native build configuration.
    #[inline]
    pub unsafe fn option_set(
        option: rustfs_mimalloc_sys::mi_option_t,
        value: rustfs_mimalloc_sys::c_long,
    ) {
        unsafe { rustfs_mimalloc_sys::mi_option_set(option, value) }
    }

    /// Enable an option.
    ///
    /// # Safety
    /// Upstream option storage is not atomic. Configure options before starting
    /// other threads, or otherwise exclude every concurrent mimalloc access.
    /// Values must preserve active allocation contracts and alignment.
    /// Precise guarded placement is controlled by the native build configuration.
    #[inline]
    pub unsafe fn option_enable(option: rustfs_mimalloc_sys::mi_option_t) {
        unsafe { rustfs_mimalloc_sys::mi_option_enable(option) }
    }

    /// Disable an option.
    ///
    /// # Safety
    /// Upstream option storage is not atomic. Configure options before starting
    /// other threads, or otherwise exclude every concurrent mimalloc access.
    /// Values must preserve active allocation contracts and alignment.
    /// Precise guarded placement is controlled by the native build configuration.
    #[inline]
    pub unsafe fn option_disable(option: rustfs_mimalloc_sys::mi_option_t) {
        unsafe { rustfs_mimalloc_sys::mi_option_disable(option) }
    }

    /// Set a fallback value without overriding an environment or explicit setting.
    ///
    /// # Safety
    /// Upstream option storage is not atomic. Configure options before starting
    /// other threads, or otherwise exclude every concurrent mimalloc access.
    /// Values must preserve active allocation contracts and alignment.
    /// Precise guarded placement is controlled by the native build configuration.
    #[inline]
    pub unsafe fn option_set_default(
        option: rustfs_mimalloc_sys::mi_option_t,
        value: rustfs_mimalloc_sys::c_long,
    ) {
        unsafe { rustfs_mimalloc_sys::mi_option_set_default(option, value) }
    }

    /// Set whether an option is enabled.
    ///
    /// # Safety
    /// Upstream option storage is not atomic. Configure options before starting
    /// other threads, or otherwise exclude every concurrent mimalloc access.
    /// Values must preserve active allocation contracts and alignment.
    /// Precise guarded placement is controlled by the native build configuration.
    #[inline]
    pub unsafe fn option_set_enabled(option: rustfs_mimalloc_sys::mi_option_t, enabled: bool) {
        unsafe { rustfs_mimalloc_sys::mi_option_set_enabled(option, enabled) }
    }

    /// Set a fallback toggle without overriding an environment or explicit setting.
    ///
    /// # Safety
    /// Upstream option storage is not atomic. Configure options before starting
    /// other threads, or otherwise exclude every concurrent mimalloc access.
    /// Values must preserve active allocation contracts and alignment.
    /// Precise guarded placement is controlled by the native build configuration.
    #[inline]
    pub unsafe fn option_set_enabled_default(
        option: rustfs_mimalloc_sys::mi_option_t,
        enabled: bool,
    ) {
        unsafe { rustfs_mimalloc_sys::mi_option_set_enabled_default(option, enabled) }
    }

    /// Get an option clamped to the inclusive range. Requires `min <= max`.
    #[inline]
    pub fn option_get_clamp(
        option: rustfs_mimalloc_sys::mi_option_t,
        min: rustfs_mimalloc_sys::c_long,
        max: rustfs_mimalloc_sys::c_long,
    ) -> rustfs_mimalloc_sys::c_long {
        assert!(min <= max, "option clamp range is reversed");
        unsafe { rustfs_mimalloc_sys::mi_option_get_clamp(option, min, max) }
    }

    /// Runtime options in mimalloc's human-readable format.
    pub fn options_print() -> String {
        crate::ffi::collect_mimalloc_output(|out, arg| unsafe {
            rustfs_mimalloc_sys::mi_options_print_out(out, arg);
        })
    }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use rustfs_mimalloc_sys::mi_option_t;

    #[test]
    fn version_is_v3() {
        assert_eq!(
            MiMalloc::version(),
            30704,
            "expected the pinned native C version"
        );
    }

    #[test]
    fn reserve_wrappers_preserve_initialized_bytes_on_same_heap_growth() {
        const SIZE: usize = 64 * 1024;
        const GROWN: usize = 256 * 1024;
        const RESERVE: usize = 8 * 1024 * 1024;
        let heap = crate::heap::Heap::new().unwrap();

        // SAFETY: All allocations are freed through mimalloc. Only initialized
        // bytes are read and each block is grown through its original heap.
        unsafe {
            let global = MiMalloc::zalloc_reserve(SIZE, RESERVE);
            let local = heap.malloc_reserve(SIZE, RESERVE);
            assert!(!global.is_null() && !local.is_null());
            assert!(
                core::slice::from_raw_parts(global, SIZE)
                    .iter()
                    .all(|&byte| byte == 0)
            );
            for ptr in [global, local] {
                ptr.write_bytes(0x5A, SIZE);
            }
            let global = MiMalloc::rezalloc_sized(global, SIZE, GROWN);
            let local = heap.rezalloc_sized(local, SIZE, GROWN);
            for ptr in [global, local] {
                assert!(!ptr.is_null());
                let bytes = core::slice::from_raw_parts(ptr, GROWN);
                assert!(bytes[..SIZE].iter().all(|&byte| byte == 0x5A));
                assert!(bytes[SIZE..].iter().all(|&byte| byte == 0));
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            }
            let global = MiMalloc::malloc_reserve(SIZE, RESERVE);
            let local = heap.zalloc_reserve(SIZE, RESERVE);
            assert!(!global.is_null() && !local.is_null());
            assert!(
                core::slice::from_raw_parts(local, SIZE)
                    .iter()
                    .all(|&byte| byte == 0)
            );
            rustfs_mimalloc_sys::mi_free(global.cast());
            rustfs_mimalloc_sys::mi_free(local.cast());
        }
    }

    #[test]
    fn usable_capacity_allocations_preserve_alignment_and_contents() {
        unsafe {
            for allocate in [
                MiMalloc::malloc_with_usable_size,
                MiMalloc::zalloc_with_usable_size,
            ] {
                let (ptr, usable) = allocate(73).unwrap();
                assert!(usable >= 73);
                assert_eq!(usable, MiMalloc::usable_size(ptr.as_ptr()));
                assert!(MiMalloc::allocated_size(ptr.as_ptr()) >= usable);
                rustfs_mimalloc_sys::mi_free(ptr.as_ptr().cast());
            }
            let (ptr, _) = MiMalloc::zalloc_with_usable_size(73).unwrap();
            let ptr = ptr.as_ptr();
            assert!((0..73).all(|index| ptr.add(index).read() == 0));
            ptr.write_bytes(0x5a, 73);
            assert!(MiMalloc::realloc_aligned_with_usable_size(ptr, usize::MAX, 4096).is_none());
            assert!((0..73).all(|index| ptr.add(index).read() == 0x5a));
            let (ptr, usable) =
                MiMalloc::realloc_aligned_with_usable_size(ptr, 8193, 4096).unwrap();
            let ptr = ptr.as_ptr();
            assert_eq!(ptr as usize % 4096, 0);
            assert!(usable >= 8193);
            assert_eq!(usable, MiMalloc::usable_size(ptr));
            assert!(MiMalloc::allocated_size(ptr) >= usable);
            assert!((0..73).all(|index| ptr.add(index).read() == 0x5a));
            let mut freed_usable = 0;
            rustfs_mimalloc_sys::mi_ufree(ptr.cast(), &mut freed_usable);
            assert_eq!(freed_usable, usable);
        }
    }

    #[test]
    fn usable_capacity_realloc_repairs_offset_blocks() {
        for (alignment, displacement) in [(crate::MI_WORD_ALIGN, 1), (16, 8)] {
            // SAFETY: Force a misaligned old address, including a word-aligned
            // input for the 16-byte case. Free only the successful replacement.
            unsafe {
                let (aligned, _) = MiMalloc::realloc_aligned_with_usable_size(
                    core::ptr::null_mut(),
                    513,
                    alignment,
                )
                .unwrap();
                let offset =
                    rustfs_mimalloc_sys::mi_malloc_aligned_at(513, alignment * 2, displacement)
                        .cast::<u8>();
                assert!(!offset.is_null());
                assert_ne!(offset.addr() % alignment, 0);
                for ptr in [aligned.as_ptr(), offset] {
                    ptr.write_bytes(0x5a, 513);
                    let size = MiMalloc::usable_size(ptr);
                    let (resized, usable) =
                        MiMalloc::realloc_aligned_with_usable_size(ptr, size, alignment).unwrap();
                    let resized = resized.as_ptr();
                    assert_eq!(resized.addr() % alignment, 0);
                    assert!(usable >= size);
                    assert_eq!(usable, MiMalloc::usable_size(resized));
                    assert!((0..513).all(|index| resized.add(index).read() == 0x5a));
                    rustfs_mimalloc_sys::mi_free(resized.cast());
                }
            }
        }
    }

    #[test]
    fn c23_sized_free_preserves_the_alignment_argument_order() {
        unsafe {
            MiMalloc::free_sized(core::ptr::null_mut(), 64);
            MiMalloc::free_aligned_sized(core::ptr::null_mut(), 4096, 73);
            for size in [1, 73, 1024, 65536] {
                let ptr = rustfs_mimalloc_sys::mi_malloc(size).cast::<u8>();
                assert!(!ptr.is_null());
                core::ptr::write_bytes(ptr, 0x5a, size);
                MiMalloc::free_sized(ptr, size);
                for alignment in [64, 4096] {
                    let ptr = rustfs_mimalloc_sys::mi_malloc_aligned(size, alignment).cast::<u8>();
                    assert!(!ptr.is_null());
                    assert_eq!(ptr as usize % alignment, 0);
                    core::ptr::write_bytes(ptr, 0xa5, size);
                    MiMalloc::free_aligned_sized(ptr, alignment, size);
                }
            }
        }
    }

    #[test]
    fn expand_failure_preserves_the_original_allocation() {
        unsafe {
            assert!(MiMalloc::expand(core::ptr::null_mut(), 64).is_null());
            let ptr = rustfs_mimalloc_sys::mi_malloc(64).cast::<u8>();
            assert!(!ptr.is_null());
            core::ptr::write_bytes(ptr, 0xA5, 64);
            let capacity = MiMalloc::usable_size(ptr);
            let expanded = MiMalloc::expand(ptr, capacity);
            // MI_PADDING may reject even a resize within existing capacity.
            assert!(expanded.is_null() || expanded == ptr);
            assert!(MiMalloc::expand(ptr, capacity + 1).is_null());
            assert!((0..64).all(|i| *ptr.add(i) == 0xA5));
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
    }

    #[test]
    fn zero_reallocation_preserves_prefix_and_zeroes_growth() {
        unsafe {
            let ptr = MiMalloc::rezalloc(core::ptr::null_mut(), 64);
            assert!(!ptr.is_null());
            assert!((0..64).all(|i| *ptr.add(i) == 0));
            core::ptr::write_bytes(ptr, 0x5A, 64);
            let ptr = MiMalloc::rezalloc(ptr, 4096);
            assert!(!ptr.is_null());
            assert!((0..64).all(|i| *ptr.add(i) == 0x5A));
            assert!((64..4096).all(|i| *ptr.add(i) == 0));
            rustfs_mimalloc_sys::mi_free(ptr.cast());

            for alignment in [8, 64, 4096, 16 * 1024] {
                let ptr = MiMalloc::rezalloc_aligned(core::ptr::null_mut(), 64, alignment);
                assert!(!ptr.is_null());
                core::ptr::write_bytes(ptr, 0xA5, 64);
                let ptr = MiMalloc::rezalloc_aligned(ptr, 4096, alignment);
                assert!(!ptr.is_null());
                assert_eq!(ptr as usize % alignment, 0);
                assert!((0..64).all(|i| *ptr.add(i) == 0xA5));
                assert!((64..4096).all(|i| *ptr.add(i) == 0));
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            }
        }
    }

    #[test]
    fn local_small_free_and_null_roundtrip() {
        unsafe {
            MiMalloc::free_small_local(core::ptr::null_mut());
            // Free immediately without collection or any heap ownership change.
            for size in [1, 8, 64, crate::MI_SMALL_SIZE_MAX] {
                let ptr =
                    NonNull::new(rustfs_mimalloc_sys::mi_malloc_small(size).cast::<u8>()).unwrap();
                ptr.as_ptr().write(0xAB);
                MiMalloc::free_small_local_nonnull(ptr);
                let ptr = rustfs_mimalloc_sys::mi_malloc_small(size).cast::<u8>();
                assert!(!ptr.is_null());
                MiMalloc::free_small_local(ptr);
            }
        }
    }

    #[test]
    fn options_include_new_profiling_controls() {
        let text = MiMalloc::options_print();
        assert_eq!(
            text.contains("profiling   :"),
            MiMalloc::profiling_enabled()
        );
        let secure_level = if cfg!(feature = "secure") {
            Some(4)
        } else if cfg!(feature = "secure_checked") {
            Some(2)
        } else if cfg!(feature = "secure_basic") {
            Some(1)
        } else {
            None
        };
        if let Some(level) = secure_level {
            assert!(text.contains(&format!("secure level: {level}")));
        }
        if cfg!(feature = "debug") {
            assert!(text.contains("debug level : 2"));
        }
        for name in [
            "profile_alloc_interval",
            "profile_inuse_interval",
            "profile_time_interval",
            "profile_sample_rate",
        ] {
            assert!(text.contains(name), "missing {name}");
        }
        let rate = MiMalloc::option_get(mi_option_t::mi_option_profile_sample_rate);
        assert_eq!(
            MiMalloc::option_get_clamp(mi_option_t::mi_option_profile_sample_rate, 3, 8),
            rate.clamp(3, 8)
        );
        for size in [1, 8, 127, 1024, 4096] {
            assert!(MiMalloc::good_size(size) >= size);
        }
    }

    #[test]
    fn stats_json_not_empty() {
        let json = MiMalloc::stats_json();
        assert!(!json.is_empty());
    }

    #[test]
    fn native_stats_json_outlives_its_heap_and_can_drop_on_another_thread() {
        let process = MiMalloc::stats_json_owned().unwrap();
        let heap = crate::heap::Heap::new().unwrap();
        let snapshot = heap.stats_json_owned().unwrap();
        drop(heap);
        std::thread::spawn(move || {
            for json in [&process, &snapshot] {
                assert!(json.starts_with('{'));
                assert!(json.contains("\"mimalloc_version\""));
                assert!(json.trim_end().ends_with('}'));
            }
        })
        .join()
        .unwrap();
    }

    #[test]
    fn stats_print_not_empty() {
        let stats = MiMalloc::stats_print();
        assert!(!stats.is_empty());
    }

    #[test]
    fn stats_reset_smoke() {
        MiMalloc::stats_reset();
    }

    #[test]
    fn process_info_print_not_empty() {
        let info = MiMalloc::process_info_print();
        assert!(!info.is_empty());
    }

    #[test]
    fn option_roundtrip() {
        // Just verify no panic
        let _ = MiMalloc::option_get(mi_option_t::mi_option_purge_delay);
        let _ = MiMalloc::option_is_enabled(mi_option_t::mi_option_show_errors);
    }

    #[test]
    fn process_info_peaks_cover_current_values() {
        let info = MiMalloc::process_info();
        assert!(info.peak_rss >= info.current_rss);
        assert!(info.peak_commit >= info.current_commit);
    }

    #[test]
    fn set_current_thread_in_threadpool_smoke() {
        set_current_thread_in_threadpool();
        set_current_thread_in_threadpool();
    }

    #[test]
    fn usable_size_at_least_requested() {
        unsafe {
            let ptr = rustfs_mimalloc_sys::mi_malloc(64);
            assert!(MiMalloc::usable_size(ptr as *const u8) >= 64);
            rustfs_mimalloc_sys::mi_free(ptr);
        }
    }

    #[test]
    fn free_small_nonnull_smoke() {
        unsafe {
            let ptr = rustfs_mimalloc_sys::mi_malloc_small(64);
            let ptr = NonNull::new(ptr as *mut u8).expect("mi_malloc_small returned null");
            MiMalloc::free_small_nonnull(ptr);
        }
    }

    #[test]
    fn word_size_small_alloc_smoke() {
        unsafe {
            let wsize = MiMalloc::wsize_from_size(64);

            let ptr =
                NonNull::new(MiMalloc::wmalloc_small(wsize)).expect("wmalloc_small returned null");
            MiMalloc::free_small_nonnull(ptr);

            let zeroed =
                NonNull::new(MiMalloc::wzalloc_small(wsize)).expect("wzalloc_small returned null");
            assert!((0..64).all(|i| *zeroed.as_ptr().add(i) == 0));
            MiMalloc::free_small_nonnull(zeroed);
        }
    }

    #[test]
    fn csize_alloc_smoke() {
        unsafe {
            let ptr = NonNull::new(MiMalloc::malloc_csize(64)).expect("malloc_csize returned null");
            MiMalloc::free_csize_nonnull(ptr, 64);

            let zeroed =
                NonNull::new(MiMalloc::zalloc_csize(64)).expect("zalloc_csize returned null");
            assert!((0..64).all(|i| *zeroed.as_ptr().add(i) == 0));
            MiMalloc::free_csize_nonnull(zeroed, 64);
        }
    }

    #[test]
    fn sys_theap_csize_alloc_smoke() {
        unsafe {
            let heap = rustfs_mimalloc_sys::mi_heap_new();
            assert!(!heap.is_null(), "mi_heap_new returned null");

            let theap = rustfs_mimalloc_sys::mi_heap_theap(heap);
            assert!(!theap.is_null(), "mi_heap_theap returned null");

            let ptr =
                NonNull::new(rustfs_mimalloc_sys::mi_theap_malloc_csize(theap, 64) as *mut u8)
                    .expect("mi_theap_malloc_csize returned null");
            MiMalloc::free_csize_nonnull(ptr, 64);

            let zeroed =
                NonNull::new(rustfs_mimalloc_sys::mi_theap_zalloc_csize(theap, 64) as *mut u8)
                    .expect("mi_theap_zalloc_csize returned null");
            assert!((0..64).all(|i| *zeroed.as_ptr().add(i) == 0));
            MiMalloc::free_csize_nonnull(zeroed, 64);

            rustfs_mimalloc_sys::mi_heap_delete(heap);
        }
    }

    #[test]
    fn free_csize_routes_small_and_large() {
        unsafe {
            let small = rustfs_mimalloc_sys::mi_malloc_small(64);
            MiMalloc::free_csize(small as *mut u8, 64);

            let large_size = rustfs_mimalloc_sys::MI_SMALL_SIZE_MAX + 64;
            let large = rustfs_mimalloc_sys::mi_malloc(large_size);
            let large = NonNull::new(large as *mut u8).expect("mi_malloc returned null");
            MiMalloc::free_csize_nonnull(large, large_size);
        }
    }

    #[test]
    fn free_csize_aligned_routes_overaligned_small_allocations() {
        unsafe {
            let ptr = rustfs_mimalloc_sys::mi_malloc_aligned(8, 16 * 1024);
            let ptr = NonNull::new(ptr as *mut u8).expect("mi_malloc_aligned returned null");
            assert_eq!(ptr.as_ptr() as usize % (16 * 1024), 0);
            MiMalloc::free_csize_aligned_nonnull(ptr, 8, 16 * 1024);

            let ptr = rustfs_mimalloc_sys::mi_malloc_aligned(64, 8);
            assert!(!ptr.is_null(), "mi_malloc_aligned returned null");
            MiMalloc::free_csize_aligned(ptr as *mut u8, 64, 8);
        }
    }

    #[test]
    fn theap_alloc_new_ffi_symbols_are_available() {
        unsafe {
            let heap = rustfs_mimalloc_sys::mi_heap_new();
            assert!(!heap.is_null(), "mi_heap_new returned null");
            let theap = rustfs_mimalloc_sys::mi_heap_theap(heap);
            assert!(!theap.is_null(), "mi_heap_theap returned null");

            for ptr in [
                rustfs_mimalloc_sys::mi_theap_alloc_new(theap, 64),
                rustfs_mimalloc_sys::mi_theap_alloc_new_n(theap, 2, 32),
                rustfs_mimalloc_sys::mi_theap_alloc_new_nothrow(theap, 64),
            ] {
                assert!(!ptr.is_null(), "mi_theap_alloc_new* returned null");
                rustfs_mimalloc_sys::mi_free(ptr);
            }
            rustfs_mimalloc_sys::mi_heap_delete(heap);
        }
    }
}
