use rustfs_mimalloc_sys::*;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

#[repr(C)]
struct Profiler {
    hooks: mi_profiler_t,
    allocations: AtomicUsize,
    frees: AtomicUsize,
    last_alloc: AtomicPtr<c_void>,
    last_free: AtomicPtr<c_void>,
    last_size: AtomicUsize,
    payload_len: AtomicUsize,
    payload_checks: AtomicUsize,
    snapshots: AtomicUsize,
    nested_once: AtomicBool,
    nested_completed: AtomicUsize,
}

unsafe extern "C" fn allocated(
    profiler: *mut mi_profiler_t,
    data: *mut mi_profiler_sample_data_t,
    ptr: *mut c_void,
    requested_size: usize,
    _: usize,
    _: u64,
    heap: *mut mi_heap_t,
) -> usize {
    let profiler = unsafe { &*profiler.cast::<Profiler>() };
    profiler.allocations.fetch_add(1, Ordering::Relaxed);
    profiler.last_alloc.store(ptr, Ordering::Relaxed);
    profiler.last_size.store(requested_size, Ordering::Relaxed);
    // SAFETY: This callback owns the variable-length data area. Initialize
    // only its reported prefix, including any native pointer-size rounding.
    if let Some(mut payload) = unsafe { mi_profiler_sample_data_t::payload(data) } {
        profiler.payload_len.store(payload.len(), Ordering::Relaxed);
        // SAFETY: The slice covers only this sample's writable data.
        unsafe { payload.as_mut() }.fill(std::mem::MaybeUninit::new(0xa5));
    }
    if profiler.nested_once.swap(false, Ordering::Relaxed) {
        // A bounded nested allocation detects reentrancy without an unbounded
        // recursion failure. It must not produce another profiler callback.
        unsafe {
            let nested = mi_heap_malloc(heap, 64 * 1024);
            if !nested.is_null() {
                profiler.nested_completed.fetch_add(1, Ordering::Relaxed);
                mi_free(nested);
            }
        }
    }
    1
}
unsafe extern "C" fn freed(
    profiler: *mut mi_profiler_t,
    data: *mut mi_profiler_sample_data_t,
    ptr: *mut c_void,
    _: *mut mi_heap_t,
) {
    let profiler = unsafe { &*profiler.cast::<Profiler>() };
    profiler.frees.fetch_add(1, Ordering::Relaxed);
    profiler.last_free.store(ptr, Ordering::Relaxed);
    // SAFETY: The matching allocation callback initialized the complete
    // reported payload. The native record stays live until this hook returns.
    if let Some(payload) = unsafe { mi_profiler_sample_data_t::payload(data) } {
        let bytes =
            unsafe { std::slice::from_raw_parts(payload.cast::<u8>().as_ptr(), payload.len()) };
        if bytes.iter().all(|&byte| byte == 0xa5) {
            profiler.payload_checks.fetch_add(1, Ordering::Relaxed);
        }
    }
}
unsafe extern "C" fn snapshot(profiler: *mut mi_profiler_t) {
    unsafe { &*profiler.cast::<Profiler>() }
        .snapshots
        .fetch_add(1, Ordering::Relaxed);
}

fn test_profiler() -> Profiler {
    Profiler {
        hooks: mi_profiler_t {
            sample_data_size: 8,
            initial_sample_rate: 1,
            use_fixed_sample_rate: true,
            on_alloc: Some(allocated),
            on_free: Some(freed),
            on_snapshot: Some(snapshot),
            ..mi_profiler_t::default()
        },
        allocations: AtomicUsize::new(0),
        frees: AtomicUsize::new(0),
        last_alloc: AtomicPtr::new(std::ptr::null_mut()),
        last_free: AtomicPtr::new(std::ptr::null_mut()),
        last_size: AtomicUsize::new(0),
        payload_len: AtomicUsize::new(usize::MAX),
        payload_checks: AtomicUsize::new(0),
        snapshots: AtomicUsize::new(0),
        nested_once: AtomicBool::new(false),
        nested_completed: AtomicUsize::new(0),
    }
}

fn sampled_capacity_and_callback_storage_match_native_bounds() {
    const ATTEMPTS: usize = 2048;
    assert_eq!(
        size_of::<mi_profiler_sample_data_t>(),
        std::mem::offset_of!(mi_profiler_sample_data_t, user_data)
            + MI_PROFILE_SAMPLE_DATA_MAX_SIZE
    );
    // SAFETY: A null pointer represents an absent callback record.
    assert!(unsafe { mi_profiler_sample_data_t::payload(std::ptr::null_mut()) }.is_none());
    for requested in [
        0,
        9,
        MI_PROFILE_SAMPLE_DATA_MAX_SIZE,
        MI_PROFILE_SAMPLE_DATA_MAX_SIZE + 1,
    ] {
        let mut profiler = test_profiler();
        profiler.hooks.sample_data_size = requested;
        let mut blocks = Vec::with_capacity(ATTEMPTS);
        // SAFETY: The serial integration binary owns this registration.
        // Keep the hook table and all blocks live through the sampling pass.
        unsafe {
            let heap = mi_heap_main();
            mi_free(mi_heap_malloc(heap, 64));
            assert!(mi_heap_profile(heap, &mut profiler.hooks));
            mi_profiler_start(&mut profiler.hooks);
            for allocate in [mi_umalloc, mi_uzalloc] {
                let mut sampled = false;
                // Keep unsampled blocks until a refill triggers lazy sampling.
                for _ in 0..ATTEMPTS {
                    let before = profiler.allocations.load(Ordering::Relaxed);
                    let mut usable = 0;
                    let p = allocate(1024, &mut usable);
                    assert!(!p.is_null());
                    assert!(usable >= 1024);
                    assert_eq!(usable, mi_usable_size(p));
                    blocks.push(p);
                    if profiler.allocations.load(Ordering::Relaxed) != before {
                        assert_eq!(profiler.last_alloc.load(Ordering::Relaxed), p);
                        sampled = true;
                        break;
                    }
                    if !MI_PROFILE_ENABLED {
                        break;
                    }
                }
                assert_eq!(sampled, MI_PROFILE_ENABLED);
                for p in blocks.drain(..) {
                    mi_free(p);
                }
            }
            mi_profiler_stop(&mut profiler.hooks);
            assert!(mi_heap_profile_detach(heap, &mut profiler.hooks));
        }
        if MI_PROFILE_ENABLED {
            let expected = requested
                .min(MI_PROFILE_SAMPLE_DATA_MAX_SIZE)
                .next_multiple_of(size_of::<*mut c_void>());
            assert_eq!(profiler.payload_len.load(Ordering::Relaxed), expected);
            assert_eq!(
                profiler.payload_checks.load(Ordering::Relaxed),
                profiler.allocations.load(Ordering::Relaxed)
            );
        } else {
            assert_eq!(profiler.payload_checks.load(Ordering::Relaxed), 0);
        }
    }
}

