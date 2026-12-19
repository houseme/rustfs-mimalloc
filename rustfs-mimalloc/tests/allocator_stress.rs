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
