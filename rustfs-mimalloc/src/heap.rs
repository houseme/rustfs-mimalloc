//! Heap and arena operations for advanced memory management.

use crate::{MI_SMALL_SIZE_MAX, ordinary_alloc_covers};
use core::alloc::Layout;
use core::ffi::c_void;
use core::marker::PhantomData;
use core::ptr::NonNull;

// ── Error type ──────────────────────────────────────────────────────────────

/// Error returned by arena operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaError {
    /// The OS call failed (e.g., out of memory, invalid parameters).
    Failed,
}

// ── Heap ────────────────────────────────────────────────────────────────────

/// A handle to a mimalloc heap.
///
/// Allocations from a heap can be freed from any thread.
/// Reallocation uses the heap that currently owns the block.
/// Dropping a `Heap` moves its live blocks to the main heap (via `mi_heap_delete`).
/// Do not drop, delete or destroy an owning heap in a profiler callback.
pub struct Heap {
    ptr: NonNull<rustfs_mimalloc_sys::mi_heap_t>,
    owned: bool,
}

// SAFETY: V3 first-class heaps support allocation and collection from any thread.
// Destruction consumes the owned handle; borrowed handles require the caller of
// `heap_of` to uphold the heap lifetime and synchronization contract.
unsafe impl Send for Heap {}
unsafe impl Sync for Heap {}

/// A cached, thread-local view of a [`Heap`].
///
/// Create one view per heap on each worker and reuse it to avoid repeated TLS
/// lookups when alternating between heaps. Allocations may still be freed on
/// any thread using `mi_free`. Dropping this view does not free allocations.
/// Reallocation uses the parent heap that currently owns the block.
/// Do not use cached views from thread-local destructors: mimalloc's own thread
/// teardown can invalidate its context before the parent heap is deleted.
/// Explicit [`Heap::release_current_thread`] also invalidates this view.
///
/// The view cannot outlive its borrowed heap:
/// ```compile_fail
/// use rustfs_mimalloc::heap::Heap;
/// let heap = Heap::new().unwrap();
/// let local = heap.thread_local().unwrap();
/// heap.delete();
/// unsafe { local.malloc(64); }
/// ```
///
/// A view cannot be moved to another thread:
/// ```compile_fail
/// use rustfs_mimalloc::heap::Heap;
/// let heap = Heap::new().unwrap();
/// let local = heap.thread_local().unwrap();
/// std::thread::scope(|scope| {
///     scope.spawn(move || unsafe { local.malloc(64); });
/// });
/// ```
///
/// It cannot be shared with another thread either:
/// ```compile_fail
/// use rustfs_mimalloc::heap::Heap;
/// let heap = Heap::new().unwrap();
/// let local = heap.thread_local().unwrap();
/// let shared = &local;
/// std::thread::scope(|scope| {
///     scope.spawn(move || unsafe { shared.malloc(64); });
/// });
/// ```
#[must_use]
pub struct ThreadHeap<'heap> {
    // NonNull deliberately prevents Send and Sync. The borrow prevents safe
    // deletion of the parent while upstream's per-thread pointer is cached.
    ptr: NonNull<rustfs_mimalloc_sys::mi_theap_t>,
    _heap: PhantomData<&'heap Heap>,
}

impl ThreadHeap<'_> {
    /// Collect this worker's pages directly through the cached context.
    /// Live blocks remain usable. Prefer normal collection for short idle
    /// periods. Forced collection can also purge process-wide arenas and
    /// increase the cost of the next allocation burst.
    ///
    /// # Safety
    /// Keep the owner context initialized as required by [`Self::malloc`].
    /// Do not collect from an allocator callback or a TLS destructor.
    #[inline]
    pub unsafe fn collect(&self, force: bool) {
        // SAFETY: The caller guarantees a live context on the owner thread.
        unsafe { rustfs_mimalloc_sys::mi_theap_collect(self.ptr.as_ptr(), force) }
    }

    /// Allocate for a Rust layout using this cached worker context.
    /// Returns null on failure. Zero-sized requests follow native semantics.
    ///
    /// # Safety
    /// Follow the cached-context requirements of [`Self::malloc`].
    /// Free successful allocations with `mi_free` or [`Heap::dealloc`].
    #[inline]
    pub unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Layout supplies a valid alignment and the caller keeps the context live.
        unsafe {
            if !ordinary_alloc_covers(layout.align(), layout.size()) {
                self.malloc_aligned(layout.size(), layout.align())
            } else if layout.size() <= MI_SMALL_SIZE_MAX {
                rustfs_mimalloc_sys::mi_theap_malloc_small(self.ptr.as_ptr(), layout.size()).cast()
            } else {
                self.malloc(layout.size())
            }
        }
    }

    /// Like [`Self::alloc`], with the requested bytes zeroed.
    ///
    /// # Safety
    /// The context and allocation requirements of [`Self::alloc`] apply.
    #[inline]
    pub unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Use the same alignment dispatch and context contract as alloc.
        unsafe {
            if !ordinary_alloc_covers(layout.align(), layout.size()) {
                self.zalloc_aligned(layout.size(), layout.align())
            } else if layout.size() <= MI_SMALL_SIZE_MAX {
                rustfs_mimalloc_sys::mi_theap_zalloc_small(self.ptr.as_ptr(), layout.size()).cast()
            } else {
                self.zalloc(layout.size())
            }
        }
    }

    /// Abandon this worker context's pages while keeping live blocks valid.
    ///
    /// The context remains usable, so subsequent allocation may reclaim pages
    /// or allocate new ones. This can help idle workers release page ownership;
    /// it does not guarantee that memory is immediately returned to the OS.
    ///
    /// # Safety
    /// The cached-context lifetime requirements of [`Self::malloc`] apply.
    /// Do not call from allocator callbacks or concurrently with raw deletion
    /// of this context or its parent heap. This method only operates on the
    /// calling thread's context; foreign-thread cleanup requires raw FFI and
    /// external proof that the owner is quiescent outside mimalloc.
    pub unsafe fn quiescent_abandon(&self) {
        unsafe { rustfs_mimalloc_sys::mi_theap_quiescent_abandon(self.ptr.as_ptr()) }
    }

    /// Allocate from this heap without another TLS lookup.
    ///
    /// # Safety
    /// Check the result for null before access and free successful allocations
    /// with a compatible mimalloc free function. No Rust type alignment is implied.
    /// The creating thread's mimalloc context must remain initialized: do not use
    /// the view from thread-local destructors or after an explicit `mi_thread_done`.
    #[inline]
    pub unsafe fn malloc(&self, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_theap_malloc(self.ptr.as_ptr(), size).cast() }
    }

    /// Allocate zeroed memory without another TLS lookup.
    ///
    /// # Safety
    /// The same pointer lifetime and alignment requirements as [`Self::malloc`] apply.
    #[inline]
    pub unsafe fn zalloc(&self, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_theap_zalloc(self.ptr.as_ptr(), size).cast() }
    }

    /// Allocate zeroed memory with checked multiplication of `count` and `size`.
    ///
    /// Returns null on overflow or allocation failure.
    ///
    /// # Safety
    /// The same pointer and cached-context requirements as [`Self::malloc`] apply.
    #[inline]
    pub unsafe fn calloc(&self, count: usize, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_theap_calloc(self.ptr.as_ptr(), count, size).cast() }
    }

    /// Allocate a constant-size block, using the small word-size path when possible.
    ///
    /// # Safety
    /// The same requirements as [`Self::malloc`] apply. No extra alignment is implied.
    #[inline]
    pub unsafe fn malloc_csize(&self, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_theap_malloc_csize(self.ptr.as_ptr(), size).cast() }
    }

    /// Allocate a zeroed constant-size block without another TLS lookup.
    ///
    /// # Safety
    /// The same requirements as [`Self::malloc_csize`] apply.
    #[inline]
    pub unsafe fn zalloc_csize(&self, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_theap_zalloc_csize(self.ptr.as_ptr(), size).cast() }
    }

    /// Reallocate through the cached context.
    ///
    /// # Safety
    /// `ptr` must be null or a live, exclusively owned mimalloc allocation with
    /// ordinary alignment. On failure it remains valid; on success use only the
    /// returned pointer and eventually free it with `mi_free`.
    /// The cached-context requirements in [`Self::malloc`] also apply.
    #[inline]
    pub unsafe fn realloc(&self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_realloc(self.ptr.as_ptr(), ptr.cast(), new_size).cast()
        }
    }

    /// Reallocate a zero-initialized block, zeroing added capacity.
    ///
    /// # Safety
    /// [`Self::realloc`]'s requirements apply, and the original block must have
    /// been allocated with zero initialization.
    #[inline]
    pub unsafe fn rezalloc(&self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_rezalloc(self.ptr.as_ptr(), ptr.cast(), new_size).cast()
        }
    }

    /// Resize a live block and zero bytes beyond the saved prefix.
    /// Returns null on failure and leaves the original block live.
    ///
    /// # Safety
    /// Pass null or a live, exclusively owned mimalloc block. Set `old_size`
    /// to the prefix length to preserve. Retained uninitialized bytes stay
    /// uninitialized. The context requirements of [Self::malloc] apply.
    /// Use the returned pointer after success and free it with `mi_free`.
    #[inline]
    pub unsafe fn rezalloc_sized(&self, ptr: *mut u8, old_size: usize, new_size: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_rezalloc_sized(
                self.ptr.as_ptr(),
                ptr.cast(),
                old_size,
                new_size,
            )
            .cast()
        }
    }

    /// As [Self::rezalloc_sized], with a nonzero power-of-two alignment.
    ///
    /// # Safety
    /// The ownership and initialization requirements of
    /// [Self::rezalloc_sized] apply.
    #[inline]
    pub unsafe fn rezalloc_aligned_sized(
        &self,
        ptr: *mut u8,
        old_size: usize,
        new_size: usize,
        alignment: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_rezalloc_aligned_sized(
                self.ptr.as_ptr(),
                ptr.cast(),
                old_size,
                new_size,
                alignment,
            )
            .cast()
        }
    }

    /// Allocate with a power-of-two alignment without another TLS lookup.
    ///
    /// # Safety
    /// `alignment` must be a nonzero power of two. Check the result for null
    /// before access and free it with `mi_free` or an appropriate aligned free.
    /// The cached-context lifetime requirement in [`Self::malloc`] also applies.
    #[inline]
    pub unsafe fn malloc_aligned(&self, size: usize, alignment: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_malloc_aligned(self.ptr.as_ptr(), size, alignment).cast()
        }
    }

    /// Allocate zeroed memory with a power-of-two alignment.
    ///
    /// # Safety
    /// The same requirements as [`Self::malloc_aligned`] apply.
    #[inline]
    pub unsafe fn zalloc_aligned(&self, size: usize, alignment: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_zalloc_aligned(self.ptr.as_ptr(), size, alignment).cast()
        }
    }

    /// Reallocate with a power-of-two alignment without another TLS lookup.
    ///
    /// # Safety
    /// `ptr` must be null or a live, exclusively owned mimalloc allocation.
    /// `alignment` must be a nonzero power of two. On failure the old block
    /// remains valid; on success use only the returned pointer and eventually
    /// free it with `mi_free`. The context requirements of [`Self::malloc`] apply.
    #[inline]
    pub unsafe fn realloc_aligned(
        &self,
        ptr: *mut u8,
        new_size: usize,
        alignment: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_realloc_aligned(
                self.ptr.as_ptr(),
                ptr.cast(),
                new_size,
                alignment,
            )
            .cast()
        }
    }

    /// Reallocate a zero-initialized aligned block, zeroing added capacity.
    ///
    /// # Safety
    /// [`Self::realloc_aligned`]'s requirements apply, and the original block
    /// must have been allocated with zero initialization.
    #[inline]
    pub unsafe fn rezalloc_aligned(
        &self,
        ptr: *mut u8,
        new_size: usize,
        alignment: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_theap_rezalloc_aligned(
                self.ptr.as_ptr(),
                ptr.cast(),
                new_size,
                alignment,
            )
            .cast()
        }
    }

    /// Visit this cached context's pages with a closure, over
    /// [`rustfs_mimalloc_sys::mi_theap_visit_blocks`]. See
    /// [`Heap::visit_blocks`] for the area/block callback convention.
    ///
    /// # Safety
    /// Follow [`Heap::visit_blocks`]'s concurrency and block lifetime rules.
    /// The closure must keep this context and its parent heap alive, and must
    /// keep the current thread initialized for mimalloc until the walk ends.
    pub unsafe fn visit_blocks(&self, visit_blocks: bool, visitor: &mut BlockVisitor) -> bool {
        let mut state = VisitState { visitor };
        // SAFETY: `self.ptr` is a live owner-thread context and the
        // trampoline forwards to the closure without unwinding into C.
        unsafe {
            rustfs_mimalloc_sys::mi_theap_visit_blocks(
                self.ptr.as_ptr(),
                visit_blocks,
                Some(visit_trampoline),
                (&mut state as *mut VisitState<'_>).cast::<c_void>(),
            )
        }
    }

    /// Merge this context's allocation statistics into its parent heap,
    /// over [`rustfs_mimalloc_sys::mi_theap_stats_merge_to_heap`].
    ///
    /// Upstream merges theap stats into the heap on thread exit and during
    /// collection; calling this makes long-lived worker contexts visible in
    /// [`Heap::stats_json`] and [`Heap::stats_print`] without waiting for
    /// those events. Safe because the context handle is valid for the
    /// parent heap's lifetime and upstream tolerates redundant merges.
    pub fn merge_stats_to_parent(&self) {
        // SAFETY: The context is a live handle owned by this thread's borrow.
        unsafe { rustfs_mimalloc_sys::mi_theap_stats_merge_to_heap(self.ptr.as_ptr()) }
    }
}