fn profiler_callbacks_match_upstream_abi() {
    let mut profiler = test_profiler();
    unsafe {
        let heap = mi_heap_main();
        assert!(!heap.is_null());
        assert!(mi_heap_profile(heap, &mut profiler.hooks));
        let mut allocations = Vec::with_capacity(64);
        // Initialize the main theap before starting sampling.
        mi_free(mi_heap_malloc(heap, 64));
        // start/stop return the previous running state, not a success flag.
        assert!(!mi_profiler_start(&mut profiler.hooks));
        for _ in 0..64 {
            let ptr = mi_heap_malloc(heap, 64 * 1024);
            assert!(!ptr.is_null());
            allocations.push(ptr);
        }
        mi_profiler_snapshot(&mut profiler.hooks);
        assert!(mi_profiler_stop(&mut profiler.hooks));
        // Stopping sampling keeps on_free active until detachment, so retained
        // native profiler records can still be reclaimed.
        for ptr in allocations.drain(..) {
            mi_free(ptr);
        }
        assert!(mi_heap_profile(heap, std::ptr::null_mut()));
    }
    if MI_PROFILE_ENABLED {
        assert!(profiler.allocations.load(Ordering::Relaxed) > 0);
    } else {
        assert_eq!(profiler.allocations.load(Ordering::Relaxed), 0);
    }
    assert_eq!(
        profiler.frees.load(Ordering::Relaxed),
        profiler.allocations.load(Ordering::Relaxed)
    );
    assert_eq!(profiler.snapshots.load(Ordering::Relaxed), 1);
}

fn profiler_reaches_new_heaps_and_workers_without_recursive_samples() {
    for worker in [false, true] {
        let mut profiler = test_profiler();
        let before;
        unsafe {
            let heap = mi_heap_new();
            assert!(!heap.is_null());
            assert!(mi_heap_profile(heap, &mut profiler.hooks));
            mi_profiler_start(&mut profiler.hooks);
            // Each context is created after attachment. Native activation is
            // lazy: advance its 1000-generic-allocation maintenance threshold.
            let address = heap as usize;
            let allocations = &profiler.allocations;
            let nested_once = &profiler.nested_once;
            let allocate = move || {
                let heap = address as *mut mi_heap_t;
                for _ in 0..2048 {
                    let pointer = mi_heap_malloc(heap, 64 * 1024);
                    assert!(!pointer.is_null());
                    mi_free(pointer);
                }
                let before = allocations.load(Ordering::Relaxed);
                nested_once.store(true, Ordering::Relaxed);
                for _ in 0..64 {
                    let pointer = mi_heap_malloc(heap, 64 * 1024);
                    assert!(!pointer.is_null());
                    mi_free(pointer);
                }
                before
            };
            before = if worker {
                std::thread::scope(|scope| scope.spawn(allocate).join().unwrap())
            } else {
                allocate()
            };
            mi_profiler_stop(&mut profiler.hooks);
            assert!(mi_heap_profile(heap, std::ptr::null_mut()));
            mi_heap_delete(heap);
        }
        let expected = if MI_PROFILE_ENABLED { 64 } else { 0 };
        assert_eq!(
            profiler.allocations.load(Ordering::Relaxed) - before,
            expected,
            "worker={worker}"
        );
        assert_eq!(
            profiler.frees.load(Ordering::Relaxed),
            profiler.allocations.load(Ordering::Relaxed)
        );
        assert_eq!(
            profiler.nested_completed.load(Ordering::Relaxed),
            usize::from(MI_PROFILE_ENABLED)
        );
    }
}

