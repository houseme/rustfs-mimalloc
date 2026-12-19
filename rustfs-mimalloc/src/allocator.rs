use core::{
    alloc::{AllocError, Allocator, GlobalAlloc, Layout},
    ptr::NonNull,
};

use crate::{MI_MAX_ALIGN_SIZE, MI_WORD_ALIGN, MiMalloc, heap::Heap, ordinary_alloc_covers};
use rustfs_mimalloc_sys as sys;

/// A mimalloc allocator that exposes the full usable size of each allocation.
///
/// With Rust's [Allocator] API, containers can use the extra capacity in
/// mimalloc size classes before growing.
#[derive(Clone, Copy, Debug, Default)]
pub struct MiMallocExcess;

type Block = Result<NonNull<[u8]>, AllocError>;

#[inline]
fn block(ptr: *mut u8, len: usize) -> Block {
    NonNull::new(ptr)
        .map(|ptr| NonNull::slice_from_raw_parts(ptr, len.min(isize::MAX as usize)))
        .ok_or(AllocError)
}

#[inline]
fn empty(layout: Layout) -> NonNull<[u8]> {
    NonNull::slice_from_raw_parts(layout.dangling_ptr(), 0)
}

#[inline]
unsafe fn free(ptr: NonNull<u8>, layout: Layout) {
    // Allocator accepts a fitting layout. A sized native free requires the
    // original allocation size, which may differ for MiMallocExcess.
    if layout.size() != 0 {
        unsafe { sys::mi_free(ptr.as_ptr().cast()) };
    }
}

#[inline]
unsafe fn clear_tail(block: NonNull<[u8]>, initialized: usize) {
    if initialized < block.len() {
        unsafe {
            block
                .cast::<u8>()
                .as_ptr()
                .add(initialized)
                .write_bytes(0, block.len() - initialized);
        }
    }
}

#[inline(always)]
unsafe fn resize<A: Allocator>(
    allocator: &A,
    ptr: NonNull<u8>,
    old: Layout,
    new: Layout,
    native: unsafe fn(&A, *mut u8, Layout, Layout) -> Block,
) -> Block {
    if old.size() == 0 {
        return allocator.allocate(new);
    }
    if new.size() == 0 {
        unsafe { free(ptr, old) };
        return Ok(empty(new));
    }
    // SAFETY: Both layouts are nonempty and ptr belongs to this allocator.
    unsafe { native(allocator, ptr.as_ptr(), old, new) }
}

#[inline]
fn ordinary_resize_covers(old: Layout, new: Layout) -> bool {
    // Allocator never creates offset blocks. Word alignment is unconditional
    // and Layout already guarantees powers of two. For stricter alignments
    // check both an in-place resize and a replacement returned by malloc.
    new.align() <= MI_WORD_ALIGN
        || (new.align() <= MI_MAX_ALIGN_SIZE
            && new.align() <= old.align()
            && new.align() <= new.size())
}

macro_rules! resize_methods {
    ($native:path) => {
        #[inline]
        unsafe fn grow(&self, ptr: NonNull<u8>, old: Layout, new: Layout) -> Block {
            unsafe { resize(self, ptr, old, new, $native) }
        }

        #[inline]
        unsafe fn grow_zeroed(&self, ptr: NonNull<u8>, old: Layout, new: Layout) -> Block {
            if old.size() == 0 {
                // Native zeroed allocation can leave fresh OS pages untouched.
                return self.allocate_zeroed(new);
            }
            let allocation = unsafe { resize(self, ptr, old, new, $native) }?;
            unsafe { clear_tail(allocation, old.size()) };
            Ok(allocation)
        }

        #[inline]
        unsafe fn shrink(&self, ptr: NonNull<u8>, old: Layout, new: Layout) -> Block {
            unsafe { resize(self, ptr, old, new, $native) }
        }
    };
}

#[inline]
unsafe fn resize_global(_: &MiMalloc, ptr: *mut u8, old: Layout, layout: Layout) -> Block {
    // SAFETY: resize passes a live allocation and a nonzero size. Both
    // in-place and moving reallocations must satisfy the new alignment.
    let resized = unsafe {
        if ordinary_resize_covers(old, layout) {
            sys::mi_realloc(ptr.cast(), layout.size()).cast()
        } else {
            resize_aligned(ptr, old, layout)
        }
    };
    block(resized, layout.size())
}