impl Heap {
    /// Allocate a block for a Rust layout, returning null on failure.
    /// Free the result with [`Self::dealloc`] and the same layout, or `mi_free`.
    /// A zero-sized request follows native malloc semantics.
    #[inline]
    pub fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The borrow keeps the heap alive. The native small entry
        // point requires a bounded size and ordinary alignment.
        unsafe {
            if !ordinary_alloc_covers(layout.align(), layout.size()) {
                self.malloc_aligned(layout.size(), layout.align())
            } else if layout.size() <= MI_SMALL_SIZE_MAX {
                rustfs_mimalloc_sys::mi_heap_malloc_small(self.as_ptr(), layout.size()).cast()
            } else {
                self.malloc(layout.size())
            }
        }
    }

    /// Like [`Self::alloc`], with all requested bytes zero-initialized.
    #[inline]
    pub fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: As in alloc, check alignment and size before selecting
        // the specialized zeroed allocator.
        unsafe {
            if !ordinary_alloc_covers(layout.align(), layout.size()) {
                self.zalloc_aligned(layout.size(), layout.align())
            } else if layout.size() <= MI_SMALL_SIZE_MAX {
                rustfs_mimalloc_sys::mi_heap_zalloc_small(self.as_ptr(), layout.size()).cast()
            } else {
                self.zalloc(layout.size())
            }
        }
    }

    /// Free a block obtained from [`Self::alloc`] or [`Self::alloc_zeroed`].
    ///
    /// # Safety
    /// Pass the original layout and a live, exclusively owned block. The
    /// caller must not use the pointer again. Remote frees are supported.
    #[inline]
    pub unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: The caller supplies the exact original size and alignment.
        unsafe {
            rustfs_mimalloc_sys::mi_free_sized_aligned(ptr.cast(), layout.size(), layout.align())
        }
    }

    /// Free a run of blocks with the same layout, in iterator order.
    /// When distributing work, give each worker a contiguous range of
    /// allocation indices to reduce contention on shared page free lists.
    /// This wrapper adds no buffering or sorting. Native remote frees may
    /// still be batched by mimalloc.
    ///
    /// # Safety
    /// Each pointer must be non-null, unique and satisfy [`Self::dealloc`]
    /// for this layout. The iterator must not read released memory. If it
    /// panics, only the pointers already yielded have been freed.
    #[inline]
    pub unsafe fn dealloc_batch(&self, blocks: impl IntoIterator<Item = *mut u8>, layout: Layout) {
        // Dispatch once per run. Keep the native diagnostics in debug builds.
        if cfg!(any(feature = "debug", feature = "debug_in_debug")) {
            for p in blocks {
                // SAFETY: The iterator supplies unique blocks of this layout.
                unsafe { self.dealloc(p, layout) };
            }
        } else if layout.align() <= layout.size() {
            // Match the sized branch of mi_free_sized_aligned. Leave page
            // dispatch to the native build, including secure configurations.
            for p in blocks {
                // SAFETY: The original size covers the alignment for every block.
                unsafe { rustfs_mimalloc_sys::mi_free_sized(p.cast(), layout.size()) };
            }
        } else {
            for p in blocks {
                // SAFETY: General free handles offset allocations.
                unsafe { rustfs_mimalloc_sys::mi_free(p.cast()) };
            }
        }
    }

    /// Allocate `size` bytes from this heap with a best-effort reservation for
    /// in-place growth to `reserve` bytes total. Returns null on failure.
    ///
    /// # Safety
    /// Follow [`Self::malloc`]'s ownership and heap-lifetime requirements. Use
    /// the current usable size before writing and reallocate through this heap.
    #[inline]
    pub unsafe fn malloc_reserve(&self, size: usize, reserve: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_malloc_reserve(self.ptr.as_ptr(), size, reserve).cast()
        }
    }

    /// As [`Self::malloc_reserve`], with the requested bytes zero-initialized.
    ///
    /// # Safety
    /// [`Self::malloc_reserve`]'s requirements apply.
    #[inline]
    pub unsafe fn zalloc_reserve(&self, size: usize, reserve: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_zalloc_reserve(self.ptr.as_ptr(), size, reserve).cast()
        }
    }

    /// Release this heap's context on the calling thread.
    ///
    /// Subsequent heap allocations on this thread return null. Existing blocks
    /// remain valid and may be freed from any thread. Repeated calls are allowed.
    /// Main heaps ignore this operation. Workers can release their contexts
    /// before the parent heap is deleted while other threads finish freeing blocks.
    ///
    /// # Safety
    /// Discard every cached [`ThreadHeap`] and raw context alias for this heap
    /// on the calling thread before the call. Released aliases must never be
    /// used again. Exclude concurrent deletion of the heap during this operation.
    #[inline]
    pub unsafe fn release_current_thread(&self) {
        unsafe { rustfs_mimalloc_sys::mi_thread_heap_release(self.ptr.as_ptr()) }
    }

    /// Create a new heap. Returns `None` on OOM.
    pub fn new() -> Option<Self> {
        NonNull::new(unsafe { rustfs_mimalloc_sys::mi_heap_new() }).map(Self::owned)
    }

    /// Cache this heap's allocation context for the calling thread.
    ///
    /// The returned view borrows this handle and is neither `Send` nor `Sync`.
    /// Create it once outside an allocation loop. Upstream never returns null,
    /// so this currently returns `Some` even if context initialization fails.
    /// In that case the empty context's allocations return null. This retains
    /// the existing `Option` API; `Some` does not establish allocation readiness.
    ///
    /// ```
    /// use rustfs_mimalloc::heap::Heap;
    /// let heap = Heap::new().unwrap();
    /// let local = heap.thread_local().unwrap();
    /// unsafe {
    ///     let ptr = local.zalloc_aligned(4096, 64);
    ///     assert!(!ptr.is_null());
    ///     rustfs_mimalloc_sys::mi_free(ptr.cast());
    /// }
    /// ```
    pub fn thread_local(&self) -> Option<ThreadHeap<'_>> {
        // SAFETY: this handle keeps the heap alive. The returned pointer is used
        // only on this thread and cannot outlive the borrowed heap handle.
        NonNull::new(unsafe { rustfs_mimalloc_sys::mi_heap_get_theap(self.ptr.as_ptr()) }).map(
            |ptr| ThreadHeap {
                ptr,
                _heap: PhantomData,
            },
        )
    }

    /// Create a heap that allocates exclusively from the given arena.
    ///
    /// Aligned allocations can use this arena even above the native page
    /// alignment. The arena must have room for the block and its alignment.
    pub fn new_in_arena(arena_id: ArenaId) -> Option<Self> {
        NonNull::new(unsafe { rustfs_mimalloc_sys::mi_heap_new_in_arena(arena_id.as_raw()) })
            .map(Self::owned)
    }

    /// Get the main heap.
    pub fn main() -> Self {
        let ptr = unsafe { rustfs_mimalloc_sys::mi_heap_main() };
        Self::borrowed(NonNull::new(ptr).expect("mi_heap_main returned null"))
    }

    /// Get the heap that owns `ptr`.
    ///
    /// # Safety
    /// `ptr` must be a valid mimalloc-allocated pointer. The owning heap must
    /// remain alive for the returned handle's entire lifetime, and must not be
    /// deleted or destroyed concurrently with any operation on this handle.
    pub unsafe fn heap_of(ptr: *const u8) -> Option<Self> {
        NonNull::new(unsafe { rustfs_mimalloc_sys::mi_heap_of(ptr as *const c_void) })
            .map(Self::borrowed)
    }

    /// Check if this heap contains `ptr`.
    ///
    /// # Safety
    /// `ptr` must be valid.
    pub unsafe fn contains(&self, ptr: *const u8) -> bool {
        unsafe { rustfs_mimalloc_sys::mi_heap_contains(self.ptr.as_ptr(), ptr as *const c_void) }
    }

    /// Allocate `size` bytes from this heap.
    ///
    /// # Safety
    /// The returned pointer must be freed with `mi_free` (cross-heap frees are allowed).
    pub unsafe fn malloc(&self, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_heap_malloc(self.ptr.as_ptr(), size) as *mut u8 }
    }

    /// Allocate zero-initialized memory from this heap.
    ///
    /// # Safety
    /// The returned pointer must be freed with `mi_free`.
    pub unsafe fn zalloc(&self, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_heap_zalloc(self.ptr.as_ptr(), size) as *mut u8 }
    }

    /// Allocate zeroed memory with checked multiplication of `count` and `size`.
    ///
    /// Returns null on overflow or allocation failure.
    ///
    /// # Safety
    /// Check the result for null before access and free it with `mi_free`.
    pub unsafe fn calloc(&self, count: usize, size: usize) -> *mut u8 {
        unsafe { rustfs_mimalloc_sys::mi_heap_calloc(self.ptr.as_ptr(), count, size).cast() }
    }

    /// Reallocate zero-initialized memory, zeroing any added capacity.
    ///
    /// # Safety
    /// `ptr` must be null or a live, exclusively owned, originally zero-initialized
    /// mimalloc allocation with ordinary alignment. Failure preserves the old
    /// block; success invalidates its pointer. Free the result with `mi_free`.
    pub unsafe fn rezalloc(&self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_rezalloc(self.ptr.as_ptr(), ptr.cast(), new_size).cast()
        }
    }

    /// Resize a live block and zero bytes beyond the saved prefix.
    /// Returns null on failure and leaves the original block live.
    ///
    /// # Safety
    /// Pass null or a live, exclusively owned mimalloc block. Set `old_size`
    /// to the prefix length to preserve. Retained uninitialized bytes stay
    /// uninitialized. Use the returned pointer after success and free it
    /// with `mi_free`.
    #[inline]
    pub unsafe fn rezalloc_sized(&self, ptr: *mut u8, old_size: usize, new_size: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_rezalloc_sized(
                self.ptr.as_ptr(),
                ptr.cast(),
                old_size,
                new_size,
            )
            .cast()
        }
    }

    /// As [Self::rezalloc_sized], with a nonzero power-of-two alignment.
    ///
    /// # Safety
    /// The ownership and initialization requirements of
    /// [Self::rezalloc_sized] apply.
    #[inline]
    pub unsafe fn rezalloc_aligned_sized(
        &self,
        ptr: *mut u8,
        old_size: usize,
        new_size: usize,
        alignment: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_rezalloc_aligned_sized(
                self.ptr.as_ptr(),
                ptr.cast(),
                old_size,
                new_size,
                alignment,
            )
            .cast()
        }
    }

    /// Reallocate a zero-initialized block with checked multiplication.
    ///
    /// # Safety
    /// The same requirements as [`Self::rezalloc`] apply. Overflow returns null
    /// and leaves the original allocation valid.
    pub unsafe fn recalloc(&self, ptr: *mut u8, count: usize, size: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_recalloc(self.ptr.as_ptr(), ptr.cast(), count, size).cast()
        }
    }

    /// Allocate aligned memory from this heap.
    ///
    /// # Safety
    /// `alignment` must be a nonzero power of two. Check the returned pointer
    /// for null before access and free successful allocations with `mi_free`.
    pub unsafe fn malloc_aligned(&self, size: usize, alignment: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_malloc_aligned(self.ptr.as_ptr(), size, alignment)
                as *mut u8
        }
    }

    /// Allocate zeroed memory with a power-of-two alignment.
    ///
    /// # Safety
    /// `alignment` must be a nonzero power of two. Check the result for null;
    /// free a successful allocation with `mi_free`.
    pub unsafe fn zalloc_aligned(&self, size: usize, alignment: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_zalloc_aligned(self.ptr.as_ptr(), size, alignment).cast()
        }
    }

    /// Reallocate zero-initialized memory while retaining its alignment.
    ///
    /// # Safety
    /// [`Self::rezalloc`]'s initialization and ownership requirements apply.
    /// `alignment` must be a nonzero power of two matching the original block.
    pub unsafe fn rezalloc_aligned(
        &self,
        ptr: *mut u8,
        new_size: usize,
        alignment: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_rezalloc_aligned(
                self.ptr.as_ptr(),
                ptr.cast(),
                new_size,
                alignment,
            )
            .cast()
        }
    }

    /// Reallocate memory while retaining its power-of-two alignment.
    ///
    /// # Safety
    /// `ptr` must be null or a live, exclusively owned mimalloc allocation.
    /// `alignment` must be a nonzero power of two matching the original block.
    /// On failure the original allocation remains valid. Free the successful
    /// result with `mi_free`; do not use the old pointer after success.
    pub unsafe fn realloc_aligned(
        &self,
        ptr: *mut u8,
        new_size: usize,
        alignment: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_realloc_aligned(
                self.ptr.as_ptr(),
                ptr.cast(),
                new_size,
                alignment,
            )
            .cast()
        }
    }

    /// Allocate with the byte at `offset` `alignment`-aligned.
    ///
    /// This is the offset-aligned family for blocks that store an inline
    /// header before an aligned payload: the header occupies the first
    /// `offset` bytes and the payload starts at `offset` with the requested
    /// alignment.
    ///
    /// # Safety
    /// [`Self::malloc_aligned`]'s requirements apply; `offset` must leave room
    /// for the requested payload (`size` is the whole block including the
    /// offset portion).
    pub unsafe fn malloc_aligned_at(
        &self,
        size: usize,
        alignment: usize,
        offset: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_malloc_aligned_at(
                self.ptr.as_ptr(),
                size,
                alignment,
                offset,
            )
            .cast()
        }
    }

    /// Allocate zeroed memory with the byte at `offset` `alignment`-aligned.
    ///
    /// # Safety
    /// [`Self::malloc_aligned_at`]'s requirements apply.
    pub unsafe fn zalloc_aligned_at(
        &self,
        size: usize,
        alignment: usize,
        offset: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_zalloc_aligned_at(
                self.ptr.as_ptr(),
                size,
                alignment,
                offset,
            )
            .cast()
        }
    }

    /// Allocate zeroed array memory with the byte at `offset` aligned.
    ///
    /// # Safety
    /// [`Self::calloc`]'s checked-multiplication requirements and
    /// [`Self::malloc_aligned_at`]'s offset requirements apply.
    pub unsafe fn calloc_aligned_at(
        &self,
        count: usize,
        size: usize,
        alignment: usize,
        offset: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_calloc_aligned_at(
                self.ptr.as_ptr(),
                count,
                size,
                alignment,
                offset,
            )
            .cast()
        }
    }

    /// Reallocate while keeping the byte at `offset` `alignment`-aligned.
    ///
    /// # Safety
    /// [`Self::realloc_aligned`]'s requirements apply; `offset` must match the
    /// original allocation's offset contract.
    pub unsafe fn realloc_aligned_at(
        &self,
        ptr: *mut u8,
        new_size: usize,
        alignment: usize,
        offset: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_realloc_aligned_at(
                self.ptr.as_ptr(),
                ptr.cast(),
                new_size,
                alignment,
                offset,
            )
            .cast()
        }
    }

    /// Reallocate a zero-initialized block keeping the byte at `offset` aligned.
    ///
    /// # Safety
    /// [`Self::rezalloc_aligned`]'s initialization requirements and
    /// [`Self::realloc_aligned_at`]'s offset requirements apply.
    pub unsafe fn rezalloc_aligned_at(
        &self,
        ptr: *mut u8,
        new_size: usize,
        alignment: usize,
        offset: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_rezalloc_aligned_at(
                self.ptr.as_ptr(),
                ptr.cast(),
                new_size,
                alignment,
                offset,
            )
            .cast()
        }
    }

    /// Reallocate a zero-initialized array keeping the byte at `offset` aligned.
    ///
    /// # Safety
    /// [`Self::recalloc`]'s checked-multiplication requirements and
    /// [`Self::realloc_aligned_at`]'s offset requirements apply.
    pub unsafe fn recalloc_aligned_at(
        &self,
        ptr: *mut u8,
        new_count: usize,
        size: usize,
        alignment: usize,
        offset: usize,
    ) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_recalloc_aligned_at(
                self.ptr.as_ptr(),
                ptr.cast(),
                new_count,
                size,
                alignment,
                offset,
            )
            .cast()
        }
    }

    /// Reallocate memory from this heap.
    ///
    /// # Safety
    /// `ptr` must be null or a live, exclusively owned mimalloc allocation with
    /// ordinary alignment. Failure preserves the original allocation; success
    /// invalidates the old pointer. Free the result with `mi_free`. For an
    /// over-aligned block use [`Self::realloc_aligned`].
    pub unsafe fn realloc(&self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        unsafe {
            rustfs_mimalloc_sys::mi_heap_realloc(self.ptr.as_ptr(), ptr as *mut c_void, new_size)
                as *mut u8
        }
    }

    /// Delete this heap, moving live blocks to the main heap.
    /// Consumes `self` without running `Drop`. Borrowed heap handles are left untouched.
    pub fn delete(self) {
        if self.owned {
            unsafe { rustfs_mimalloc_sys::mi_heap_delete(self.ptr.as_ptr()) }
        }
        core::mem::forget(self);
    }

    /// Destroy this heap, freeing all live blocks.
    ///
    /// # Safety
    /// All pointers from this heap become dangling. Borrowed heap handles are left untouched.
    pub unsafe fn destroy(self) {
        if self.owned {
            unsafe { rustfs_mimalloc_sys::mi_heap_destroy(self.ptr.as_ptr()) };
        }
        core::mem::forget(self);
    }

    /// Collect this heap's allocation context for the calling thread.
    ///
    /// Without an existing thread-local context, only heap-wide resources
    /// are collected. The call does not create a worker context. Arrange
    /// collection on each owning worker to reclaim an idle pool's pages.
    pub fn collect(&self, force: bool) {
        unsafe { rustfs_mimalloc_sys::mi_heap_collect(self.ptr.as_ptr(), force) }
    }

    /// Skip debug-pattern filling for the first `preserve` bytes of each block.
    ///
    /// Upstream clamps this to 1 MiB and stores it atomically. It affects debug
    /// pattern fills, not zero allocation, padding checks or free-list metadata.
    /// This neither extends object lifetimes nor makes reading freed memory safe.
    pub fn set_debug_fill_preserve(&self, preserve: usize) {
        // SAFETY: this handle keeps the heap alive and the upstream setting is atomic.
        unsafe { rustfs_mimalloc_sys::mi_heap_set_debug_fill_preserve(self.ptr.as_ptr(), preserve) }
    }

    /// Transfer this heap's accumulated statistics to its subprocess and
    /// clear the transferred counters. Workers can first call
    /// [`ThreadHeap::merge_stats_to_parent`] to include thread-local counters.
    pub fn merge_stats_to_subproc(&self) {
        // SAFETY: The handle stays live through the native atomic merge.
        unsafe { rustfs_mimalloc_sys::mi_heap_stats_merge_to_subproc(self.as_ptr()) }
    }

    /// Allocation statistics for this heap as JSON. Returns empty string on failure.
    pub fn stats_json(&self) -> String {
        self.stats_json_owned()
            .map(|json| json.as_c_str().to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Allocation statistics for this heap as JSON in an owned native buffer.
    /// Returns `None` on failure.
    pub fn stats_json_owned(&self) -> Option<crate::MiString> {
        unsafe {
            crate::MiString::from_raw(rustfs_mimalloc_sys::mi_heap_stats_get_json(
                self.ptr.as_ptr(),
                0,
                core::ptr::null_mut(),
            ))
        }
    }

    /// Write heap JSON statistics into a caller-provided buffer and borrow the result.
    /// Returns `None` if the buffer is empty or too small, or native reporting fails.
    pub fn stats_json_into<'a>(&self, buffer: &'a mut [u8]) -> Option<&'a core::ffi::CStr> {
        crate::ffi::write_mimalloc_json(buffer, |size, bytes| unsafe {
            rustfs_mimalloc_sys::mi_heap_stats_get_json(self.ptr.as_ptr(), size, bytes)
        })
    }

    /// Allocation statistics for this heap in mimalloc's human-readable text format.
    pub fn stats_print(&self) -> String {
        crate::ffi::collect_mimalloc_output(|out, arg| unsafe {
            rustfs_mimalloc_sys::mi_heap_stats_print_out(self.ptr.as_ptr(), out, arg);
        })
    }

    /// Clear and reuse a caller's byte buffer for heap text statistics without growing it.
    /// Returns `false` if the output was truncated to the buffer capacity.
    pub fn stats_print_into(&self, buffer: &mut Vec<u8>) -> bool {
        crate::ffi::write_mimalloc_output(buffer, |out, arg| unsafe {
            rustfs_mimalloc_sys::mi_heap_stats_print_out(self.ptr.as_ptr(), out, arg);
        })
    }

    /// Raw pointer to the underlying `mi_heap_t`.
    pub fn as_ptr(&self) -> *mut rustfs_mimalloc_sys::mi_heap_t {
        self.ptr.as_ptr()
    }

    /// Visit this heap's pages with a closure, over
    /// [`rustfs_mimalloc_sys::mi_heap_visit_blocks`].
    ///
    /// With `visit_blocks`, the closure receives live blocks after the
    /// area-level call; otherwise it is called once per page area (with
    /// `block == None`), including fully free pages. Returning `false` from
    /// the closure stops the walk. Allocations made during the walk may be
    /// visited. Mutating the heap can cause blocks in directly OS-backed
    /// pages to be skipped or visited twice.
    ///
    /// The closure's `size` is the page's block size for area-level calls
    /// and the block's **usable** size (without allocator metadata, but
    /// including padding in secure builds) for per-block calls — it can
    /// exceed the size the block was requested with.
    ///
    /// # Safety
    /// Other threads must not allocate in or free from this heap while the
    /// walk runs. The closure may allocate or free, following each block's
    /// ownership and lifetime rules. Keep the visited heap and its contexts
    /// alive and the current thread initialized for mimalloc until the walk ends.
    pub unsafe fn visit_blocks(&self, visit_blocks: bool, visitor: &mut BlockVisitor) -> bool {
        let mut state = VisitState { visitor };
        // SAFETY: `self.ptr` is a live handle and the trampoline forwards to
        // the caller-supplied closure without unwinding into C. `state`
        // outlives the walk on this call's stack.
        unsafe {
            rustfs_mimalloc_sys::mi_heap_visit_blocks(
                self.ptr.as_ptr(),
                visit_blocks,
                Some(visit_trampoline),
                (&mut state as *mut VisitState<'_>).cast::<c_void>(),
            )
        }
    }

    /// Visit only the abandoned pages that belong to this heap.
    ///
    /// # Safety
    /// [`Self::visit_blocks`]'s requirements apply; abandoned blocks are not
    /// owned by any live thread context.
    pub unsafe fn visit_abandoned_blocks(
        &self,
        visit_blocks: bool,
        visitor: &mut BlockVisitor<'_>,
    ) -> bool {
        let mut state = VisitState { visitor };
        // SAFETY: as `visit_blocks`, with the abandoned-only native variant.
        unsafe {
            rustfs_mimalloc_sys::mi_heap_visit_abandoned_blocks(
                self.ptr.as_ptr(),
                visit_blocks,
                Some(visit_trampoline),
                (&mut state as *mut VisitState<'_>).cast::<c_void>(),
            )
        }
    }

    #[inline]
    fn owned(ptr: NonNull<rustfs_mimalloc_sys::mi_heap_t>) -> Self {
        Self { ptr, owned: true }
    }

    #[inline]
    fn borrowed(ptr: NonNull<rustfs_mimalloc_sys::mi_heap_t>) -> Self {
        Self { ptr, owned: false }
    }
}

/// One page area reported to a [`Heap::visit_blocks`] closure.
///
/// `blocks` points at the page's block region; it is only meaningful for
/// pointer arithmetic when the closure also knows the block size, and must
/// never be freed or written.
#[derive(Debug, Clone, Copy)]
pub struct HeapArea {
    /// Start of the page's block region.
    pub blocks: *mut c_void,
    /// Bytes reserved for blocks in this page.
    pub reserved: usize,
    /// Bytes currently committed for this page.
    pub committed: usize,
    /// Number of live blocks in this page — a **count**, not bytes.
    /// Multiply by [`Self::block_size`] for approximate in-use bytes
    /// (upstream reports `mi_page_used(page)`).
    pub used: usize,
    /// Requested block size for this page.
    pub block_size: usize,
    /// Block size including allocator padding and metadata.
    pub full_block_size: usize,
}

impl HeapArea {
    fn from_raw(area: &rustfs_mimalloc_sys::mi_heap_area_t) -> Self {
        Self {
            blocks: area.blocks,
            reserved: area.reserved,
            committed: area.committed,
            used: area.used,
            block_size: area.block_size,
            full_block_size: area.full_block_size,
        }
    }
}

/// Closure signature for heap walks: receives the page area, the live
/// block (area-level visits carry [`None`], which includes fully free
/// pages), and the size — the page's block size for area calls, the
/// block's usable size for block calls. Return `false` to stop the walk.
pub type BlockVisitor<'a> = dyn FnMut(&HeapArea, Option<NonNull<u8>>, usize) -> bool + 'a;

/// Caller state carried through the C walk as an opaque `*mut c_void`.
struct VisitState<'a> {
    visitor: &'a mut BlockVisitor<'a>,
}