fn pprof_snapshot_matches_build_sampling_mode() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "rustfs-mimalloc-pprof-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir(&dir).unwrap();
    let base = std::ffi::CString::new(dir.join("sample.heap").to_str().unwrap()).unwrap();
    unsafe {
        let profiler = mi_pprof_profiler_new(1, base.as_ptr(), 0, 0, 0);
        assert!(!profiler.is_null());
        let heap = mi_heap_main();
        assert!(!heap.is_null());
        assert!(mi_heap_profile(heap, profiler));
        let mut allocations = Vec::with_capacity(64);
        mi_free(mi_heap_malloc(heap, 64));
        mi_profiler_start(profiler);
        for _ in 0..64 {
            let ptr = mi_heap_malloc(heap, 64 * 1024);
            assert!(!ptr.is_null());
            allocations.push(ptr);
        }
        mi_profiler_stop(profiler);
        // No allocation or callback runs concurrently with this snapshot.
        mi_profiler_snapshot(profiler);
        for ptr in allocations.drain(..) {
            mi_free(ptr);
        }
        assert!(mi_heap_profile(heap, std::ptr::null_mut()));
        mi_pprof_profiler_delete(profiler);
    }
    let files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    let profile = std::fs::read_to_string(&files[0]).unwrap();
    assert!(profile.starts_with("heap profile:"), "{profile}");
    assert!(profile.contains("MAPPED_LIBRARIES:"));
    assert_eq!(
        profile.lines().skip(1).any(|line| line.contains(" @")),
        MI_PROFILE_ENABLED,
        "snapshot sample presence differs from build mode"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

fn header_and_runtime_versions_agree() {
    assert_eq!(unsafe { mi_version() }, MI_MALLOC_VERSION);
}

fn qsbr_constructor_is_linked_but_requires_a_runtime_adapter() {
    use mi_option_t::*;
    // This crate's ordinary C build has MI_QSBR=0. The constructor is exported,
    // but reports ENOSYS instead of pretending to provide reader reclamation.
    unsafe {
        ALLOCATOR_ERRORS.store(0, Ordering::Relaxed);
        mi_register_error(Some(count_allocator_error), std::ptr::null_mut());
        let heap = mi_heap_new_qsbr();
        mi_register_error(None, std::ptr::null_mut());
        assert!(heap.is_null());
        assert_eq!(ALLOCATOR_ERRORS.load(Ordering::Relaxed), 1);
        assert_eq!(mi_option_t::mi_option_unsafe_guarded_precise as i32, 31);
        assert_eq!(
            mi_option_guarded_precise,
            mi_option_t::mi_option_unsafe_guarded_precise
        );
    }
}

fn deleted_context_preserves_blocks_and_resets_the_default() {
    unsafe {
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        let context = mi_heap_theap(heap);
        assert!(!context.is_null());
        let previous = mi_theap_set_default(context);
        let ptr = mi_theap_malloc(context, 128).cast::<u8>();
        assert!(!ptr.is_null());
        ptr.write_bytes(0x5A, 128);
        assert_ne!(mi_thread_id_of(ptr.cast()), 0);
        mi_theap_delete(context);
        // The raw context and all borrowed views are invalid after deletion.
        assert_ne!(mi_theap_get_default(), context);
        assert_eq!(mi_thread_id_of(ptr.cast()), 0);
        assert!((0..128).all(|i| *ptr.add(i) == 0x5A));
        let replacement = mi_heap_theap(heap);
        assert!(!replacement.is_null());
        let fresh = mi_theap_zalloc(replacement, 64);
        assert!(!fresh.is_null());
        mi_free(fresh);
        mi_free(ptr.cast());
        mi_theap_set_default(previous);
        mi_heap_delete(heap);
        mi_theap_delete(std::ptr::null_mut());
        mi_theap_quiescent_abandon(std::ptr::null_mut());
        assert_eq!(mi_thread_id_of(std::ptr::null()), 0);
    }
}

fn foreign_abandon_requires_a_quiescent_owner() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    struct Handshake {
        context: AtomicUsize,
        allocation: AtomicUsize,
        ready: AtomicBool,
        resume: AtomicBool,
    }
    let state = Arc::new(Handshake {
        context: AtomicUsize::new(0),
        allocation: AtomicUsize::new(0),
        ready: AtomicBool::new(false),
        resume: AtomicBool::new(false),
    });
    let heap = unsafe { mi_heap_new() };
    assert!(!heap.is_null());
    let address = heap as usize;
    let worker_state = state.clone();
    let worker = std::thread::spawn(move || unsafe {
        let context = mi_heap_theap(address as *mut mi_heap_t);
        assert!(!context.is_null());
        let ptr = mi_theap_malloc(context, 128).cast::<u8>();
        assert!(!ptr.is_null());
        ptr.write_bytes(0xA5, 128);
        worker_state
            .context
            .store(context as usize, Ordering::Relaxed);
        worker_state
            .allocation
            .store(ptr as usize, Ordering::Relaxed);
        worker_state.ready.store(true, Ordering::Release);
        // After publishing readiness, only atomics/spinning run until resume:
        // no allocator calls, held allocator locks, callbacks or heap deletion.
        while !worker_state.resume.load(Ordering::Acquire) {
            std::hint::spin_loop();
        }
        let fresh = mi_theap_malloc(context, 256);
        assert!(!fresh.is_null());
        assert!((0..128).all(|i| *ptr.add(i) == 0xA5));
        mi_free(ptr.cast());
        mi_free(fresh);
        mi_theap_delete(context);
    });
    while !state.ready.load(Ordering::Acquire) {
        assert!(
            !worker.is_finished(),
            "worker failed before reaching quiescence"
        );
        std::thread::yield_now();
    }
    unsafe {
        let ptr = state.allocation.load(Ordering::Relaxed) as *const c_void;
        assert_ne!(mi_thread_id_of(ptr), 0);
        mi_theap_quiescent_abandon(state.context.load(Ordering::Relaxed) as *mut mi_theap_t);
        assert_eq!(mi_thread_id_of(ptr), 0);
    }
    state.resume.store(true, Ordering::Release);
    worker.join().unwrap();
    unsafe { mi_heap_delete(heap) };
}

fn worker_exit_preserves_live_blocks_in_default_and_custom_heaps() {
    let heap = unsafe { mi_heap_new() };
    assert!(!heap.is_null());
    let heap_address = heap.expose_provenance();

    for _ in 0..16 {
        let workers: [_; 4] = std::array::from_fn(|_| {
            std::thread::spawn(move || {
                // SAFETY: The main thread keeps the shared heap alive across
                // all workers. Each worker owns its blocks until it exits.
                unsafe {
                    let heap = std::ptr::with_exposed_provenance_mut(heap_address);
                    let blocks = [mi_malloc(73), mi_heap_malloc(heap, 129)];
                    for (block, size) in blocks.into_iter().zip([73, 129]) {
                        assert!(!block.is_null());
                        assert_ne!(mi_thread_id_of(block), 0);
                        block.cast::<u8>().write_bytes(0x5A, size);
                    }
                    blocks.map(|block| block.expose_provenance())
                }
            })
        });

        for worker in workers {
            let blocks = worker.join().unwrap();
            // SAFETY: The joined worker transferred ownership of both live
            // blocks, which remain allocated after thread exit.
            unsafe {
                for (address, size) in blocks.into_iter().zip([73, 129]) {
                    let block = std::ptr::with_exposed_provenance_mut::<u8>(address);
                    assert!(
                        std::slice::from_raw_parts(block, size)
                            .iter()
                            .all(|&byte| byte == 0x5A)
                    );
                    mi_free(block.cast());
                }
            }
        }
    }

    unsafe { mi_heap_delete(heap) };
}

fn heap_lifecycle_includes_direct_os_pages() {
    unsafe {
        // Process-wide options are changed only in this serial executable,
        // after all workers have joined, and restored before other checks.
        let option = mi_option_t::mi_option_disallow_arena_alloc;
        let original = mi_option_get(option);
        mi_option_set(option, 1);
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        let ptr = mi_heap_malloc(heap, 65536).cast::<u8>();
        assert!(!ptr.is_null());
        ptr.write_bytes(0x5A, 65536);
        mi_heap_delete(heap);
        assert!((0..65536).all(|i| *ptr.add(i) == 0x5A));
        mi_free(ptr.cast());
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        assert!(!mi_heap_malloc(heap, 65536).is_null());
        mi_heap_destroy(heap); // all its blocks are invalid; never access them
        mi_option_set(option, original);
    }
}

