//! Use explicit calls so the test harness, reporter and thread setup do not
//! contribute any events to the conservation check.
#![cfg(not(feature = "no_hooks"))]

use rustfs_mimalloc_profiling::{MimallocConfig, Profiler, SamplingAllocator, mimalloc_stats};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{Mutex, mpsc};
use std::thread;

static ALLOCATOR: SamplingAllocator<System> = SamplingAllocator::with_allocator(System);
static SESSION: Mutex<()> = Mutex::new(());

fn round_trip() {
    // At a one-byte interval this size exceeds the longest possible interval
    // from the 53-bit sampler. Each successful allocation generates one hit.
    let layout = Layout::from_size_align(128, 16).unwrap();
    // SAFETY: The allocation is nonempty and returned exactly once through
    // the same provider with its original layout.
    unsafe {
        let ptr = ALLOCATOR.alloc(layout);
        assert!(!ptr.is_null());
        std::hint::black_box(ptr);
        ALLOCATOR.dealloc(ptr, layout);
    }
}

fn check_accounting(workers: usize, iterations: usize, live: bool) {
    let config = MimallocConfig {
        sample_interval_bytes: 1,
        ring_capacity: 31,
        report_drain_limit: 7,
        live_heap_tracking: live,
        ..MimallocConfig::default()
    };
    let mut profiler = Profiler::start(config).unwrap();
    let gate = Mutex::new(());
    thread::scope(|scope| {
        // Force a nonempty drain while workers still own their rings. The
        // gate opens on unwind too, so a failed assertion cannot strand them.
        let paused = gate.lock().unwrap();
        let gate = &gate;
        let (ready, arrivals) = mpsc::channel();
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let ready = ready.clone();
            let handle = thread::Builder::new()
                .stack_size(256 * 1024)
                .spawn_scoped(scope, move || {
                    for _ in 0..iterations / 2 {
                        round_trip();
                    }
                    ready.send(()).unwrap();
                    drop(ready);
                    drop(gate.lock().unwrap());
                    for _ in iterations / 2..iterations {
                        round_trip();
                    }
                })
                .unwrap();
            handles.push(handle);
        }
        drop(ready);
        assert_eq!(arrivals.iter().count(), workers);
        profiler.report().unwrap();
        assert_eq!(
            mimalloc_stats().reported_samples,
            config.report_drain_limit as u64
        );
        drop(paused);
        for _ in 1..8 {
            profiler.report().unwrap();
        }
        for handle in handles {
            handle.join().unwrap();
        }
    });
    // All worker rings are gone. Only the bounded global backlog remains.
    for _ in 0..config.ring_capacity.div_ceil(config.report_drain_limit) {
        if mimalloc_stats().buffered_samples == Some(0) {
            break;
        }
        profiler.report().unwrap();
    }
    let stats = mimalloc_stats();
    assert_eq!(stats.buffered_samples, Some(0));
    assert_eq!(stats.live_samples, 0);
    assert!(stats.reported_samples > 0 && stats.dropped_samples > 0);
    assert_eq!(
        stats.reported_samples + stats.dropped_samples,
        (workers * iterations) as u64,
        "{stats:?}"
    );
    eprintln!("workers={workers} live={live} {stats:?}");
}

#[test]
fn queue_pressure_accounts_for_every_hit_across_session_restart() {
    let _guard = SESSION.lock().unwrap();
    round_trip();
    for live in [false, true] {
        check_accounting(4, 128, live);
    }
}

#[test]
#[ignore = "run in release mode to exercise sustained saturation and concurrent exits"]
fn sustained_queue_pressure() {
    let _guard = SESSION.lock().unwrap();
    round_trip();
    for live in [false, true] {
        check_accounting(16, 4096, live);
    }
}
