//! Benchmarks: mimalloc vs system allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};

#[global_allocator]
static GLOBAL: rustfs_mimalloc::MiMalloc = rustfs_mimalloc::MiMalloc;

const THREADED_OPS_PER_WORKER: usize = 512;

fn bench_alloc_dealloc(c: &mut Criterion) {
    let mut group = c.benchmark_group("alloc_dealloc");
    for size in [8, 64, 256, 1024, 4096, 65536] {
        // Use System explicitly; the global allocator above is mimalloc.
        // With override enabled the C allocator is intercepted as well.
        if !cfg!(feature = "override") {
            group.bench_with_input(BenchmarkId::new("system", size), &size, |b, &size| {
                let layout = Layout::from_size_align(size, 8).unwrap();
                b.iter(|| unsafe {
                    let ptr = System.alloc(layout);
                    assert!(!ptr.is_null());
                    std::hint::black_box(ptr);
                    System.dealloc(ptr, layout);
                });
            });
        }
        group.bench_with_input(BenchmarkId::new("mimalloc", size), &size, |b, &size| {
            let layout = Layout::from_size_align(size, 8).unwrap();
            b.iter(|| unsafe {
                let ptr = std::alloc::alloc(layout);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                std::alloc::dealloc(ptr, layout);
            });
        });
    }
    group.finish();
}

fn bench_aligned_alloc(c: &mut Criterion) {
    let mut group = c.benchmark_group("aligned_alloc");
    let cases = [
        ("mimalloc", 128, 8),
        ("mimalloc", 128, 64),
        ("mimalloc", 128, 256),
        ("mimalloc", 128, 1024),
        ("mimalloc", 128, 4096),
        // This alignment exceeds the native page over-allocation limit.
        ("mimalloc_singleton", 24, 4 * 1024 * 1024),
    ];
    for (name, size, align) in cases {
        let layout = Layout::from_size_align(size, align).unwrap();
        group.bench_function(BenchmarkId::new(name, align), |b| {
            b.iter(|| unsafe {
                let ptr = std::alloc::alloc(layout);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                std::alloc::dealloc(ptr, layout);
            });
        });
    }
    group.finish();
}

fn bench_usable_capacity(c: &mut Criterion) {
    use rustfs_mimalloc_sys::{
        c_void, mi_free, mi_malloc, mi_malloc_aligned, mi_umalloc, mi_umalloc_aligned,
        mi_usable_size, mi_uzalloc, mi_zalloc,
    };
    use std::hint::black_box;

    fn measure(
        group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
        id: BenchmarkId,
        size: usize,
        alignment: usize,
        allocate: impl Fn(usize) -> (*mut c_void, usize),
    ) {
        let (ptr, usable) = allocate(size);
        assert!(!ptr.is_null());
        assert_eq!(ptr as usize % alignment, 0);
        assert!(usable >= size);
        unsafe {
            assert_eq!(usable, mi_usable_size(ptr));
            mi_free(ptr);
        }
        group.bench_function(id, |b| {
            b.iter(|| {
                let (ptr, usable) = allocate(black_box(size));
                assert!(!ptr.is_null());
                black_box(usable);
                unsafe {
                    ptr.cast::<u8>().write_bytes(0x5a, size);
                    black_box(ptr);
                    mi_free(ptr);
                }
            });
        });
    }

    let mut group = c.benchmark_group("usable_capacity");
    // Keep each native call direct in the measured loop.
    macro_rules! compare {
        ($name:expr, $size:expr, $alignment:expr, $alloc:ident, $with_size:ident $(, $arg:expr)?) => {{
            measure(
                &mut group,
                BenchmarkId::new("separate", $name),
                $size,
                $alignment,
                |size| unsafe {
                    let ptr = $alloc(size $(, $arg)?);
                    (ptr, mi_usable_size(ptr))
                },
            );
            measure(
                &mut group,
                BenchmarkId::new("combined", $name),
                $size,
                $alignment,
                |size| unsafe {
                    let mut usable = 0;
                    let ptr = $with_size(size $(, $arg)?, &mut usable);
                    (ptr, usable)
                },
            );
        }};
    }
    let word = std::mem::align_of::<usize>();
    compare!("small-73", 73, word, mi_malloc, mi_umalloc);
    compare!("small-256", 256, word, mi_malloc, mi_umalloc);
    compare!("zeroed-73", 73, word, mi_zalloc, mi_uzalloc);
    compare!(
        "aligned-73-4096",
        73,
        4096,
        mi_malloc_aligned,
        mi_umalloc_aligned,
        4096
    );
    group.finish();
}