fn additional_allocation_symbols_link_and_preserve_data() {
    unsafe {
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        for allocate in [mi_heap_malloc_small, mi_heap_zalloc_small] {
            let ptr = allocate(heap, 64).cast::<u8>();
            assert!(!ptr.is_null());
            assert!(mi_heap_contains(heap, ptr.cast()));
            mi_free(ptr.cast());
        }
        assert!(mi_heap_mallocn(heap, usize::MAX, 2).is_null());
        let ptr = mi_heap_mallocn(heap, 2, 32).cast::<u8>();
        assert!(!ptr.is_null());
        ptr.write_bytes(0x5A, 64);
        assert!(mi_heap_reallocn(heap, ptr.cast(), usize::MAX, 2).is_null());
        assert_eq!(*ptr, 0x5A);
        let ptr = mi_heap_reallocn(heap, ptr.cast(), 4, 32).cast::<u8>();
        assert!(!ptr.is_null());
        assert!((0..64).all(|i| *ptr.add(i) == 0x5A));
        mi_free(ptr.cast());

        for alignment in [8, 64, 4096] {
            let ptr = mi_heap_calloc_aligned(heap, 2, 32, alignment).cast::<u8>();
            assert!(!ptr.is_null());
            assert!((0..64).all(|i| *ptr.add(i) == 0));
            ptr.write_bytes(0xA5, 64);
            let ptr = mi_heap_recalloc_aligned(heap, ptr.cast(), 64, 64, alignment).cast::<u8>();
            assert!(!ptr.is_null());
            assert_eq!(ptr as usize % alignment, 0);
            assert!((0..64).all(|i| *ptr.add(i) == 0xA5));
            assert!((64..4096).all(|i| *ptr.add(i) == 0));
            mi_free(ptr.cast());
        }
        let ptr = mi_recalloc(std::ptr::null_mut(), 2, 32).cast::<u8>();
        assert!(!ptr.is_null());
        assert!((0..64).all(|i| *ptr.add(i) == 0));
        mi_free(ptr.cast());
        mi_heap_delete(heap);
    }
}

fn usable_size_outputs_work_on_native_allocations() {
    unsafe {
        for allocate in [mi_umalloc_small, mi_uzalloc_small] {
            let mut size = 0;
            let p = allocate(73, &mut size);
            assert!(!p.is_null());
            assert!(size >= 73);
            assert_eq!(mi_usable_size(p), size);
            mi_free(p);
        }
        for allocate in [mi_umalloc_aligned, mi_uzalloc_aligned] {
            let mut size = 0;
            let p = allocate(73, 4096, &mut size);
            assert!(!p.is_null());
            assert_eq!(p as usize % 4096, 0);
            assert_eq!(mi_usable_size(p), size);
            mi_free(p);
        }
        let mut size = 0;
        assert!(mi_ucalloc(usize::MAX, 2, &mut size).is_null());
        let p = mi_ucalloc(3, 31, &mut size).cast::<u8>();
        assert!(!p.is_null());
        assert_eq!(mi_usable_size(p.cast()), size);
        assert!((0..93).all(|i| p.add(i).read() == 0));
        let (mut before, mut after) = (0, 0);
        let p = mi_urealloc(p.cast(), 513, &mut before, &mut after);
        assert!(!p.is_null());
        assert_eq!(before, size);
        assert!(after >= 513);
        assert_eq!(mi_usable_size(p), after);
        mi_ufree(p, &mut size);
        assert_eq!(size, after);
    }
}

fn new_option_ids_match_upstream_header() {
    assert_eq!(mi_option_t::mi_option_arena_purge_min_size as i32, 44);
    assert_eq!(mi_option_t::mi_option_stats_merge_on_collect as i32, 47);
    assert_eq!(mi_option_t::mi_option_stats_merge_threshold as i32, 52);
    assert_eq!(mi_option_t::mi_option_arena_purge_immediate_size as i32, 53);
    assert_eq!(mi_option_t::mi_option_mte as i32, 54);
    assert_eq!(
        mi_option_t::mi_option_minimal_purge_size as i32,
        mi_option_t::mi_option_arena_purge_min_size as i32
    );
}

#[cfg(feature = "no_profile")]
fn no_profile_ignores_automatic_profile_startup() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "rustfs-mimalloc-profile-disabled-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir(&dir).unwrap();
    // Set the environment only on the child, before mimalloc initialization.
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--profile-environment-probe")
        .env("MIMALLOC_PROFILE", dir.join("disabled.heap"))
        .env("MIMALLOC_PROFILE_SAMPLE_RATE", "1")
        .env("MIMALLOC_PROFILE_ALLOC_INTERVAL", "1")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    std::fs::remove_dir(&dir).unwrap();
}

#[cfg(feature = "no_thp")]
fn no_thp_sets_the_runtime_default() {
    if std::env::var_os("MIMALLOC_ALLOW_THP").is_none() {
        assert_eq!(
            unsafe { mi_option_get(mi_option_t::mi_option_allow_thp) },
            0
        );
    }
}

#[cfg(all(feature = "override", not(target_os = "windows")))]
fn override_routes_system_allocations_to_mimalloc() {
    use std::alloc::{GlobalAlloc, Layout, System};
    let layout = Layout::from_size_align(64, 8).unwrap();
    unsafe {
        let ptr = System.alloc(layout);
        assert!(!ptr.is_null());
        let owned = mi_any_heap_contains(ptr.cast());
        System.dealloc(ptr, layout);
        assert!(owned, "override did not intercept the system allocator");
    }
}