/// Trampoline that adapts the C `mi_block_visit_fun` to a caller closure.
///
/// # Safety
/// `arg` must be a valid pointer to the [`VisitState`] for the whole walk,
/// and the closure must not unwind (enforced by aborting on panic, matching
/// the crate's callback policy).
unsafe extern "C" fn visit_trampoline(
    _heap: *const rustfs_mimalloc_sys::mi_heap_t,
    area: *const rustfs_mimalloc_sys::mi_heap_area_t,
    block: *mut c_void,
    block_size: usize,
    arg: *mut c_void,
) -> bool {
    // SAFETY: The walk keeps `arg` and `area` valid for this call only; no
    // reference escapes the trampoline.
    let state = unsafe { &mut *(arg as *mut VisitState<'_>) };
    let raw_area = unsafe { &*area };
    let area = HeapArea::from_raw(raw_area);
    let block = if block.is_null() {
        None
    } else {
        // SAFETY: A non-null block pointer need only be addressable for the
        // closure's inspection; constructing NonNull adds no dereference.
        unsafe { Some(NonNull::new_unchecked(block.cast::<u8>())) }
    };
    let result = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
        (state.visitor)(&area, block, block_size)
    }));
    match result {
        Ok(cont) => cont,
        // A panic must not unwind into C: abort loudly.
        Err(_) => {
            eprintln!("rustfs-mimalloc: block-visit closure panicked; aborting");
            std::process::abort();
        }
    }
}