fn bench_small_free(c: &mut Criterion) {
    let mut group = c.benchmark_group("small_free_64");
    for local in [false, true] {
        group.bench_function(if local { "local" } else { "generic" }, |b| {
            b.iter(|| unsafe {
                let ptr = rustfs_mimalloc::MiMalloc::malloc_csize(64);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                // Immediate free on the allocating thread, no collection or heap deletion.
                if local {
                    rustfs_mimalloc::MiMalloc::free_small_local(ptr);
                } else {
                    rustfs_mimalloc_sys::mi_free(ptr.cast());
                }
            });
        });
    }
    group.finish();
}

// End-to-end producer/consumer batches: includes channel synchronization, but
// excludes worker startup and reuses the pointer buffer between iterations.
fn bench_cross_thread<A: GlobalAlloc + Copy + Send + 'static>(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    name: &str,
    allocator: A,
    size: usize,
) {
    const BATCH: usize = 256;
    group.throughput(Throughput::Elements(BATCH as u64));
    group.bench_function(BenchmarkId::new(name, size), |b| {
        let layout = Layout::from_size_align(size, 8).unwrap();
        let (send_batch, receive_batch) = std::sync::mpsc::sync_channel::<Vec<usize>>(0);
        let (send_empty, receive_empty) = std::sync::mpsc::sync_channel(0);
        let worker = std::thread::spawn(move || {
            for mut pointers in receive_batch {
                for address in pointers.drain(..) {
                    // The producer transfers ownership through the channel and
                    // initialized the first byte before sending the allocation.
                    unsafe {
                        let ptr = address as *mut u8;
                        std::hint::black_box(ptr.read());
                        allocator.dealloc(ptr, layout);
                    }
                }
                send_empty.send(pointers).unwrap();
            }
        });
        let mut batch = Some(Vec::with_capacity(BATCH));
        b.iter(|| {
            let mut pointers = batch.take().unwrap();
            for _ in 0..BATCH {
                unsafe {
                    let ptr = allocator.alloc(layout);
                    assert!(!ptr.is_null());
                    ptr.write(0x5A);
                    pointers.push(ptr as usize);
                }
            }
            send_batch.send(pointers).unwrap();
            batch = Some(receive_empty.recv().unwrap());
        });
        drop(send_batch);
        worker.join().unwrap();
    });
}

fn bench_cross_thread_free(c: &mut Criterion) {
    let mut group = c.benchmark_group("cross_thread_free_batch");
    for size in [64, 4096] {
        if !cfg!(feature = "override") {
            bench_cross_thread(&mut group, "system", System, size);
        }
        bench_cross_thread(&mut group, "mimalloc", rustfs_mimalloc::MiMalloc, size);
    }
    group.finish();
}

fn bench_heap_lookup(c: &mut Criterion) {
    let mut group = c.benchmark_group("heap_lookup");
    for size in [64, 4096] {
        let heap = rustfs_mimalloc::heap::Heap::new().unwrap();
        let layout = Layout::from_size_align(size, 8).unwrap();
        group.bench_function(BenchmarkId::new("heap_layout", size), |b| {
            b.iter(|| {
                let ptr = heap.alloc(layout);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                // SAFETY: Free the live block exactly once. Use the same
                // native free as the controls to isolate allocation dispatch.
                unsafe { rustfs_mimalloc_sys::mi_free(ptr.cast()) };
            });
        });
        group.bench_function(BenchmarkId::new("heap_aligned", size), |b| {
            b.iter(|| unsafe {
                let ptr = heap.malloc_aligned(size, 8);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            });
        });
        let local = heap.thread_local().unwrap();
        group.bench_function(BenchmarkId::new("cached_layout", size), |b| {
            // SAFETY: The context remains on its owner thread for the entire loop.
            b.iter(|| unsafe {
                let ptr = local.alloc(layout);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            });
        });
        group.bench_function(BenchmarkId::new("cached_aligned", size), |b| {
            b.iter(|| unsafe {
                let ptr = local.malloc_aligned(size, 8);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                rustfs_mimalloc_sys::mi_free(ptr.cast());
            });
        });
    }
    group.finish();
}