unsafe extern "C" fn count_output(_: *const c_char, arg: *mut c_void) {
    unsafe { &*arg.cast::<AtomicUsize>() }.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "C" fn count_deferred_free(_: bool, _: u64, arg: *mut c_void) {
    unsafe { &*arg.cast::<AtomicUsize>() }.fetch_add(1, Ordering::Relaxed);
}

fn diagnostic_callbacks_receive_their_state() {
    let output_calls = AtomicUsize::new(0);
    let deferred_calls = AtomicUsize::new(0);
    unsafe {
        // This executable has no active worker at registration or unregistration.
        mi_register_output(
            Some(count_output),
            (&output_calls as *const AtomicUsize).cast_mut().cast(),
        );
        mi_register_output(None, std::ptr::null_mut());
        // Registering output flushes the upstream delayed-output buffer immediately.
        assert!(output_calls.load(Ordering::Relaxed) > 0);
        mi_register_deferred_free(
            Some(count_deferred_free),
            (&deferred_calls as *const AtomicUsize).cast_mut().cast(),
        );
        mi_collect(true);
        mi_register_deferred_free(None, std::ptr::null_mut());
    }
    assert!(deferred_calls.load(Ordering::Relaxed) > 0);
}

fn usable_size_symbols_work_without_override() {
    unsafe {
        for size in [1, 42, 1024, 64 * 1024] {
            let ptr = mi_malloc(size);
            assert!(!ptr.is_null());
            assert_eq!(mi_malloc_size(ptr), mi_usable_size(ptr));
            assert_eq!(mi_malloc_usable_size(ptr), mi_usable_size(ptr));
            assert!(mi_malloc_size(ptr) >= size);
            mi_free(ptr);
        }
        assert_eq!(mi_malloc_size(std::ptr::null()), 0);
        assert_eq!(mi_malloc_usable_size(std::ptr::null()), 0);
    }
}

static ALLOCATOR_ERRORS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn count_allocator_error(_: c_int, _: *mut c_void) {
    ALLOCATOR_ERRORS.fetch_add(1, Ordering::Relaxed);
}

fn destroy_collects_pending_cross_thread_frees() {
    unsafe {
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        let live = mi_heap_malloc(heap, 32);
        let remote = mi_heap_malloc(heap, 32);
        assert!(!live.is_null() && !remote.is_null());
        // The address is sent with exclusive ownership; the heap and allocating
        // thread remain alive until the worker has completed its free.
        let address = remote as usize;
        std::thread::spawn(move || mi_free(address as *mut c_void))
            .join()
            .unwrap();
        ALLOCATOR_ERRORS.store(0, Ordering::Relaxed);
        mi_register_error(Some(count_allocator_error), std::ptr::null_mut());
        mi_heap_destroy(heap); // also invalidates `live`; never access it again
        mi_register_error(None, std::ptr::null_mut());
    }
    assert_eq!(ALLOCATOR_ERRORS.load(Ordering::Relaxed), 0);
}

fn destroyed_heap_address_reuse_invalidates_cached_theap() {
    use std::sync::mpsc::sync_channel;
    let (send_heap, receive_heap) = sync_channel::<usize>(0);
    let (send_result, receive_result) = sync_channel(0);
    let worker = std::thread::spawn(move || {
        while let Ok(address) = receive_heap.recv() {
            let heap = address as *mut mi_heap_t;
            // The producer keeps this heap alive until it receives the result.
            // Two allocations ensure the worker's cache refers to this heap,
            // rather than the main heap used for thread metadata initialization.
            let valid = unsafe {
                let first = mi_heap_malloc(heap, 16);
                assert!(!first.is_null());
                mi_free(first);
                let live = mi_heap_malloc(heap, 16);
                assert!(!live.is_null());
                mi_heap_contains(heap, live)
                // `live` is left to heap_destroy; the worker never reuses it.
            };
            send_result.send(valid).unwrap();
        }
    });
    let mut reuse_hits = 0;
    unsafe {
        let mut heap = mi_heap_new();
        assert!(!heap.is_null());
        for _ in 0..32 {
            send_heap.send(heap as usize).unwrap();
            assert!(
                receive_result.recv().unwrap(),
                "allocation used a stale theap"
            );
            let old_address = heap as usize;
            mi_heap_destroy(heap); // the worker is now idle and holds no live reference
            let mut candidates = Vec::with_capacity(1024);
            loop {
                heap = mi_heap_new();
                assert!(!heap.is_null());
                if heap as usize == old_address {
                    reuse_hits += 1;
                    break;
                }
                if candidates.len() == 1024 {
                    break;
                }
                candidates.push(heap);
            }
            for candidate in candidates {
                mi_heap_destroy(candidate);
            }
        }
        // Exercise the last replacement before tearing down the worker.
        send_heap.send(heap as usize).unwrap();
        assert!(receive_result.recv().unwrap());
        drop(send_heap);
        worker.join().unwrap();
        mi_heap_destroy(heap);
    }
    // Allocator address reuse is not guaranteed, so report coverage explicitly.
    if reuse_hits == 0 {
        eprintln!("heap address reuse regression: INCONCLUSIVE (no address reused)");
    } else {
        println!("heap address reuse regression: {reuse_hits} observed replacements passed");
    }
}

fn official_rust_sys_exports_link_and_preserve_ownership() {
    // Link lifecycle, diagnostic and OS reservation functions without
    // tearing down this process, printing addresses or reserving huge pages.
    std::hint::black_box([
        mi_process_init as *const (),
        mi_process_done as *const (),
        mi_thread_init as *const (),
        mi_thread_done as *const (),
        mi_process_info_print as *const (),
        mi_options_print as *const (),
        mi_arenas_print as *const (),
        mi_debug_show_arenas as *const (),
        mi_manage_memory as *const (),
        mi_manage_os_memory as *const (),
        mi_reserve_os_memory as *const (),
        mi_reserve_huge_os_pages_at as *const (),
        mi_reserve_huge_os_pages_at_ex as *const (),
        mi_reserve_huge_os_pages_interleave as *const (),
        mi_theap_guarded_set_sample_rate as *const (),
        mi_theap_guarded_set_size_bound as *const (),
        mi_unsafe_heap_page_is_under_utilized as *const (),
        mi_is_redirected as *const (),
    ]);
    #[cfg(not(target_os = "wasi"))]
    std::hint::black_box([mi_heap_realpath as *const (), mi_realpath as *const ()]);

    // SAFETY: Every input string is NUL-terminated, and the heap outlives
    // its blocks. Release only the pointer retained by each operation.
    unsafe {
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        let s = c"sample".as_ptr();
        for (p, expected) in [
            (mi_strndup(s, 3), c"sam"),
            (mi_heap_strdup(heap, s), c"sample"),
            (mi_heap_strndup(heap, s, 4), c"samp"),
        ] {
            assert!(!p.is_null());
            assert_eq!(std::ffi::CStr::from_ptr(p), expected);
            mi_free(p.cast());
        }
        let p = mi_heap_malloc(heap, 32);
        assert!(!p.is_null());
        let p = mi_heap_reallocf(heap, p, 256);
        assert!(!p.is_null());
        mi_free(p);
        mi_heap_delete(heap);

        let mut p = mi_reallocarray(std::ptr::null_mut(), 8, 16);
        assert!(!p.is_null());
        p.cast::<u8>().write_bytes(0xab, 128);
        let old = p;
        assert_ne!(
            mi_reallocarr(std::ptr::from_mut(&mut p).cast(), usize::MAX, 2),
            0
        );
        assert_eq!(p, old);
        assert_eq!(mi_reallocarr(std::ptr::from_mut(&mut p).cast(), 16, 16), 0);
        assert_eq!(
            std::slice::from_raw_parts(p.cast::<u8>(), 128),
            &[0xab; 128]
        );
        assert_eq!(mi_reallocarr(std::ptr::from_mut(&mut p).cast(), 0, 16), 0);
        assert!(p.is_null());

        let aligned = mi_aligned_alloc(256, 512);
        assert!(!aligned.is_null());
        assert_eq!(aligned.addr() % 256, 0);
        assert!(mi_cfree(aligned));
        for p in [mi_valloc(73), mi_pvalloc(73)] {
            assert!(!p.is_null());
            assert!(mi_usable_size(p) >= 73);
            mi_free(p);
        }
        for (p, offset) in [
            (mi_aligned_recalloc(std::ptr::null_mut(), 2, 64, 128), 0),
            (
                mi_aligned_offset_recalloc(std::ptr::null_mut(), 2, 64, 128, 3),
                3,
            ),
        ] {
            assert!(!p.is_null());
            assert_eq!((p.addr() + offset) % 128, 0);
            assert_eq!(std::slice::from_raw_parts(p.cast::<u8>(), 128), &[0; 128]);
            mi_free(p);
        }
        assert_eq!(mi_malloc_good_size(73), mi_good_size(73));
        let p = mi_reallocf(std::ptr::null_mut(), 73);
        assert!(!p.is_null());
        let resized = mi__expand(p, 73);
        assert!(resized.is_null() || resized == p);
        mi_free(p);
    }
}

fn official_statistics_exports_link() {
    unsafe extern "C" fn count_output(_: *const c_char, arg: *mut c_void) {
        unsafe { *arg.cast::<usize>() += 1 };
    }

    unsafe {
        #[expect(
            deprecated,
            reason = "verify the newly implemented compatibility export"
        )]
        mi_stats_merge();
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        let ptr = mi_heap_malloc(heap, 73);
        assert!(!ptr.is_null());
        mi_theap_stats_merge_to_heap(mi_heap_theap(heap));
        mi_heap_stats_merge_to_subproc(heap);

        let subprocess = mi_subproc_current();
        let json = mi_subproc_stats_get_json(subprocess, 0, std::ptr::null_mut());
        assert!(!json.is_null());
        let stats = std::ffi::CStr::from_ptr(json).to_str().unwrap();
        assert!(stats.starts_with('{'));
        assert!(stats.contains(&format!("\"stat_version\": {MI_STAT_VERSION},")));
        for field in ["\"page_os_extended\"", "\"page_os_remapped\""] {
            assert!(stats.contains(field), "missing statistics field {field}");
        }
        mi_free(json.cast());

        for print in [mi_subproc_stats_print_out, mi_subproc_heap_stats_print_out] {
            let mut calls = 0usize;
            print(
                subprocess,
                Some(count_output),
                std::ptr::from_mut(&mut calls).cast(),
            );
            assert!(calls > 0);
        }
        assert!(mi_stats_get_bin_size(1) > 0);
        assert_eq!(MI_BIN_HUGE, MI_BIN_SINGLETON);
        assert_eq!(mi_stats_get_bin_size(MI_BIN_SINGLETON + 1), 0);
        assert_eq!(mi_stats_get_bin_size(usize::MAX), 0);
        mi_free(ptr);
        mi_heap_delete(heap);
    }
}