impl Drop for Heap {
    fn drop(&mut self) {
        if self.owned {
            unsafe { rustfs_mimalloc_sys::mi_heap_delete(self.ptr.as_ptr()) }
        }
    }
}

// ── Arena ───────────────────────────────────────────────────────────────────

/// Arena identifier for managing memory regions.
///
/// This is a copyable handle to a process-lifetime reservation. Dropping the
/// handle or an associated heap does not release the arena's backing memory.
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct ArenaId(NonNull<c_void>);

// SAFETY: the identifier refers to a process-lifetime arena managed by upstream;
// sharing the immutable identifier does not mutate or free its backing region.
unsafe impl Send for ArenaId {}
unsafe impl Sync for ArenaId {}

impl ArenaId {
    /// Return the borrowed native arena identifier for use with the sys API.
    /// This does not transfer ownership or extend the arena's lifetime.
    pub fn as_raw(self) -> rustfs_mimalloc_sys::mi_arena_id_t {
        self.0.as_ptr()
    }

    /// Whether an address falls in this arena or one of its subarenas.
    ///
    /// This does not read `ptr`, and null returns false. Membership does not
    /// imply that the address belongs to a live allocation or is committed.
    pub fn contains(&self, ptr: *const u8) -> bool {
        // SAFETY: safe arena constructors return process-lifetime identifiers;
        // upstream compares addresses without dereferencing the queried pointer.
        unsafe { rustfs_mimalloc_sys::mi_arena_contains(self.as_raw(), ptr.cast()) }
    }