fn bench_heap_switching(c: &mut Criterion) {
    let mut group = c.benchmark_group("heap_switching");
    for size in [64, 4096] {
        let first = rustfs_mimalloc::heap::Heap::new().unwrap();
        let second = rustfs_mimalloc::heap::Heap::new().unwrap();
        group.bench_function(BenchmarkId::new("lookup", size), |b| {
            b.iter(|| unsafe {
                for heap in [&first, &second] {
                    let ptr = heap.malloc_aligned(size, 8);
                    assert!(!ptr.is_null());
                    std::hint::black_box(ptr);
                    rustfs_mimalloc_sys::mi_free(ptr.cast());
                }
            });
        });
        let first_cached = first.thread_local().unwrap();
        let second_cached = second.thread_local().unwrap();
        group.bench_function(BenchmarkId::new("cached", size), |b| {
            b.iter(|| unsafe {
                for local in [&first_cached, &second_cached] {
                    let ptr = local.malloc_aligned(size, 8);
                    assert!(!ptr.is_null());
                    std::hint::black_box(ptr);
                    rustfs_mimalloc_sys::mi_free(ptr.cast());
                }
            });
        });
    }
    group.finish();
}

fn bench_vec(c: &mut Criterion) {
    let mut group = c.benchmark_group("vec");
    group.bench_function("push_1000", |b| {
        b.iter(|| {
            let mut v = Vec::new();
            for i in 0i32..1000 {
                v.push(i);
            }
            std::hint::black_box(&v);
        });
    });
    group.bench_function("extend_10000", |b| {
        b.iter(|| {
            let mut v = Vec::with_capacity(10000);
            v.extend(0i32..10000);
            std::hint::black_box(&v);
        });
    });
    group.finish();
}

fn bench_alloc_zeroed(c: &mut Criterion) {
    let mut group = c.benchmark_group("alloc_zeroed");
    for size in [64, 4096, 65536] {
        if !cfg!(feature = "override") {
            group.bench_with_input(BenchmarkId::new("system", size), &size, |b, &size| {
                let layout = Layout::from_size_align(size, 8).unwrap();
                b.iter(|| unsafe {
                    let ptr = System.alloc_zeroed(layout);
                    assert!(!ptr.is_null());
                    std::hint::black_box(ptr);
                    System.dealloc(ptr, layout);
                });
            });
        }
        group.bench_with_input(BenchmarkId::new("mimalloc", size), &size, |b, &size| {
            let layout = Layout::from_size_align(size, 8).unwrap();
            b.iter(|| unsafe {
                let ptr = std::alloc::alloc_zeroed(layout);
                assert!(!ptr.is_null());
                std::hint::black_box(ptr);
                std::alloc::dealloc(ptr, layout);
            });
        });
    }
    group.finish();
}

fn bench_realloc(c: &mut Criterion) {
    let mut group = c.benchmark_group("realloc");
    for size in [64, 1024, 65536] {
        for new_size in [size, size * 2] {
            let variant = if new_size == size { "same" } else { "grow" };
            if !cfg!(feature = "override") {
                group.bench_function(BenchmarkId::new(format!("system_{variant}"), size), |b| {
                    let layout = Layout::from_size_align(size, 8).unwrap();
                    let new_layout = Layout::from_size_align(new_size, 8).unwrap();
                    b.iter(|| unsafe {
                        let ptr = System.alloc(layout);
                        assert!(!ptr.is_null());
                        let grown = System.realloc(ptr, layout, new_size);
                        assert!(!grown.is_null());
                        std::hint::black_box(grown);
                        System.dealloc(grown, new_layout);
                    });
                });
            }
            group.bench_function(BenchmarkId::new(format!("mimalloc_{variant}"), size), |b| {
                let layout = Layout::from_size_align(size, 8).unwrap();
                let new_layout = Layout::from_size_align(new_size, 8).unwrap();
                b.iter(|| unsafe {
                    let ptr = std::alloc::alloc(layout);
                    assert!(!ptr.is_null());
                    let grown = std::alloc::realloc(ptr, layout, new_size);
                    assert!(!grown.is_null());
                    std::hint::black_box(grown);
                    std::alloc::dealloc(grown, new_layout);
                });
            });
        }
    }
    group.finish();

    #[cfg(allocator_api_stable)]
    bench_allocator_resize(c);
}