#[expect(deprecated, reason = "verify the upstream compatibility export")]
fn legacy_heap_region_query_is_linked() {
    // SAFETY: The only non-null address belongs to a live native allocation.
    unsafe {
        let block = mi_malloc(73);
        assert!(!block.is_null());
        assert!(mi_is_in_heap_region(block));
        assert!(!mi_is_in_heap_region(std::ptr::null()));
        mi_free(block);
    }
}

#[repr(C)]
struct PageAccounting {
    hooks: mi_profiler_t,
    reject: AtomicBool,
    reserved: AtomicUsize,
    acquired: AtomicUsize,
    released: AtomicUsize,
    invalid: AtomicBool,
}

unsafe extern "C" fn account_page(
    profiler: *mut mi_profiler_t,
    event: mi_on_page_event_t,
    size: usize,
    _: usize,
    page: *const mi_page_t,
    _: *mut mi_heap_t,
) -> bool {
    use mi_on_page_event_t::*;
    // SAFETY: The test attaches this table as the first field of a live
    // PageAccounting and leaves it at the same address until destruction.
    let state = unsafe { &*profiler.cast::<PageAccounting>() };
    if page.is_null() != (event == MI_ON_PAGE_RESERVE) {
        state.invalid.store(true, Ordering::Relaxed);
    }
    match event {
        MI_ON_PAGE_RESERVE => state.reserved.fetch_add(size, Ordering::Relaxed),
        MI_ON_PAGE_ACQUIRE if state.reject.load(Ordering::Relaxed) => return false,
        MI_ON_PAGE_ACQUIRE => state.acquired.fetch_add(size, Ordering::Relaxed),
        MI_ON_PAGE_RELEASE => state.released.fetch_add(size, Ordering::Relaxed),
    };
    true
}

fn page_callbacks_balance_acquisitions_and_support_veto() {
    let mut accounting = [false, true].map(|reject| PageAccounting {
        hooks: mi_profiler_t {
            on_page: Some(account_page),
            ..mi_profiler_t::default()
        },
        reject: AtomicBool::new(reject),
        reserved: AtomicUsize::new(0),
        acquired: AtomicUsize::new(0),
        released: AtomicUsize::new(0),
        invalid: AtomicBool::new(false),
    });

    // SAFETY: The serial test owns a fresh heap. Both tables stay attached
    // through its destruction and their callbacks use only atomics.
    unsafe {
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        for state in &mut accounting {
            assert!(mi_heap_profile(heap, &raw mut state.hooks));
        }
        assert!(mi_heap_malloc(heap, 4096).is_null());
        let accepted = accounting[0].acquired.load(Ordering::Relaxed);
        assert!(accepted > 0);
        assert_eq!(accepted, accounting[0].released.load(Ordering::Relaxed));
        assert_eq!(accounting[1].acquired.load(Ordering::Relaxed), 0);

        accounting[1].reject.store(false, Ordering::Relaxed);
        assert!(!mi_heap_malloc(heap, 4096).is_null());
        mi_heap_destroy(heap);
    }
    for state in &accounting {
        assert!(!state.invalid.load(Ordering::Relaxed));
        assert!(state.reserved.load(Ordering::Relaxed) > 0);
        let acquired = state.acquired.load(Ordering::Relaxed);
        assert!(acquired > 0);
        assert_eq!(acquired, state.released.load(Ordering::Relaxed));
    }
}

