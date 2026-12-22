//! Bounded producer/consumer workloads with explicit MiMalloc calls.
use rustfs_mimalloc::{MI_SMALL_SIZE_MAX, MiMalloc};
use std::{
    alloc::{GlobalAlloc, Layout},
    ptr::NonNull,
    sync::mpsc,
    thread,
    time::Instant,
};

const BATCH: usize = 64;
const SIZES: [usize; 17] = [
    1,
    7,
    8,
    15,
    16,
    17,
    63,
    73,
    128,
    255,
    MI_SMALL_SIZE_MAX - 1,
    MI_SMALL_SIZE_MAX,
    MI_SMALL_SIZE_MAX + 1,
    4095,
    4096,
    8193,
    65536,
];
const ALIGNS: [usize; 8] = [1, 4, 8, 16, 32, 64, 256, 4096];

struct Block {
    ptr: NonNull<u8>,
    layout: Layout,
    tag: u8,
}

// SAFETY: The channel transfers exclusive ownership. MiMalloc supports
// resizing and freeing a default-heap allocation on another thread.
unsafe impl Send for Block {}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: Only a successful realloc replaces the live pointer and layout.
        unsafe { MiMalloc.dealloc(self.ptr.as_ptr(), self.layout) }
    }
}

impl Block {
    fn new(index: usize) -> Self {
        let size = SIZES[index % SIZES.len()];
        let align = ALIGNS[index % ALIGNS.len()];
        let layout = Layout::from_size_align(size, align).unwrap();
        let zeroed = (index / ALIGNS.len()).is_multiple_of(2);
        // SAFETY: Every layout in the matrix has a nonzero size.
        let raw = unsafe {
            if zeroed {
                MiMalloc.alloc_zeroed(layout)
            } else {
                MiMalloc.alloc(layout)
            }
        };
        let ptr = NonNull::new(raw).expect("allocation failed");
        let tag = (index % 251 + 1) as u8;
        let block = Self { ptr, layout, tag };
        assert_eq!(raw.addr() % align, 0, "{layout:?}");
        // SAFETY: Read only initialized bytes, then fill the complete payload.
        unsafe {
            if zeroed {
                assert!(
                    std::slice::from_raw_parts(raw, size)
                        .iter()
                        .all(|&b| b == 0)
                );
            }
            raw.write_bytes(tag, size);
        }
        block
    }

    fn resize(&mut self, size: usize) {
        let new = Layout::from_size_align(size, self.layout.align()).unwrap();
        let prefix = size.min(self.layout.size());
        // SAFETY: The block is exclusively owned, and the new layout is
        // nonempty with the original alignment. Failure leaves self valid.
        let raw = unsafe { MiMalloc.realloc(self.ptr.as_ptr(), self.layout, size) };
        self.ptr = NonNull::new(raw).expect("remote realloc failed");
        self.layout = new;
        assert_eq!(raw.addr() % new.align(), 0, "{new:?}");
        // SAFETY: Reallocation preserves the initialized prefix. Initialize
        // any new tail before the next resize.
        unsafe {
            assert!(
                std::slice::from_raw_parts(raw, prefix)
                    .iter()
                    .all(|&b| b == self.tag),
                "corrupt prefix after resize to {new:?}"
            );
            raw.add(prefix).write_bytes(self.tag, size - prefix);
        }
    }
}