/// Keep the extra native checks out of ordinary growth and shrinkage.
///
/// # Safety
/// The caller owns a live MiMalloc block matching `old`. Both layouts are nonempty.
unsafe fn resize_aligned(ptr: *mut u8, old: Layout, layout: Layout) -> *mut u8 {
    // Small over-aligned blocks can have significant alignment slack.
    // Bound retention to requests within MI_PAGE_MAX_START_BLOCK_ALIGN2.
    let align = layout.align();
    if align <= 4096 && old.align() == align && old.size() < align && layout.size() <= align {
        // SAFETY: The block is live, exclusively owned and already aligned.
        // mi_expand checks bounds and sampling but does not check heap identity.
        // Use the actual extent, which varies with the block's cache offset.
        unsafe {
            let usable = sys::mi_usable_size(ptr.cast());
            if usable > old.size()
                && usable >= layout.size()
                && let Some(context) = NonNull::new(sys::mi_theap_get_default())
                && let Some(heap) = NonNull::new(sys::mi_theap_get_heap(context.as_ptr()))
                && sys::mi_heap_of(ptr.cast()) == heap.as_ptr()
            {
                let expanded = MiMalloc::expand(ptr, layout.size());
                if !expanded.is_null() {
                    return expanded;
                }
            }
        }
    }
    // SAFETY: A failed expansion leaves the original allocation live.
    unsafe { sys::mi_realloc_aligned(ptr.cast(), layout.size(), align).cast() }
}

// SAFETY: The native allocator keeps live allocations valid across allocator
// instances. Positive sizes follow the GlobalAlloc allocation contract.
unsafe impl Allocator for MiMalloc {
    #[inline]
    fn allocate(&self, layout: Layout) -> Block {
        if layout.size() == 0 {
            return Ok(empty(layout));
        }
        block(unsafe { GlobalAlloc::alloc(self, layout) }, layout.size())
    }

    #[inline]
    fn allocate_zeroed(&self, layout: Layout) -> Block {
        if layout.size() == 0 {
            return Ok(empty(layout));
        }
        block(
            unsafe { GlobalAlloc::alloc_zeroed(self, layout) },
            layout.size(),
        )
    }

    #[inline]
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe { free(ptr, layout) };
    }

    resize_methods!(resize_global);
}

#[inline]
unsafe fn resize_excess(_: &MiMallocExcess, ptr: *mut u8, old: Layout, layout: Layout) -> Block {
    let mut usable = 0;
    // SAFETY: The block is live and exclusively owned. Both native calls
    // return the accessible capacity and keep the original on failure.
    let resized = unsafe {
        if ordinary_resize_covers(old, layout) {
            sys::mi_urealloc(
                ptr.cast(),
                layout.size(),
                core::ptr::null_mut(),
                &mut usable,
            )
        } else {
            sys::mi_urealloc_aligned(
                ptr.cast(),
                layout.size(),
                layout.align(),
                core::ptr::null_mut(),
                &mut usable,
            )
        }
    };
    block(resized.cast(), usable)
}

// SAFETY: The native usable-size APIs report the accessible extent.
// Zeroed methods initialize the entire extent returned to Rust.
unsafe impl Allocator for MiMallocExcess {
    #[inline]
    fn allocate(&self, layout: Layout) -> Block {
        if layout.size() == 0 {
            return Ok(empty(layout));
        }
        let mut usable = 0;
        let ptr = unsafe {
            if ordinary_alloc_covers(layout.align(), layout.size()) {
                sys::mi_umalloc(layout.size(), &mut usable)
            } else {
                sys::mi_umalloc_aligned(layout.size(), layout.align(), &mut usable)
            }
        };
        block(ptr.cast(), usable)
    }

    #[inline]
    fn allocate_zeroed(&self, layout: Layout) -> Block {
        if layout.size() == 0 {
            return Ok(empty(layout));
        }
        let mut usable = 0;
        let ptr = unsafe {
            if ordinary_alloc_covers(layout.align(), layout.size()) {
                sys::mi_uzalloc(layout.size(), &mut usable)
            } else {
                sys::mi_uzalloc_aligned(layout.size(), layout.align(), &mut usable)
            }
        };
        let allocation = block(ptr.cast(), usable)?;
        // Native zeroed allocation only promises the requested bytes.
        unsafe { clear_tail(allocation, layout.size()) };
        Ok(allocation)
    }

    #[inline]
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe { free(ptr, layout) };
    }

    resize_methods!(resize_excess);
}