fn reserve_allocations_grow_and_cross_heap_realloc_preserves_the_block() {
    const INITIAL: usize = 64 * 1024;
    const GROWN: usize = 2 * 1024 * 1024;
    const RESERVE: usize = 8 * 1024 * 1024;

    // SAFETY: The test owns all blocks. Each reallocation passes the current
    // allocation and uses the returned pointer after success.
    unsafe {
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        for zeroed in [false, true] {
            let global = if zeroed {
                mi_zalloc_reserve(INITIAL, RESERVE)
            } else {
                mi_malloc_reserve(INITIAL, RESERVE)
            };
            let local = if zeroed {
                mi_heap_zalloc_reserve(heap, INITIAL, RESERVE)
            } else {
                mi_heap_malloc_reserve(heap, INITIAL, RESERVE)
            };
            for block in [global, local] {
                assert!(!block.is_null());
                if zeroed {
                    assert!(
                        std::slice::from_raw_parts(block.cast::<u8>(), INITIAL)
                            .iter()
                            .all(|&byte| byte == 0)
                    );
                }
                block.cast::<u8>().write_bytes(0x5A, INITIAL);
            }
            assert!(mi_heap_realloc(heap, global, GROWN).is_null());
            assert!(mi_realloc(local, GROWN).is_null());

            let global = mi_rezalloc_sized(global, INITIAL, GROWN).cast::<u8>();
            let local = mi_heap_rezalloc_sized(heap, local, INITIAL, GROWN).cast::<u8>();
            for block in [global, local] {
                assert!(!block.is_null());
                let bytes = std::slice::from_raw_parts(block, GROWN);
                assert!(bytes[..INITIAL].iter().all(|&byte| byte == 0x5A));
                assert!(bytes[INITIAL..].iter().all(|&byte| byte == 0));
                mi_free(block.cast());
            }
        }
        mi_heap_delete(heap);
    }
}

fn sized_reallocation_preserves_only_the_requested_prefix() {
    unsafe {
        let ptr = mi_malloc(80).cast::<u8>();
        assert!(!ptr.is_null());
        ptr.write_bytes(0xA5, 80);
        let grown = mi_rezalloc_sized(ptr.cast(), 37, 81).cast::<u8>();
        assert!(!grown.is_null());
        assert_eq!(std::slice::from_raw_parts(grown, 37), &[0xA5; 37]);
        assert_eq!(std::slice::from_raw_parts(grown.add(37), 44), &[0; 44]);
        mi_free(grown.cast());

        let heap = mi_heap_new();
        assert!(!heap.is_null());
        let theap = mi_heap_get_theap(heap);
        assert!(!theap.is_null());
        assert_eq!(mi_theap_get_heap(theap), heap);
        let ptr = mi_theap_malloc(theap, 40).cast::<u8>();
        assert!(!ptr.is_null());
        ptr.write_bytes(0x5A, 40);
        assert!(mi_heap_recalloc_sized(heap, ptr.cast(), 5, usize::MAX, 8).is_null());
        assert_eq!(std::slice::from_raw_parts(ptr, 40), &[0x5A; 40]);
        let moved =
            mi_heap_recalloc_aligned_at_sized(heap, ptr.cast(), 5, 50, 8, 256, 3).cast::<u8>();
        assert!(!moved.is_null());
        assert_eq!((moved.addr() + 3) % 256, 0);
        assert_eq!(std::slice::from_raw_parts(moved, 40), &[0x5A; 40]);
        assert_eq!(std::slice::from_raw_parts(moved.add(40), 360), &[0; 360]);
        let aligned =
            mi_theap_rezalloc_aligned_sized(theap, moved.cast(), 40, 4096, 4096).cast::<u8>();
        assert!(!aligned.is_null());
        assert_eq!(aligned.addr() % 4096, 0);
        assert_eq!(std::slice::from_raw_parts(aligned, 40), &[0x5A; 40]);
        assert!(
            std::slice::from_raw_parts(aligned.add(40), 4096 - 40)
                .iter()
                .all(|&b| b == 0)
        );
        mi_free_sized_aligned(aligned.cast(), 4096, 4096);
        mi_heap_delete(heap);
    }
}

fn main() {
    #[cfg(feature = "no_profile")]
    {
        if std::env::args().any(|arg| arg == "--profile-environment-probe") {
            for _ in 0..128 {
                unsafe {
                    let ptr = mi_malloc(64 * 1024);
                    assert!(!ptr.is_null());
                    mi_free(ptr);
                }
            }
            return;
        }
        no_profile_ignores_automatic_profile_startup();
    }
    header_and_runtime_versions_agree();
    profiler_versions_and_targeted_detach_match_upstream();
    usdt_profiler_symbols_link();
    qsbr_constructor_is_linked_but_requires_a_runtime_adapter();
    deleted_context_preserves_blocks_and_resets_the_default();
    foreign_abandon_requires_a_quiescent_owner();
    worker_exit_preserves_live_blocks_in_default_and_custom_heaps();
    heap_lifecycle_includes_direct_os_pages();
    additional_allocation_symbols_link_and_preserve_data();
    sized_reallocation_preserves_only_the_requested_prefix();
    usable_size_outputs_work_on_native_allocations();
    official_rust_sys_exports_link_and_preserve_ownership();
    official_statistics_exports_link();
    legacy_heap_region_query_is_linked();
    page_callbacks_balance_acquisitions_and_support_veto();
    reserve_allocations_grow_and_cross_heap_realloc_preserves_the_block();
    new_option_ids_match_upstream_header();
    // Keep this process-wide purge check in this serial integration executable,
    // not in the parallel unit-test harness that allocates on other threads.
    unsafe { mi_arenas_purge() };
    usable_size_symbols_work_without_override();
    diagnostic_callbacks_receive_their_state();
    destroy_collects_pending_cross_thread_frees();
    destroyed_heap_address_reuse_invalidates_cached_theap();
    #[cfg(feature = "no_thp")]
    no_thp_sets_the_runtime_default();
    #[cfg(all(feature = "override", not(target_os = "windows")))]
    override_routes_system_allocations_to_mimalloc();
    profiler_callbacks_match_upstream_abi();
    sampled_capacity_and_callback_storage_match_native_bounds();
    aligned_profiler_callbacks_report_the_user_pointer_and_size();
    profiler_reaches_new_heaps_and_workers_without_recursive_samples();
    pprof_snapshot_matches_build_sampling_mode();
    println!("upstream API integration checks passed");
}