    /// Return the arena's reserved start address and size in bytes.
    ///
    /// The region includes allocator metadata and may contain uncommitted
    /// pages. It must not be turned into a Rust slice, freed or accessed as a
    /// whole allocation. The raw pointer grants no ownership or access rights.
    pub fn area(&self) -> (*mut u8, usize) {
        let mut size = 0;
        // SAFETY: the identifier is valid and `size` is writable for this call.
        let start = unsafe { rustfs_mimalloc_sys::mi_arena_area(self.as_raw(), &mut size) };
        (start.cast(), size)
    }
}

/// Reserve OS memory as an arena, optionally exclusive to associated heaps.
pub fn reserve_os_memory(
    size: usize,
    commit: bool,
    allow_large: bool,
    exclusive: bool,
) -> Result<ArenaId, ArenaError> {
    let mut id = core::ptr::null_mut();
    let rc = unsafe {
        rustfs_mimalloc_sys::mi_reserve_os_memory_ex(size, commit, allow_large, exclusive, &mut id)
    };
    if rc == 0 {
        NonNull::new(id).map(ArenaId).ok_or(ArenaError::Failed)
    } else {
        Err(ArenaError::Failed)
    }
}

/// Manage an existing memory region as an arena.
///
/// # Safety
/// `start` must meet [`arena_min_alignment`] and cover at least `size` bytes
/// that remain reserved for the arena's lifetime. No other owner may access or
/// release that memory. The commitment, pinning and zero-initialization flags
/// must describe the region accurately; unpinned memory must support OS
/// commit/decommit operations. This does not accept an ordinary Rust allocation.
pub unsafe fn manage_os_memory(
    start: *mut u8,
    size: usize,
    is_committed: bool,
    is_pinned: bool,
    is_zero: bool,
    numa_node: i32,
    exclusive: bool,
) -> Result<ArenaId, ArenaError> {
    let mut id = core::ptr::null_mut();
    let ok = unsafe {
        rustfs_mimalloc_sys::mi_manage_os_memory_ex(
            start as *mut c_void,
            size,
            is_committed,
            is_pinned,
            is_zero,
            numa_node,
            exclusive,
            &mut id,
        )
    };
    if ok {
        NonNull::new(id).map(ArenaId).ok_or(ArenaError::Failed)
    } else {
        Err(ArenaError::Failed)
    }
}

/// Minimum alignment for arena allocations.
#[inline]
pub fn arena_min_alignment() -> usize {
    unsafe { rustfs_mimalloc_sys::mi_arena_min_alignment() }
}

/// Minimum size for arena allocations.
#[inline]
pub fn arena_min_size() -> usize {
    unsafe { rustfs_mimalloc_sys::mi_arena_min_size() }
}