#[inline]
unsafe fn resize_heap(heap: &&Heap, ptr: *mut u8, old: Layout, layout: Layout) -> Block {
    // SAFETY: The borrowed heap owns the live block throughout the resize.
    let resized = unsafe {
        if ordinary_resize_covers(old, layout) {
            heap.realloc(ptr, layout.size())
        } else {
            heap.realloc_aligned(ptr, layout.size(), layout.align())
        }
    };
    block(resized, layout.size())
}

// SAFETY: The heap borrow prevents handle destruction while the allocator is
// usable. Native heap allocation respects the layout and supports remote free.
unsafe impl Allocator for &Heap {
    #[inline]
    fn allocate(&self, layout: Layout) -> Block {
        if layout.size() == 0 {
            return Ok(empty(layout));
        }
        let ptr = unsafe {
            if ordinary_alloc_covers(layout.align(), layout.size()) {
                self.malloc(layout.size())
            } else {
                self.malloc_aligned(layout.size(), layout.align())
            }
        };
        block(ptr, layout.size())
    }

    #[inline]
    fn allocate_zeroed(&self, layout: Layout) -> Block {
        if layout.size() == 0 {
            return Ok(empty(layout));
        }
        let ptr = unsafe {
            if ordinary_alloc_covers(layout.align(), layout.size()) {
                self.zalloc(layout.size())
            } else {
                self.zalloc_aligned(layout.size(), layout.align())
            }
        };
        block(ptr, layout.size())
    }