// Keep a live block across iterations. Separate a size-class hit from a
// grow/shrink pair that usually has to copy, and include aligned controls.
#[cfg(allocator_api_stable)]
fn bench_allocator_resize(c: &mut Criterion) {
    use rustfs_mimalloc::{MiMallocExcess, heap::Heap};
    use std::alloc::Allocator;
    use std::hint::black_box;

    fn measure(
        group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
        name: &str,
        allocator: impl Allocator,
    ) {
        for (size, grown, align) in [(73, 79, 8), (73, 79, 16), (64, 1024, 16), (73, 512, 4096)] {
            let small = Layout::from_size_align(size, align).unwrap();
            let large = Layout::from_size_align(grown, align).unwrap();
            let id = BenchmarkId::new(name, format!("{size}-{grown}-align{align}"));
            group.bench_function(id, |b| {
                let mut block = allocator.allocate(small).unwrap();
                // SAFETY: Every successful resize transfers ownership to the
                // next call. Both layouts fit even when excess is returned.
                unsafe {
                    block.cast::<u8>().as_ptr().write(0x5a);
                    b.iter(|| {
                        let next = allocator.grow(block.cast(), small, large).unwrap();
                        block = allocator
                            .shrink(black_box(next).cast(), large, small)
                            .unwrap();
                        black_box(block);
                    });
                    assert_eq!(block.cast::<u8>().as_ptr().read(), 0x5a);
                    allocator.deallocate(block.cast(), small);
                }
            });
        }
    }

    let mut group = c.benchmark_group("allocator_resize");
    let heap = Heap::new().unwrap();
    measure(&mut group, "global", GLOBAL);
    measure(&mut group, "excess", MiMallocExcess);
    measure(&mut group, "heap", &heap);
    group.finish();
}

// Each worker allocates and frees its own blocks. The timed round includes two
// barriers; worker spawn/join stay outside it. Cross-thread ownership transfers
// are measured separately by cross_thread_free_batch.
fn bench_threaded<A: GlobalAlloc + Copy + Send + 'static>(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    name: &str,
    allocator: Option<A>,
    threads: usize,
) {
    group.bench_function(BenchmarkId::new(name, threads), |b| {
        let done = Arc::new(AtomicBool::new(false));
        let layout = Layout::from_size_align(128, 8).unwrap();
        let start = Arc::new(Barrier::new(threads + 1));
        let stop = Arc::new(Barrier::new(threads + 1));
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                let done = Arc::clone(&done);
                let start = Arc::clone(&start);
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || {
                    loop {
                        start.wait();
                        if done.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Some(allocator) = allocator {
                            for _ in 0..THREADED_OPS_PER_WORKER {
                                unsafe {
                                    let ptr = allocator.alloc(layout);
                                    assert!(!ptr.is_null());
                                    ptr.write(0x5A);
                                    std::hint::black_box(ptr);
                                    allocator.dealloc(ptr, layout);
                                }
                            }
                        }
                        stop.wait();
                    }
                })
            })
            .collect();
        b.iter(|| {
            start.wait();
            stop.wait();
        });
        done.store(true, Ordering::Relaxed);
        start.wait();
        for worker in workers {
            worker.join().unwrap();
        }
    });
}

fn bench_threaded_alloc_free(c: &mut Criterion) {
    let mut group = c.benchmark_group("threaded_alloc_free");
    for threads in [1, 2, 4, 8] {
        group.throughput(Throughput::Elements(
            (threads * THREADED_OPS_PER_WORKER) as u64,
        ));
        if !cfg!(feature = "override") {
            bench_threaded(&mut group, "system", Some(System), threads);
        }
        bench_threaded(
            &mut group,
            "mimalloc",
            Some(rustfs_mimalloc::MiMalloc),
            threads,
        );
    }
    group.finish();

    // Report synchronization separately, as rounds rather than allocations.
    // This is a diagnostic control, not a value to subtract from other rows.
    let mut control = c.benchmark_group("threaded_barrier_roundtrip");
    control.throughput(Throughput::Elements(1));
    for threads in [1, 2, 4, 8] {
        bench_threaded(&mut control, "barriers", None::<System>, threads);
    }
    control.finish();
}

criterion_group!(
    benches,
    bench_alloc_dealloc,
    bench_aligned_alloc,
    bench_usable_capacity,
    bench_small_free,
    bench_cross_thread_free,
    bench_threaded_alloc_free,
    bench_heap_lookup,
    bench_heap_switching,
    bench_vec,
    bench_alloc_zeroed,
    bench_realloc
);
criterion_main!(benches);