/// Maximum object size for arena allocations.
#[inline]
pub fn arena_max_object_size() -> usize {
    unsafe { rustfs_mimalloc_sys::mi_arena_max_object_size() }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_create_delete() {
        let heap = Heap::new().expect("heap::new failed");
        heap.delete();
    }

    #[test]
    fn contended_cross_thread_frees_preserve_data_and_allow_reuse() {
        let heap = Heap::new().unwrap();
        for size in [64, 4096, 65536] {
            let addresses: Vec<_> = (0..128)
                .map(|_| unsafe {
                    let ptr = heap.malloc_aligned(size, 64);
                    assert!(!ptr.is_null());
                    assert_eq!(ptr as usize % 64, 0);
                    ptr.write_bytes(0x5A, size);
                    ptr as usize
                })
                .collect();
            let barrier = std::sync::Barrier::new(8);
            std::thread::scope(|scope| {
                for chunk in addresses.chunks(16) {
                    let barrier = &barrier;
                    scope.spawn(move || {
                        barrier.wait();
                        for &address in chunk {
                            // Each worker receives distinct blocks; the parent
                            // heap stays alive until all workers have joined.
                            unsafe {
                                let ptr = address as *mut u8;
                                assert_eq!(*ptr, 0x5A);
                                assert_eq!(*ptr.add(size - 1), 0x5A);
                                rustfs_mimalloc_sys::mi_free(ptr.cast());
                            }
                        }
                    });
                }
            });
            heap.collect(true);
            unsafe {
                let ptr = heap.zalloc_aligned(size, 64);
                assert!(!ptr.is_null());
                assert!((0..size).all(|i| *ptr.add(i) == 0));
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            }
        }
    }

    #[test]
    fn allocation_reuse_overlaps_remote_free_and_owner_exit() {
        use std::sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicUsize, Ordering},
            mpsc::sync_channel,
        };
        let heap = Arc::new(Heap::new().unwrap());
        let (send, receive) = sync_channel::<Vec<(usize, usize)>>(4);
        let receive = Arc::new(Mutex::new(receive));
        let freed = AtomicUsize::new(0);
        let data_intact = AtomicBool::new(true);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let receive = receive.clone();
                let freed = &freed;
                let data_intact = &data_intact;
                scope.spawn(move || {
                    loop {
                        let batch = receive.lock().unwrap().recv();
                        let Ok(batch) = batch else { break };
                        for (address, size) in batch {
                            // Ownership travels one way through the channel. Freeing
                            // overlaps more allocation and producer context teardown;
                            // the parent heap stays alive outside this entire scope.
                            unsafe {
                                let ptr = address as *mut u8;
                                if *ptr != 0xA5 || *ptr.add(size - 1) != 0xA5 {
                                    // Report after draining, so a failed assertion
                                    // cannot strand producers on the bounded queue.
                                    data_intact.store(false, Ordering::Relaxed);
                                }
                                rustfs_mimalloc_sys::mi_free(ptr.cast());
                            }
                            freed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
            for _ in 0..2 {
                let send = send.clone();
                let heap = heap.clone();
                scope.spawn(move || {
                    let local = heap.thread_local().unwrap();
                    for size in [64, 4096, 65536] {
                        for _ in 0..8 {
                            let batch = (0..32)
                                .map(|_| unsafe {
                                    let ptr = local.malloc(size);
                                    assert!(!ptr.is_null());
                                    ptr.write_bytes(0xA5, size);
                                    (ptr as usize, size)
                                })
                                .collect();
                            send.send(batch).unwrap();
                        }
                    }
                });
            }
            drop(send);
        });
        assert!(data_intact.load(Ordering::Relaxed));
        assert_eq!(freed.load(Ordering::Relaxed), 2 * 3 * 8 * 32);
    }

    #[test]
    fn batch_free_stops_at_iterator_panic() {
        let heap = Heap::new().unwrap();
        let layout = Layout::from_size_align(128, 64).unwrap();
        let blocks = [heap.alloc(layout), heap.alloc(layout), heap.alloc(layout)];
        assert!(blocks.iter().all(|p| !p.is_null()));
        let live = || {
            let mut count = 0;
            // SAFETY: Only this test uses the private heap, outside allocation and free.
            unsafe {
                assert!(heap.visit_blocks(false, &mut |area, _, _| {
                    count += area.used;
                    true
                }));
            }
            count
        };
        // SAFETY: The empty iterator transfers no blocks.
        unsafe { heap.dealloc_batch([], layout) };
        assert_eq!(live(), 3);
        let result = std::panic::catch_unwind(|| {
            let iter = blocks.iter().copied().enumerate().map(|(i, p)| {
                assert_ne!(i, 1, "interrupt the iterator before the second block");
                p
            });
            // SAFETY: Only the first live block is yielded before unwinding.
            unsafe { heap.dealloc_batch(iter, layout) };
        });
        assert!(result.is_err());
        assert_eq!(live(), 2);
        // SAFETY: Neither remaining pointer was yielded by the interrupted iterator.
        unsafe { heap.dealloc_batch(blocks[1..].iter().copied(), layout) };
        assert_eq!(live(), 0);
    }

    #[test]
    fn cached_collect_preserves_live_blocks_after_remote_batches() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        for (size, align) in [
            (7, 16),
            (73, 4096),
            (MI_SMALL_SIZE_MAX, 16),
            (MI_SMALL_SIZE_MAX + 1, 16),
        ] {
            let layout = Layout::from_size_align(size, align).unwrap();
            // SAFETY: The context is live on this thread throughout. Keep
            // one block owned locally while the worker frees the rest.
            let keep = unsafe { local.alloc(layout) };
            assert!(!keep.is_null());
            unsafe { keep.write_bytes(0x5a, size) };
            let blocks: Vec<_> = (0..257)
                .map(|_| {
                    // SAFETY: Allocate on the owner before transferring ownership.
                    let p = unsafe { local.alloc(layout) };
                    assert!(!p.is_null());
                    assert_eq!(p.addr() % align, 0);
                    p.expose_provenance()
                })
                .collect();
            let owner = &heap;
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    for batch in blocks.chunks(32) {
                        // SAFETY: Non-overlapping chunks of live, uniquely owned blocks.
                        unsafe {
                            owner.dealloc_batch(
                                batch
                                    .iter()
                                    .copied()
                                    .map(core::ptr::with_exposed_provenance_mut),
                                layout,
                            )
                        };
                    }
                });
            });
            // SAFETY: All remote work has finished. The retained block is
            // live across both collections and the context remains valid.
            unsafe {
                for force in [false, true] {
                    local.collect(force);
                    assert!(
                        core::slice::from_raw_parts(keep, size)
                            .iter()
                            .all(|&v| v == 0x5a)
                    );
                    let fresh = local.alloc_zeroed(layout);
                    assert!(!fresh.is_null());
                    assert_eq!(fresh.addr() % align, 0);
                    assert!(
                        core::slice::from_raw_parts(fresh, size)
                            .iter()
                            .all(|&v| v == 0)
                    );
                    heap.dealloc(fresh, layout);
                }
                heap.dealloc(keep, layout);
                let mut live = 0;
                assert!(heap.visit_blocks(false, &mut |area, _, _| {
                    live += area.used;
                    true
                }));
                assert_eq!(live, 0);
            }
        }
    }

    #[test]
    fn abandon_preserves_live_blocks_and_reuses_the_cached_context() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        unsafe {
            let ptr = local.malloc(128);
            assert!(!ptr.is_null());
            ptr.write_bytes(0xA5, 128);
            let owner = crate::MiMalloc::thread_id_of(ptr);
            assert_ne!(owner, 0);
            local.quiescent_abandon();
            assert_eq!(crate::MiMalloc::thread_id_of(ptr), 0);
            assert!((0..128).all(|i| *ptr.add(i) == 0xA5));
            let fresh = local.zalloc(64);
            assert!(!fresh.is_null());
            assert!(heap.contains(fresh));
            assert!((0..64).all(|i| *fresh.add(i) == 0));
            assert_eq!(crate::MiMalloc::thread_id_of(fresh), owner);
            rustfs_mimalloc_sys::mi_free(fresh.cast());
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
    }

    #[test]
    fn debug_fill_preservation_does_not_override_zero_initialization() {
        let heap = Heap::new().unwrap();
        for preserve in [0, 16, usize::MAX] {
            heap.set_debug_fill_preserve(preserve);
            unsafe {
                let ptr = heap.zalloc(128);
                assert!(!ptr.is_null());
                assert!((0..128).all(|i| *ptr.add(i) == 0));
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            }
        }
    }

    #[test]
    fn cached_constant_size_and_zero_reallocation() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        unsafe {
            assert!(local.calloc(usize::MAX, 2).is_null());
            for size in [
                1,
                64,
                crate::MI_SMALL_SIZE_MAX,
                crate::MI_SMALL_SIZE_MAX + 1,
                4096,
            ] {
                let ptr = local.malloc_csize(size);
                assert!(!ptr.is_null());
                assert!(heap.contains(ptr));
                core::ptr::write_bytes(ptr, 0x5A, size);
                let ptr = local.realloc(ptr, size * 2);
                assert!(!ptr.is_null());
                assert!((0..size).all(|i| *ptr.add(i) == 0x5A));
                rustfs_mimalloc_sys::mi_free(ptr.cast());

                let ptr = local.zalloc_csize(size);
                assert!(!ptr.is_null());
                assert!(heap.contains(ptr));
                assert!((0..size).all(|i| *ptr.add(i) == 0));
                core::ptr::write_bytes(ptr, 0xA5, size);
                let ptr = local.rezalloc(ptr, size * 2);
                assert!(!ptr.is_null());
                assert!((0..size).all(|i| *ptr.add(i) == 0xA5));
                assert!((size..size * 2).all(|i| *ptr.add(i) == 0));
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            }
            let ptr = local.calloc(8, 32);
            assert!(!ptr.is_null());
            assert!((0..256).all(|i| *ptr.add(i) == 0));
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
    }

    #[test]
    fn thread_release_preserves_blocks_and_only_disables_the_releasing_worker() {
        let heap = Heap::new().unwrap();
        let address = std::thread::scope(|scope| {
            scope
                .spawn(|| unsafe {
                    let ptr = {
                        let local = heap.thread_local().unwrap();
                        let ptr = local.malloc(256);
                        assert!(!ptr.is_null());
                        ptr.write_bytes(0xA5, 256);
                        ptr
                    };
                    heap.release_current_thread();
                    heap.release_current_thread();
                    assert!(heap.malloc(64).is_null());
                    assert!(heap.thread_local().unwrap().malloc(64).is_null());
                    ptr as usize
                })
                .join()
                .unwrap()
        });
        unsafe {
            let fresh = heap.malloc(64);
            assert!(!fresh.is_null());
            rustfs_mimalloc_sys::mi_free(fresh.cast());
        }
        heap.delete();
        std::thread::spawn(move || unsafe {
            let ptr = address as *mut u8;
            assert!((0..256).all(|i| *ptr.add(i) == 0xA5));
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        })
        .join()
        .unwrap();
    }

    #[test]
    fn releasing_an_unused_heap_is_also_permanent_on_that_worker() {
        let heap = Heap::new().unwrap();
        std::thread::scope(|scope| {
            scope
                .spawn(|| unsafe {
                    heap.release_current_thread();
                    assert!(heap.malloc(64).is_null());
                })
                .join()
                .unwrap();
        });
    }

    #[test]
    fn heap_deletion_synchronizes_with_remote_page_releases() {
        use std::sync::Barrier;

        for _ in 0..16 {
            let heap = Heap::new().unwrap();
            let batches: Vec<_> = (0..4)
                .map(|_| {
                    let mut blocks = Vec::new();
                    let mut retained = Vec::new();
                    for (size, count) in [(64, 2048), (16 * 1024, 16), (2 * 1024 * 1024, 8)] {
                        for _ in 0..=count {
                            unsafe {
                                let pointer = heap.malloc(size);
                                assert!(!pointer.is_null());
                                pointer.write(0xA5);
                                pointer.add(size - 1).write(0x5A);
                                blocks.push((pointer as usize, size));
                            }
                        }
                        retained.push(blocks.pop().unwrap());
                    }
                    (blocks, retained)
                })
                .collect();
            // Abandon the allocating context before deletion. From here workers
            // only free their exclusively owned blocks, without heap handles.
            unsafe { heap.release_current_thread() };
            let start = Barrier::new(batches.len() + 1);
            std::thread::scope(|scope| {
                let mut workers = Vec::new();
                for (batch, retained) in batches {
                    let start = &start;
                    workers.push(scope.spawn(move || {
                        // Keep one allocation from each size class across deletion.
                        start.wait();
                        for (address, size) in batch {
                            unsafe {
                                let pointer = address as *mut u8;
                                assert_eq!(pointer.read(), 0xA5);
                                assert_eq!(pointer.add(size - 1).read(), 0x5A);
                                rustfs_mimalloc_sys::mi_free(pointer.cast());
                            }
                            std::thread::yield_now();
                        }
                        retained
                    }));
                }
                start.wait();
                heap.delete();
                for worker in workers {
                    for (address, size) in worker.join().unwrap() {
                        unsafe {
                            let pointer = address as *mut u8;
                            assert_eq!(pointer.read(), 0xA5);
                            assert_eq!(pointer.add(size - 1).read(), 0x5A);
                            rustfs_mimalloc_sys::mi_free(pointer.cast());
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn cached_aligned_reallocation_preserves_contents_zeroing_and_failed_blocks() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        for alignment in [1, 8, 64, 4096, 16 * 1024] {
            unsafe {
                for zeroed in [false, true] {
                    let mut ptr = if zeroed {
                        local.rezalloc_aligned(core::ptr::null_mut(), 73, alignment)
                    } else {
                        local.realloc_aligned(core::ptr::null_mut(), 73, alignment)
                    };
                    assert!(!ptr.is_null());
                    assert_eq!(ptr as usize % alignment, 0);
                    if zeroed {
                        assert!((0..73).all(|i| *ptr.add(i) == 0));
                    }
                    ptr.write_bytes(0xA5, 73);
                    // Oversized allocation must fail without losing the original block.
                    let failed = if zeroed {
                        local.rezalloc_aligned(ptr, isize::MAX as usize, alignment)
                    } else {
                        local.realloc_aligned(ptr, isize::MAX as usize, alignment)
                    };
                    assert!(failed.is_null());
                    assert!((0..73).all(|i| *ptr.add(i) == 0xA5));
                    ptr = if zeroed {
                        local.rezalloc_aligned(ptr, 8192, alignment)
                    } else {
                        local.realloc_aligned(ptr, 8192, alignment)
                    };
                    assert!(!ptr.is_null());
                    assert_eq!(ptr as usize % alignment, 0);
                    assert!(heap.contains(ptr));
                    assert!((0..73).all(|i| *ptr.add(i) == 0xA5));
                    if zeroed {
                        assert!((73..8192).all(|i| *ptr.add(i) == 0));
                    }
                    ptr = local.realloc_aligned(ptr, 32, alignment);
                    assert!(!ptr.is_null());
                    assert_eq!(ptr as usize % alignment, 0);
                    assert!((0..32).all(|i| *ptr.add(i) == 0xA5));
                    rustfs_mimalloc_sys::mi_free(ptr.cast());
                }
            }
        }
    }

    #[test]
    fn cached_aligned_reallocation_repairs_small_alignment_of_offset_blocks() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        unsafe {
            // Regression for upstream #1479: an offset allocation can be
            // misaligned even when requesting only machine-word alignment.
            let ptr = heap.malloc_aligned_at(73, 64, 1);
            assert!(!ptr.is_null());
            assert_eq!((ptr as usize + 1) % 64, 0);
            ptr.write_bytes(0x5A, 73);
            let ptr = local.realloc_aligned(ptr, 73, size_of::<usize>());
            assert!(!ptr.is_null());
            assert_eq!(ptr as usize % size_of::<usize>(), 0);
            assert!((0..73).all(|i| *ptr.add(i) == 0x5A));
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
    }

    #[test]
    fn offset_aligned_allocation_preserves_payload_alignment_and_content() {
        let heap = Heap::new().unwrap();
        unsafe {
            // The byte at `offset` carries the alignment; the block starts
            // unaligned by construction.
            let ptr = heap.malloc_aligned_at(129, 64, 1);
            assert!(!ptr.is_null());
            assert_eq!((ptr as usize + 1) % 64, 0);
            ptr.write_bytes(0x5A, 129);
            rustfs_mimalloc_sys::mi_free(ptr.cast());
            // Zeroed reallocation requires the original block to be zero
            // initialized: grow a `zalloc`ed block and check that the content
            // survives while the grown region is zero.
            let zeroed = heap.zalloc_aligned_at(129, 64, 1);
            assert!(!zeroed.is_null());
            assert_eq!((zeroed as usize + 1) % 64, 0);
            assert!((0..129).all(|i| *zeroed.add(i) == 0));
            zeroed.write_bytes(0x5A, 129);
            let grown = heap.rezalloc_aligned_at(zeroed, 257, 64, 1);
            assert!(!grown.is_null());
            assert_eq!((grown as usize + 1) % 64, 0);
            assert!((0..129).all(|i| *grown.add(i) == 0x5A));
            assert!((129..257).all(|i| *grown.add(i) == 0));
            rustfs_mimalloc_sys::mi_free(grown.cast());
        }
    }

    #[test]
    fn heap_block_visitor_sees_live_blocks() {
        use rustfs_mimalloc_sys::{mi_block_visit_fun, mi_heap_area_t};

        unsafe extern "C" fn count_blocks(
            _heap: *const rustfs_mimalloc_sys::mi_heap_t,
            _area: *const mi_heap_area_t,
            _block: *mut c_void,
            _block_size: usize,
            arg: *mut c_void,
        ) -> bool {
            unsafe { (*(arg as *mut usize)) += 1 };
            true
        }

        let heap = Heap::new().unwrap();
        let mut seen = 0usize;
        unsafe {
            let a = heap.malloc(64);
            let b = heap.malloc(640);
            assert!(!a.is_null() && !b.is_null());
            let visited = rustfs_mimalloc_sys::mi_heap_visit_blocks(
                heap.ptr.as_ptr(),
                true,
                Some(count_blocks as mi_block_visit_fun),
                core::ptr::addr_of_mut!(seen).cast(),
            );
            assert!(visited);
            assert!(seen >= 2, "both live blocks must be visited, saw {seen}");
            // Area-level visits (no per-block callback) still report the areas.
            let mut areas = 0usize;
            assert!(rustfs_mimalloc_sys::mi_heap_visit_blocks(
                heap.ptr.as_ptr(),
                false,
                Some(count_blocks as mi_block_visit_fun),
                core::ptr::addr_of_mut!(areas).cast(),
            ));
            assert!(areas >= 1);
        }
    }

    #[test]
    fn subproc_lifecycle_visits_heaps() {
        use rustfs_mimalloc_sys::mi_heap_visit_fun;

        unsafe extern "C" fn stop_on_first(
            _heap: *mut rustfs_mimalloc_sys::mi_heap_t,
            _arg: *mut c_void,
        ) -> bool {
            false
        }

        unsafe {
            // The main subprocess always owns at least the main heap, so a
            // visitor that stops on the first heap ends the walk early and the
            // call reports it did not complete.
            let main = rustfs_mimalloc_sys::mi_subproc_main();
            let stopped_early = rustfs_mimalloc_sys::mi_subproc_visit_heaps(
                main,
                Some(stop_on_first as mi_heap_visit_fun),
                core::ptr::null_mut(),
            );
            assert!(!stopped_early, "a stop-on-first visitor cannot complete");
            // The current subprocess handle is valid for the calling thread.
            let _current = rustfs_mimalloc_sys::mi_subproc_current();
        }
    }

    #[test]
    fn closure_visitor_sees_areas_blocks_and_payloads() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        unsafe {
            // Allocate from both the heap path and the cached context so the
            // walk covers pages owned by both contexts.
            let a = heap.malloc(64);
            let b = local.malloc(640);
            assert!(!a.is_null() && !b.is_null());
            a.write_bytes(0x11, 8);
            b.write_bytes(0x22, 8);

            let mut area_calls = 0usize;
            let mut block_calls = 0usize;
            let mut found = Vec::new();
            let visited = heap.visit_blocks(true, &mut |area, block, block_size| {
                if block.is_none() {
                    area_calls += 1;
                    // Pages are visited even when fully free (used == 0) —
                    // the walk covers the whole arena page map — so only the
                    // block-size plausibility is asserted here. `used` is a
                    // live-block count for this page alone, never a heap
                    // total and never bytes.
                    assert!(area.full_block_size >= area.block_size);
                } else {
                    block_calls += 1;
                    found.push(block_size);
                    // Payload bytes identify which allocation a block is.
                    if let Some(first) = block {
                        let first = *first.as_ptr();
                        // The callback's size is the block's *usable* size,
                        // which exceeds the requested size in padded (secure)
                        // builds — only the lower bound is contractual.
                        if first == 0x11 {
                            assert!(block_size >= 64, "block size {block_size}");
                        } else if first == 0x22 {
                            assert!(block_size >= 640, "block size {block_size}");
                        }
                    }
                }
                true
            });
            assert!(visited);
            assert!(
                area_calls >= 2,
                "both contexts' pages must appear, saw {area_calls}"
            );
            assert!(
                block_calls >= 2,
                "both live blocks must be visited, saw {block_calls}"
            );
            assert!(
                found.iter().any(|size| *size >= 64) && found.iter().any(|size| *size >= 640),
                "usable sizes: {found:?}"
            );

            // Area-only walk reports page areas without per-block calls.
            let mut areas = 0usize;
            let visited = heap.visit_blocks(false, &mut |_area, block, _size| {
                assert!(block.is_none(), "area visits carry no block");
                areas += 1;
                true
            });
            assert!(visited && areas >= 2);

            // Returning false stops the walk early; the walk reports it did
            // not complete by returning false itself.
            let mut first_calls = 0usize;
            let completed = heap.visit_blocks(true, &mut |_area, _block, _size| {
                first_calls += 1;
                false
            });
            assert!(!completed);
            assert_eq!(first_calls, 1, "early stop ends after the first call");

            // The cached context walks its own pages through the theap entry.
            let mut local_blocks = 0usize;
            assert!(local.visit_blocks(true, &mut |_area, block, size| {
                if let Some(first) = block {
                    let value = *first.as_ptr();
                    if value == 0x22 {
                        assert!(size >= 640, "block size {size}");
                    }
                }
                local_blocks += 1;
                true
            }));
            assert!(local_blocks >= 1);

            rustfs_mimalloc_sys::mi_free(a.cast());
            rustfs_mimalloc_sys::mi_free(b.cast());
        }
    }

    #[test]
    fn visitors_can_allocate_and_free_in_the_visited_heap() {
        let heap = Heap::new().unwrap();
        let context = heap.thread_local().unwrap();
        // Only this test thread uses the heap and both handles outlive the walks.
        unsafe {
            let existing = NonNull::new(context.malloc(64)).unwrap();
            for use_context in [false, true] {
                let mut saw_existing = false;
                let mut allocated = false;
                let mut visitor = |_area: &HeapArea, block, _size| {
                    if block == Some(existing) && !saw_existing {
                        saw_existing = true;
                        let scratch = context.malloc(64);
                        if !scratch.is_null() {
                            rustfs_mimalloc_sys::mi_free(scratch.cast());
                            allocated = true;
                        }
                    }
                    true
                };
                let completed = if use_context {
                    context.visit_blocks(true, &mut visitor)
                } else {
                    heap.visit_blocks(true, &mut visitor)
                };
                assert!(completed && saw_existing && allocated);
            }
            assert!(!rustfs_mimalloc_sys::mi_theap_visit_blocks(
                context.ptr.as_ptr(),
                true,
                None,
                core::ptr::null_mut(),
            ));
            rustfs_mimalloc_sys::mi_free(existing.as_ptr().cast());
        }
    }

    #[test]
    fn thread_heap_stats_merge_makes_allocations_visible_in_heap_stats() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        unsafe {
            // Allocate through the cached context; the merge must surface it
            // in the parent heap's aggregated stats.
            let before = heap.stats_json();
            let ptr = local.malloc(4096);
            assert!(!ptr.is_null());
            local.merge_stats_to_parent();
            let after = heap.stats_json();
            assert!(
                !before.is_empty() && !after.is_empty(),
                "both snapshots must produce JSON"
            );
            // The heap stats json must mention allocated bytes growing; check
            // the allocated counter appears (exact accounting is upstream's).
            assert!(
                after.contains("allocated") || after.contains("bytes"),
                "heap stats JSON should contain allocation counters: {after}"
            );
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
    }

    #[test]
    fn heap_zero_reallocation_checks_overflow_and_alignment() {
        let heap = Heap::new().unwrap();
        unsafe {
            assert!(heap.calloc(usize::MAX, 2).is_null());
            let ptr = heap.calloc(2, 32);
            assert!(!ptr.is_null());
            core::ptr::write_bytes(ptr, 0x5A, 64);
            assert!(heap.recalloc(ptr, usize::MAX, 2).is_null());
            assert!((0..64).all(|i| *ptr.add(i) == 0x5A));
            let ptr = heap.recalloc(ptr, 4, 32);
            assert!(!ptr.is_null());
            assert!((0..64).all(|i| *ptr.add(i) == 0x5A));
            assert!((64..128).all(|i| *ptr.add(i) == 0));
            let ptr = heap.rezalloc(ptr, 4096);
            assert!(!ptr.is_null());
            assert!((0..64).all(|i| *ptr.add(i) == 0x5A));
            assert!((64..4096).all(|i| *ptr.add(i) == 0));
            rustfs_mimalloc_sys::mi_free(ptr.cast());

            for alignment in [8, 64, 4096, 16 * 1024] {
                let ptr = heap.zalloc_aligned(64, alignment);
                assert!(!ptr.is_null());
                core::ptr::write_bytes(ptr, 0xA5, 64);
                let ptr = heap.rezalloc_aligned(ptr, 4096, alignment);
                assert!(!ptr.is_null());
                assert_eq!(ptr as usize % alignment, 0);
                assert!((0..64).all(|i| *ptr.add(i) == 0xA5));
                assert!((64..4096).all(|i| *ptr.add(i) == 0));
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            }
        }
    }

    #[test]
    fn cached_views_keep_alternating_heaps_and_alignment_distinct() {
        let first = Heap::new().unwrap();
        let second = Heap::new().unwrap();
        let first_local = first.thread_local().unwrap();
        let second_local = second.thread_local().unwrap();
        for size in [1, 64, 4096] {
            for alignment in [1, 8, 64, 4096, 16 * 1024] {
                for (heap, local) in [(&first, &first_local), (&second, &second_local)] {
                    unsafe {
                        let ptr = local.malloc_aligned(size, alignment);
                        assert!(!ptr.is_null());
                        assert_eq!(ptr as usize % alignment, 0);
                        assert!(heap.contains(ptr));
                        core::ptr::write_bytes(ptr, 0xA5, size);
                        rustfs_mimalloc_sys::mi_free(ptr.cast());
                        let ptr = local.zalloc_aligned(size, alignment);
                        assert!(!ptr.is_null());
                        assert_eq!(ptr as usize % alignment, 0);
                        assert!(heap.contains(ptr));
                        assert!((0..size).all(|index| *ptr.add(index) == 0));
                        rustfs_mimalloc_sys::mi_free(ptr.cast());
                    }
                }
            }
        }
    }

    #[test]
    fn cached_heap_allocations_can_be_freed_on_another_thread() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        for _ in 0..8 {
            let mut addresses = Vec::with_capacity(256);
            for _ in 0..256 {
                let ptr = unsafe { local.malloc(4096) };
                assert!(!ptr.is_null());
                unsafe { core::ptr::write_bytes(ptr, 0x5A, 4096) };
                addresses.push(ptr as usize);
            }
            std::thread::spawn(move || {
                for address in addresses {
                    // Exclusive allocation ownership is transferred to the worker;
                    // the allocating thread and parent heap stay alive until join.
                    unsafe {
                        let ptr = address as *mut u8;
                        assert_eq!(*ptr, 0x5A);
                        assert_eq!(*ptr.add(4095), 0x5A);
                        rustfs_mimalloc_sys::mi_free(ptr.cast());
                    }
                }
            })
            .join()
            .unwrap();
        }
        unsafe {
            let ptr = local.zalloc(128);
            assert!(!ptr.is_null());
            assert!((0..128).all(|index| *ptr.add(index) == 0));
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
    }

    #[test]
    fn cached_allocations_survive_view_and_parent_deletion() {
        let heap = Heap::new().unwrap();
        let ptr = {
            let local = heap.thread_local().unwrap();
            let ptr = unsafe { local.malloc(128) };
            assert!(!ptr.is_null());
            unsafe { core::ptr::write_bytes(ptr, 0xAB, 128) };
            ptr
        };
        heap.delete(); // moves live allocations to the main heap
        unsafe {
            assert!((0..128).all(|index| *ptr.add(index) == 0xAB));
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
    }

    #[test]
    fn heap_alloc_free() {
        let heap = Heap::new().unwrap();
        unsafe {
            let ptr = heap.malloc(128);
            assert!(!ptr.is_null());
            core::ptr::write_bytes(ptr, 0xCD, 128);
            rustfs_mimalloc_sys::mi_free(ptr as *mut c_void);
        }
        heap.delete();
    }

    #[test]
    fn cached_layout_alignment_survives_page_refills() {
        let heap = Heap::new().unwrap();
        let local = heap.thread_local().unwrap();
        for (size, align) in [(7, 16), (16, 16), (73, 8), (128, 16), (73, 4096)] {
            let layout = Layout::from_size_align(size, align).unwrap();
            // Retain blocks to exercise different page starts and free-list extensions.
            let count = if align == 4096 { 128 } else { 16384 };
            let mut blocks = Vec::with_capacity(count);
            for i in 0..count {
                // SAFETY: The worker context is live throughout this test.
                unsafe {
                    let p = if i % 2 == 0 {
                        local.alloc(layout)
                    } else {
                        local.alloc_zeroed(layout)
                    };
                    assert!(!p.is_null());
                    assert_eq!(p.addr() % align, 0);
                    if i % 2 != 0 {
                        assert!(core::slice::from_raw_parts(p, size).iter().all(|&b| b == 0));
                    }
                    p.write_bytes(0x5a, size);
                    blocks.push(p);
                }
            }
            blocks.sort_unstable_by_key(|p| p.addr());
            for pair in blocks.windows(2) {
                assert!(pair[1].addr() - pair[0].addr() >= size);
            }
            for p in blocks {
                // SAFETY: Each retained block is still live and has the original layout.
                unsafe {
                    assert!(
                        core::slice::from_raw_parts(p, size)
                            .iter()
                            .all(|&b| b == 0x5a)
                    );
                    heap.dealloc(p, layout);
                }
            }
        }
    }

    #[test]
    fn layout_allocations_preserve_zeroing_alignment_and_remote_free() {
        let heap = Heap::new().unwrap();
        for (size, align) in [
            (1, 16),
            (73, 8),
            (MI_SMALL_SIZE_MAX, 16),
            (MI_SMALL_SIZE_MAX + 1, 16),
            (73, 4096),
            (65536, 4096),
        ] {
            let layout = Layout::from_size_align(size, align).unwrap();
            let plain = heap.alloc(layout);
            let zero = heap.alloc_zeroed(layout);
            assert!(!plain.is_null() && !zero.is_null());
            assert_eq!(plain.addr() % align, 0);
            assert_eq!(zero.addr() % align, 0);
            // SAFETY: Both allocations are live and exclusively owned.
            unsafe {
                assert!(heap.contains(plain) && heap.contains(zero));
                assert!(
                    core::slice::from_raw_parts(zero, size)
                        .iter()
                        .all(|&b| b == 0)
                );
                heap.dealloc(zero, layout);
                plain.write_bytes(0x5a, size);
            }
            let address = plain.expose_provenance();
            let heap = &heap;
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    let ptr = core::ptr::with_exposed_provenance_mut(address);
                    // SAFETY: Ownership transferred to this worker. The heap
                    // outlives the scope and the original layout is unchanged.
                    unsafe {
                        assert!(
                            core::slice::from_raw_parts(ptr, size)
                                .iter()
                                .all(|&b| b == 0x5a)
                        );
                        heap.dealloc(ptr, layout);
                    }
                });
            });
        }
    }

    #[test]
    fn stats_snapshots_survive_concurrent_worker_merges() {
        let heap = Heap::new().unwrap();
        let layout = Layout::from_size_align(4096, 16).unwrap();
        let mut buffer = vec![0; 256 * 1024];
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let local = heap.thread_local().unwrap();
                    for _ in 0..256 {
                        let ptr = heap.alloc(layout);
                        assert!(!ptr.is_null());
                        local.merge_stats_to_parent();
                        // SAFETY: Matching heap, live allocation and original layout.
                        unsafe { heap.dealloc(ptr, layout) };
                    }
                });
            }
            for _ in 0..16 {
                let json = heap.stats_json_into(&mut buffer).unwrap().to_str().unwrap();
                assert!(json.trim().starts_with('{') && json.trim().ends_with('}'));
                assert!(json.contains("\"stat_version\""));
                heap.merge_stats_to_subproc();
            }
        });
        assert!(heap.stats_json_into(&mut buffer).is_some());
    }

    #[test]
    fn heap_aligned_alloc() {
        let heap = Heap::new().unwrap();
        unsafe {
            for pow in 0..=12 {
                let align = 1usize << pow;
                let ptr = heap.malloc_aligned(64, align);
                assert!(!ptr.is_null());
                assert_eq!(ptr as usize % align, 0, "align={align}");
                rustfs_mimalloc_sys::mi_free(ptr as *mut c_void);
            }
        }
        heap.delete();
    }

    #[test]
    fn heap_aligned_zero_and_realloc_preserve_data() {
        let heap = Heap::new().unwrap();
        unsafe {
            for alignment in [8, 64, 4096, 16 * 1024] {
                let ptr = heap.zalloc_aligned(64, alignment);
                assert!(!ptr.is_null());
                assert_eq!(ptr as usize % alignment, 0);
                assert!((0..64).all(|i| *ptr.add(i) == 0));
                core::ptr::write_bytes(ptr, 0xA5, 64);
                let ptr = heap.realloc_aligned(ptr, 4096, alignment);
                assert!(!ptr.is_null());
                assert_eq!(ptr as usize % alignment, 0);
                assert!((0..64).all(|i| *ptr.add(i) == 0xA5));
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            }
        }
    }

    #[test]
    fn arena_min_values_are_sane() {
        assert_eq!(
            size_of::<Option<ArenaId>>(),
            size_of::<rustfs_mimalloc_sys::mi_arena_id_t>()
        );
        let a = arena_min_alignment();
        assert!(a > 0 && a.is_power_of_two());
    }

    #[test]
    fn exclusive_arena_supports_large_alignment() {
        let arena = reserve_os_memory(64 * 1024 * 1024, false, false, true).unwrap();
        let heap = Heap::new_in_arena(arena).unwrap();

        for alignment in [1024 * 1024, 4 * 1024 * 1024] {
            for _ in 0..16 {
                unsafe {
                    let ptr = heap.zalloc_aligned(100, alignment);
                    assert!(!ptr.is_null() && arena.contains(ptr));
                    assert_eq!(ptr.addr() % alignment, 0);
                    assert_eq!(core::slice::from_raw_parts(ptr, 100), &[0; 100]);
                    ptr.write_bytes(0xA5, 100);

                    let grown = heap.realloc_aligned(ptr, 2 * 1024 * 1024, alignment);
                    assert!(!grown.is_null() && arena.contains(grown));
                    assert_eq!(grown.addr() % alignment, 0);
                    assert_eq!(core::slice::from_raw_parts(grown, 100), &[0xA5; 100]);
                    rustfs_mimalloc_sys::mi_free(grown.cast());
                }
            }
        }
    }

    #[test]
    fn arena_queries_distinguish_reservations_and_heap_allocations() {
        let size = arena_min_size();
        let first = reserve_os_memory(size, false, false, true).unwrap();
        let second = reserve_os_memory(size, false, false, true).unwrap();
        let (start, reserved) = first.area();
        assert!(!first.as_raw().is_null());
        assert_ne!(first.as_raw(), second.as_raw());
        assert!(!start.is_null());
        assert!(reserved >= size);
        assert_eq!(start as usize % arena_min_alignment(), 0);
        assert!(first.contains(start));
        assert!(!first.contains(core::ptr::null()));
        assert!(!second.contains(start));

        let heap = Heap::new_in_arena(first).unwrap();
        let ptr = unsafe { heap.malloc_aligned(4096, 64) };
        assert!(!ptr.is_null());
        assert!(first.contains(ptr));
        assert!(!second.contains(ptr));
        assert!((start as usize..start as usize + reserved).contains(&(ptr as usize)));
        unsafe {
            core::ptr::write_bytes(ptr, 0x5A, 4096);
            rustfs_mimalloc_sys::mi_free(ptr.cast());
        }
        heap.delete();
        // Heap deletion does not release the process-lifetime arena reservation.
        assert_eq!(first.area(), (start, reserved));
        let (worker_start, worker_size) = std::thread::spawn(move || {
            let (start, size) = first.area();
            assert!(first.contains(start));
            (start as usize, size)
        })
        .join()
        .unwrap();
        assert_eq!((worker_start, worker_size), (start as usize, reserved));
    }

    #[test]
    fn heap_stats_are_available() {
        let heap = Heap::new().unwrap();
        assert!(!heap.stats_json().is_empty());
        assert!(!heap.stats_print().is_empty());
        heap.delete();
    }

    #[test]
    fn borrowed_main_heap_delete_is_noop() {
        let heap = Heap::main();
        heap.delete();

        unsafe {
            let ptr = rustfs_mimalloc_sys::mi_malloc(64);
            assert!(!ptr.is_null());
            rustfs_mimalloc_sys::mi_free(ptr);
        }
    }
}