    #[inline]
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe { free(ptr, layout) };
    }

    resize_methods!(resize_heap);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exercise_resize(allocator: impl Allocator) {
        let empty_layout = Layout::from_size_align(0, 4096).unwrap();
        let start = Layout::from_size_align(73, 16).unwrap();
        let large = Layout::from_size_align(8193, 4096).unwrap();
        let empty = allocator.allocate(empty_layout).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.cast::<u8>().as_ptr().addr() % 4096, 0);
        unsafe {
            let block = allocator
                .grow_zeroed(empty.cast(), empty_layout, start)
                .unwrap();
            assert!(block.len() >= start.size());
            assert!(block.as_ref().iter().all(|&byte| byte == 0));
            block.cast::<u8>().as_ptr().write_bytes(0x5a, block.len());
            let block = allocator.grow_zeroed(block.cast(), start, large).unwrap();
            assert!(block.len() >= large.size());
            assert_eq!(block.cast::<u8>().as_ptr().addr() % 4096, 0);
            let bytes = block.as_ref();
            assert!(bytes[..start.size()].iter().all(|&byte| byte == 0x5a));
            assert!(bytes[start.size()..].iter().all(|&byte| byte == 0));
            let block = allocator.shrink(block.cast(), large, start).unwrap();
            assert_eq!(block.cast::<u8>().as_ptr().addr() % 16, 0);
            assert_eq!(
                core::slice::from_raw_parts(block.cast::<u8>().as_ptr(), start.size()),
                &[0x5a; 73]
            );
            let block = allocator.shrink(block.cast(), start, empty_layout).unwrap();
            assert!(block.is_empty());
            allocator.deallocate(block.cast(), empty_layout);
        }
    }

    #[test]
    fn resize_preserves_alignment_and_initialized_contents() {
        exercise_resize(MiMalloc);
        exercise_resize(MiMallocExcess);
        let heap = Heap::new().unwrap();
        exercise_resize(&heap);
    }

    #[test]
    fn aligned_resize_reuses_eligible_blocks_and_clears_regrown_bytes() {
        for (align, size, grown_size) in [
            (64, 17, 32),
            (256, 17, 128),
            (4096, 73, 512),
            (8192, 73, 512),
        ] {
            let small = Layout::from_size_align(size, align).unwrap();
            let large = Layout::from_size_align(grown_size, align).unwrap();
            let start = MiMalloc.allocate(small).unwrap();
            // SAFETY: Each operation transfers exclusive ownership to the
            // returned block. The same-size probe does not change the layout.
            unsafe {
                let ptr = start.cast::<u8>().as_ptr();
                ptr.write_bytes(0x57, small.size());
                let reusable = align <= 4096
                    && MiMalloc::usable_size(ptr) > large.size()
                    && MiMalloc::expand(ptr, small.size()) == ptr;
                let grown = MiMalloc.grow(start.cast(), small, large).unwrap();
                assert_eq!(grown.len(), large.size());
                let grown_ptr = grown.cast::<u8>().as_ptr();
                assert_eq!(grown_ptr.addr() % align, 0);
                if reusable {
                    assert_eq!(grown_ptr, ptr);
                }
                assert!(
                    core::slice::from_raw_parts(grown_ptr, size)
                        .iter()
                        .all(|&b| b == 0x57)
                );
                grown_ptr.write_bytes(0xab, large.size());
                let shrunk = MiMalloc.shrink(grown.cast(), large, small).unwrap();
                assert_eq!(shrunk.len(), small.size());
                if reusable {
                    assert_eq!(shrunk.cast::<u8>().as_ptr(), ptr);
                }
                let zeroed = MiMalloc.grow_zeroed(shrunk.cast(), small, large).unwrap();
                assert!(zeroed.as_ref()[..size].iter().all(|&b| b == 0xab));
                assert!(zeroed.as_ref()[size..].iter().all(|&b| b == 0));
                MiMalloc.deallocate(zeroed.cast(), large);
            }
        }
    }

    #[test]
    fn page_aligned_blocks_survive_owner_exit_and_resize_past_capacity() {
        let old = Layout::from_size_align(73, 4096).unwrap();
        let within = Layout::from_size_align(512, 4096).unwrap();
        let beyond = Layout::from_size_align(16385, 4096).unwrap();
        // Keep multiple blocks live so the test sees different page offsets.
        let blocks = std::thread::spawn(move || {
            (0..64u8)
                .map(|tag| {
                    let block = MiMalloc.allocate(old).unwrap().cast::<u8>().as_ptr();
                    // SAFETY: Initialize the whole request before transferring ownership.
                    unsafe { block.write_bytes(tag, old.size()) };
                    (block.expose_provenance(), tag)
                })
                .collect::<Vec<_>>()
        })
        .join()
        .unwrap();
        for (address, tag) in blocks {
            let ptr = NonNull::new(core::ptr::with_exposed_provenance_mut(address)).unwrap();
            // SAFETY: The worker has exited. Each live block has one owner,
            // and each successful resize replaces its pointer and layout.
            unsafe {
                let block = MiMalloc.grow_zeroed(ptr, old, within).unwrap();
                assert_eq!(block.cast::<u8>().as_ptr().addr() % 4096, 0);
                let block = MiMalloc.grow_zeroed(block.cast(), within, beyond).unwrap();
                assert_eq!(block.cast::<u8>().as_ptr().addr() % 4096, 0);
                assert!(block.as_ref()[..old.size()].iter().all(|&b| b == tag));
                assert!(block.as_ref()[old.size()..].iter().all(|&b| b == 0));
                MiMalloc.deallocate(block.cast(), beyond);
            }
        }
    }

    #[test]
    fn page_aligned_resize_rejects_a_different_default_heap() {
        let other = Heap::new().unwrap();
        let old = Layout::from_size_align(73, 4096).unwrap();
        let new = Layout::from_size_align(512, 4096).unwrap();
        let block = MiMalloc.allocate(old).unwrap();
        // SAFETY: Both heaps stay live. Restore the thread's original context
        // before asserting anything or releasing the original allocation.
        unsafe {
            let ptr = block.cast::<u8>();
            ptr.as_ptr().write_bytes(0x5a, old.size());
            let context = sys::mi_heap_theap(other.as_ptr());
            let previous = sys::mi_theap_set_default(context);
            let result = MiMalloc.grow(ptr, old, new);
            sys::mi_theap_set_default(previous);
            assert!(result.is_err());
            assert_eq!(block.as_ref(), &[0x5a; 73]);
            MiMalloc.deallocate(ptr, old);
        }
    }

    #[test]
    fn resize_handles_stronger_alignment_and_small_tails() {
        fn exercise(allocator: impl Allocator) {
            let start = Layout::from_size_align(7, 1).unwrap();
            let mut block = allocator.allocate(start).unwrap();
            let mut old = start;
            for (size, align) in [(73, 16), (79, 16), (512, 8), (96, 16), (7, 16), (5, 4096)] {
                let new = Layout::from_size_align(size, align).unwrap();
                // SAFETY: Fill even the excess bytes, then only inspect the
                // preserved prefix and the tail initialized by grow_zeroed.
                unsafe {
                    block.cast::<u8>().as_ptr().write_bytes(0xa5, block.len());
                    block = if size > old.size() {
                        allocator.grow_zeroed(block.cast(), old, new).unwrap()
                    } else {
                        allocator.shrink(block.cast(), old, new).unwrap()
                    };
                    assert!(block.len() >= size);
                    assert_eq!(block.cast::<u8>().as_ptr().addr() % align, 0);
                    let prefix = size.min(old.size());
                    let bytes = core::slice::from_raw_parts(block.cast::<u8>().as_ptr(), size);
                    assert!(bytes[..prefix].iter().all(|&byte| byte == 0xa5));
                    assert!(bytes[prefix..].iter().all(|&byte| byte == 0));
                }
                old = new;
            }
            // SAFETY: The last successful resize returned this live block.
            unsafe { allocator.deallocate(block.cast(), old) };
        }
        exercise(MiMalloc);
        exercise(MiMallocExcess);
        exercise(&Heap::new().unwrap());
    }

    #[test]
    fn excess_resize_reports_exact_capacity_and_keeps_initialized_bytes() {
        let mut old = Layout::from_size_align(73, 8).unwrap();
        let mut block = MiMallocExcess.allocate_zeroed(old).unwrap();
        for (size, align) in [
            (79, 8),
            (73, 8),
            (79, 16),
            (73, 16),
            (8, 1),
            (9, 8),
            (7, 16),
        ] {
            let new = Layout::from_size_align(size, align).unwrap();
            // SAFETY: Each resize uses the previously returned live block
            // and its requested layout. Only read the preserved prefix.
            unsafe {
                block.cast::<u8>().as_ptr().write_bytes(0x5a, block.len());
                block = if new.size() >= old.size() {
                    MiMallocExcess.grow(block.cast(), old, new).unwrap()
                } else {
                    MiMallocExcess.shrink(block.cast(), old, new).unwrap()
                };
                let ptr = block.cast::<u8>().as_ptr();
                assert_eq!(ptr.addr() % align, 0);
                assert!(block.len() >= size);
                assert_eq!(block.len(), MiMalloc::usable_size(ptr));
                assert!(
                    core::slice::from_raw_parts(ptr, old.size().min(size))
                        .iter()
                        .all(|&byte| byte == 0x5a)
                );
            }
            old = new;
        }
        // SAFETY: The last successful resize returned this live block.
        unsafe { MiMallocExcess.deallocate(block.cast(), old) };
    }

    #[test]
    fn collections_resize_after_the_allocating_thread_exits() {
        fn exercise(allocator: impl Allocator + Copy + Send) {
            let mut buffers = std::thread::scope(|scope| {
                scope
                    .spawn(move || {
                        (1..=128u128)
                            .map(|tag| {
                                let mut buffer = Vec::new_in(allocator);
                                buffer.resize(tag as usize, tag);
                                buffer
                            })
                            .collect::<Vec<_>>()
                    })
                    .join()
                    .unwrap()
            });
            for (index, buffer) in buffers.iter_mut().enumerate() {
                let original = buffer.len();
                let tag = (index + 1) as u128;
                buffer.resize(buffer.capacity() + 257, 0);
                assert!(buffer[..original].iter().all(|&item| item == tag));
                assert!(buffer[original..].iter().all(|&item| item == 0));
                buffer.truncate(original);
                buffer.shrink_to_fit();
                assert!(buffer.iter().all(|&item| item == tag));
            }
        }
        exercise(MiMalloc);
        exercise(MiMallocExcess);
        exercise(&Heap::new().unwrap());
    }

    #[test]
    fn excess_accepts_fitting_layout_and_zeros_reported_capacity() {
        let requested = Layout::from_size_align(73, 8).unwrap();
        let allocation = MiMallocExcess.allocate_zeroed(requested).unwrap();
        unsafe {
            assert_eq!(
                allocation.len(),
                MiMalloc::usable_size(allocation.cast::<u8>().as_ptr())
            );
            assert!(allocation.as_ref().iter().all(|&byte| byte == 0));
            let fitting = Layout::from_size_align(allocation.len(), requested.align()).unwrap();
            MiMallocExcess.deallocate(allocation.cast(), fitting);
        }
    }

    #[test]
    fn stable_collections_can_use_all_allocator_modes() {
        let heap = Heap::new().unwrap();
        let mut regular = Vec::new_in(MiMalloc);
        let mut excess = Vec::new_in(MiMallocExcess);
        let mut local = Vec::new_in(&heap);
        for n in 0..1024 {
            regular.push(n);
            excess.push(n);
            local.push(n);
        }
        assert_eq!(regular, excess);
        assert_eq!(regular, local);
        assert!(unsafe { heap.contains(local.as_ptr().cast()) });
    }
}