fn aligned_profiler_callbacks_report_the_user_pointer_and_size() {
    let mut profiler = test_profiler();
    let attempts = if MI_PROFILE_ENABLED { 2048 } else { 1 };
    // Allocate scratch space before attaching the main-heap profiler, since
    // override can route Rust's system allocations through that heap.
    let mut unsampled = Vec::with_capacity(attempts);
    // SAFETY: This serial harness keeps the profiler at a fixed address
    // until detachment and frees each block after checking it.
    unsafe {
        // Starting a profiler synchronizes the current context of the main
        // heap immediately. Other heaps pick up the registration lazily.
        let heap = mi_heap_main();
        assert!(!heap.is_null());
        mi_free(mi_heap_malloc(heap, 64));
        assert!(mi_heap_profile(heap, &mut profiler.hooks));
        mi_profiler_start(&mut profiler.hooks);

        for (size, alignment, offset) in [(24, 64, 0), (257, 4096, 1), (24, 4 << 20, 0)] {
            let mut sampled = false;
            for _ in 0..attempts {
                let allocs = profiler.allocations.load(Ordering::Relaxed);
                let frees = profiler.frees.load(Ordering::Relaxed);
                let ptr = mi_heap_zalloc_aligned_at(heap, size, alignment, offset);
                assert!(!ptr.is_null());
                assert_eq!((ptr.addr() + offset) % alignment, 0);
                assert!(mi_usable_size(ptr) >= size);
                assert!(
                    std::slice::from_raw_parts(ptr.cast::<u8>(), size)
                        .iter()
                        .all(|&byte| byte == 0)
                );

                let alloc_callbacks = profiler.allocations.load(Ordering::Relaxed) - allocs;
                let freed_during_alloc = profiler.frees.load(Ordering::Relaxed) - frees;
                assert!(freed_during_alloc <= alloc_callbacks);
                assert!(MI_PROFILE_ENABLED || alloc_callbacks == 0);
                if alloc_callbacks != 0 {
                    assert_eq!(profiler.last_size.load(Ordering::Relaxed), size);
                }
                // The fast sampler can defer accounting until a page refill.
                // Keep unsampled blocks live so reuse cannot stall it.
                // A sampled alignment candidate freed inside the native call
                // also does not account for the returned block.
                if alloc_callbacks == freed_during_alloc {
                    unsampled.push(ptr);
                    continue;
                }
                assert_eq!(alloc_callbacks - freed_during_alloc, 1);
                assert_eq!(profiler.last_alloc.load(Ordering::Relaxed), ptr);
                mi_free(ptr);
                assert_eq!(
                    profiler.frees.load(Ordering::Relaxed) - frees,
                    alloc_callbacks
                );
                assert_eq!(profiler.last_free.load(Ordering::Relaxed), ptr);
                sampled = true;
                break;
            }
            let frees = profiler.frees.load(Ordering::Relaxed);
            for ptr in unsampled.drain(..) {
                mi_free(ptr);
            }
            assert_eq!(profiler.frees.load(Ordering::Relaxed), frees);
            assert_eq!(
                sampled, MI_PROFILE_ENABLED,
                "size={size}, alignment={alignment}, offset={offset}"
            );
        }

        mi_profiler_stop(&mut profiler.hooks);
        assert!(mi_heap_profile_detach(heap, &mut profiler.hooks));
    }
}

fn profiler_versions_and_targeted_detach_match_upstream() {
    let mut first = test_profiler();
    let mut second = test_profiler();
    let mut incompatible = mi_profiler_t {
        version: MI_PROFILE_VERSION - 1,
        ..mi_profiler_t::default()
    };
    // SAFETY: All three tables stay at fixed addresses through detachment.
    // This serial harness owns the heap and completes all callbacks here.
    unsafe {
        let heap = mi_heap_new();
        assert!(!heap.is_null());
        assert!(!mi_heap_profile(heap, &mut incompatible));
        assert!(mi_heap_profile(heap, &mut first.hooks));
        assert!(mi_heap_profile(heap, &mut second.hooks));
        assert!(!mi_heap_profile(heap, &mut first.hooks));
        mi_profiler_start(&mut first.hooks);
        mi_profiler_start(&mut second.hooks);
        for _ in 0..2048 {
            let ptr = mi_heap_malloc(heap, 64 * 1024);
            assert!(!ptr.is_null());
            mi_free(ptr);
        }
        let first_count = first.allocations.load(Ordering::Relaxed);
        let second_count = second.allocations.load(Ordering::Relaxed);
        assert_eq!(first_count > 0, MI_PROFILE_ENABLED);
        assert_eq!(second_count, first_count);
        mi_profiler_stop(&mut first.hooks);
        assert!(mi_heap_profile_detach(heap, &mut first.hooks));
        assert!(!mi_heap_profile_detach(heap, &mut first.hooks));
        let ptr = mi_heap_malloc(heap, 64 * 1024);
        assert!(!ptr.is_null());
        mi_free(ptr);
        assert_eq!(first.allocations.load(Ordering::Relaxed), first_count);
        assert_eq!(
            second.allocations.load(Ordering::Relaxed),
            second_count + usize::from(MI_PROFILE_ENABLED)
        );
        mi_profiler_stop(&mut second.hooks);
        assert!(mi_heap_profile_detach(heap, &mut second.hooks));
        mi_heap_delete(heap);
    }
}

fn usdt_profiler_symbols_link() {
    // SAFETY: The handle stays local and is never attached to a heap.
    unsafe {
        let profiler = mi_usdt_profiler_new(0);
        if !MI_PROFILE_ENABLED {
            assert!(profiler.is_null(), "no_profile must disable USDT sampling");
        }
        if !profiler.is_null() {
            assert_eq!((*profiler).version, MI_PROFILE_VERSION);
            mi_usdt_profiler_delete(profiler);
        }
    }
}