fn run(pairs: usize, rounds: usize) {
    let start = Instant::now();
    let mut timings = thread::scope(|scope| {
        let mut consumers = Vec::new();
        for pair in 0..pairs {
            let (tx, rx) = mpsc::sync_channel::<Vec<Block>>(2);
            scope.spawn(move || {
                for round in 0..rounds {
                    let base = (round * pairs + pair) * BATCH;
                    let batch = (base..base + BATCH).map(Block::new).collect();
                    tx.send(batch).unwrap();
                    if round % 32 == 0 {
                        MiMalloc::collect(false);
                    }
                }
            });
            consumers.push(scope.spawn(move || {
                let mut times = Vec::with_capacity(rounds);
                for (round, mut batch) in rx.into_iter().enumerate() {
                    let started = Instant::now();
                    // An odd stride visits every slot once in a power-of-two batch.
                    for i in 0..BATCH {
                        let block = &mut batch[(i * 17 + round) % BATCH];
                        let original = block.layout.size();
                        block.resize(SIZES[(round + i) % SIZES.len()]);
                        block.resize(original);
                    }
                    drop(batch);
                    times.push(started.elapsed());
                }
                MiMalloc::collect(false);
                times
            }));
        }
        consumers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    let elapsed = start.elapsed();
    assert_eq!(timings.len(), pairs * rounds);
    timings.sort_unstable();
    let p99 = timings[(timings.len() * 99).div_ceil(100) - 1];
    let blocks = pairs * rounds * BATCH;
    let memory = MiMalloc::process_info();
    eprintln!(
        "pairs={pairs} blocks={blocks} blocks_per_sec={:.0} consumer_batch_p99_us={} rss_bytes={} peak_rss_bytes={}",
        blocks as f64 / elapsed.as_secs_f64(),
        p99.as_micros(),
        memory.current_rss,
        memory.peak_rss
    );
}

#[test]
fn mixed_remote_resize_and_free() {
    run(2, 8);
}

#[test]
#[ignore = "sustained allocation, remote resize and free with payload verification"]
fn mixed_remote_resize_and_free_stress() {
    for pairs in [1, 2, 4, 8] {
        run(pairs, 4096);
    }
}

/// Run one size and worker count per process so RSS and peaks stay comparable.
/// MI_PROBE_WORKERS=0 frees locally. Set MI_PROBE_CONTIGUOUS=0 to interleave.
#[test]
#[ignore = "release-only page, batch free latency and resident memory probe"]
fn page_refill_and_remote_free_probe() {
    use rustfs_mimalloc::heap::Heap;
    use std::sync::Barrier;

    const COUNT: usize = 131072;
    const GROUP: usize = 32;
    const SAMPLES: usize = COUNT / GROUP;
    let rounds = std::env::var("MI_PROBE_ROUNDS")
        .unwrap_or_else(|_| "8".into())
        .parse::<usize>()
        .unwrap();
    assert!(rounds > 0);
    let enabled = |name| match std::env::var(name).as_deref() {
        Ok("0") => false,
        Ok("1") | Err(std::env::VarError::NotPresent) => true,
        _ => panic!("{name} must be 0 or 1"),
    };
    let contiguous = enabled("MI_PROBE_CONTIGUOUS");
    let bulk = enabled("MI_PROBE_BATCH");
    let size = std::env::var("MI_PROBE_SIZE")
        .unwrap_or_else(|_| "73".into())
        .parse::<usize>()
        .unwrap();
    let workers = std::env::var("MI_PROBE_WORKERS")
        .unwrap_or_else(|_| "1".into())
        .parse::<usize>()
        .unwrap();
    assert!((1..=MI_SMALL_SIZE_MAX).contains(&size));
    assert!(matches!(workers, 0 | 1 | 2 | 4 | 8));
    let layout = Layout::from_size_align(size, 16).unwrap();
    let heap = Heap::new().unwrap();
    let local = heap.thread_local().unwrap();
    let mut addresses = vec![1usize; COUNT];
    let mut sorted = addresses.clone();
    let mut ns = vec![1u64; SAMPLES];
    // Fault in the measuring buffers before the RSS baseline.
    std::hint::black_box((&mut addresses, &mut sorted, &mut ns));
    let rss = || MiMalloc::process_info().current_rss;
    let baseline = rss();
    let base_commit = MiMalloc::process_info().current_commit;
    for sample in &mut ns {
        let start = Instant::now();
        *sample = start.elapsed().as_nanos() as u64;
    }
    ns.sort_unstable();
    eprintln!(
        "baseline={baseline} base_commit={base_commit} group={GROUP} contiguous={contiguous} bulk={bulk} timer_p50_ns={} timer_p99_ns={}",
        ns[SAMPLES / 2],
        ns[(SAMPLES * 99).div_ceil(100) - 1]
    );
    for round in 0..rounds {
        let start = Instant::now();
        for addr in &mut addresses {
            // SAFETY: The context stays on its initialized owner thread.
            *addr = unsafe { local.alloc(layout) }.expose_provenance();
        }
        let alloc_ns = start.elapsed().as_nanos() as f64 / COUNT as f64;
        sorted.copy_from_slice(&addresses);
        sorted.sort_unstable();
        assert_ne!(sorted[0], 0);
        assert!(sorted.windows(2).all(|p| p[1] - p[0] >= size));
        for (i, &addr) in addresses.iter().enumerate() {
            assert_eq!(addr % layout.align(), 0);
            // SAFETY: Distinct live blocks with the requested extent.
            unsafe {
                std::ptr::with_exposed_provenance_mut::<u8>(addr)
                    .write_bytes((i % 251 + 1) as u8, size)
            };
        }
        let mut pages = 0;
        let mut used = 0;
        // SAFETY: Private heap, no outstanding workers, no mutation during traversal.
        unsafe {
            assert!(heap.visit_blocks(false, &mut |area, _, _| {
                if area.used > 0 {
                    pages += 1;
                    used += area.used;
                }
                true
            }));
        }
        assert!(pages > 1);
        assert_eq!(used, COUNT);
        for (i, &addr) in addresses.iter().enumerate() {
            // SAFETY: Each payload was initialized above and has not been freed.
            let bytes = unsafe {
                std::slice::from_raw_parts(std::ptr::with_exposed_provenance::<u8>(addr), size)
            };
            assert!(bytes.iter().all(|&b| b == (i % 251 + 1) as u8));
        }
        let live = rss();
        let commit = MiMalloc::process_info().current_commit;
        let barrier = Barrier::new(workers.max(1));
        let free = |lane: usize, samples: &mut [u64]| {
            barrier.wait();
            let (offset, stride) = if contiguous {
                (lane * (COUNT / workers.max(1)), 1)
            } else {
                (lane, workers.max(1))
            };
            for (batch, slot) in samples.iter_mut().enumerate() {
                let start = Instant::now();
                let blocks = (batch * GROUP..(batch + 1) * GROUP)
                    .map(|i| std::ptr::with_exposed_provenance_mut(addresses[i * stride + offset]));
                // SAFETY: Disjoint lanes transfer each block once with its original layout.
                unsafe {
                    if bulk {
                        heap.dealloc_batch(blocks, layout);
                    } else {
                        for ptr in blocks {
                            heap.dealloc(ptr, layout);
                        }
                    }
                }
                *slot = start.elapsed().as_nanos() as u64;
            }
        };
        if workers == 0 {
            free(0, &mut ns);
        } else {
            thread::scope(|scope| {
                for (lane, samples) in ns.chunks_mut(SAMPLES / workers).enumerate() {
                    let free = &free;
                    scope.spawn(move || free(lane, samples));
                }
            });
        }
        let freed = rss();
        ns.sort_unstable();
        let pct = |n: usize| ns[(SAMPLES * n).div_ceil(1000) - 1];
        eprintln!(
            "size={size} workers={workers} round={round} pages={pages} alloc_ns={alloc_ns:.2} p50={} p99={} p999={} live={live} commit={commit} freed={freed}",
            pct(500),
            pct(990),
            pct(999)
        );
    }
    thread::sleep(std::time::Duration::from_millis(250));
    let idle = rss();
    let mode = std::env::var("MI_PROBE_COLLECT").unwrap_or_else(|_| "force".into());
    let start = Instant::now();
    match mode.as_str() {
        "none" => {}
        // SAFETY: The owner is still active and all workers have joined.
        "normal" | "force" => unsafe { local.collect(mode == "force") },
        _ => panic!("MI_PROBE_COLLECT must be none, normal or force"),
    }
    let collect_us = start.elapsed().as_micros();
    let collected = rss();
    let end_commit = MiMalloc::process_info().current_commit;
    let peak = MiMalloc::process_info().peak_rss;
    let start = Instant::now();
    for address in &mut addresses {
        // SAFETY: The same owner context remains live after collection.
        let p = unsafe { local.alloc(layout) };
        assert!(!p.is_null());
        // SAFETY: Touch the entire fresh allocation to include page faults.
        unsafe { p.write_bytes(0xa5, size) };
        *address = p.expose_provenance();
    }
    let refill_us = start.elapsed().as_micros();
    // Read back after timing so the refill cannot skip touching the payload.
    for &address in &addresses {
        // SAFETY: All refill blocks remain initialized and exclusively owned.
        let bytes = unsafe {
            std::slice::from_raw_parts(std::ptr::with_exposed_provenance::<u8>(address), size)
        };
        assert!(bytes.iter().all(|&byte| byte == 0xa5));
    }
    // SAFETY: Each fresh allocation is transferred once with its original layout.
    unsafe {
        heap.dealloc_batch(
            addresses
                .into_iter()
                .map(std::ptr::with_exposed_provenance_mut),
            layout,
        )
    };
    // Count residual blocks only after timing and memory snapshots, because
    // the native visitor itself drains remote frees.
    let mut remaining = 0;
    // SAFETY: Private heap with no other active workers or live allocations.
    unsafe {
        assert!(heap.visit_blocks(false, &mut |area, _, _| {
            remaining += area.used;
            true
        }));
    }
    assert_eq!(remaining, 0);
    eprintln!(
        "idle={idle} collected={collected} peak={peak} end_commit={end_commit} mode={mode} collect_us={collect_us} refill_us={refill_us}"
    );
}
