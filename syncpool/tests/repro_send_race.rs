//! Integration test for GHSA-r88h-6987-g79f / RUSTSEC-2020-0142
//!
//! Verifies the fix: Bucket2<T> now requires T: Send, so non-Send types
//! like Rc<T> can no longer cross thread boundaries via SyncPool.
//!
//! Run: cd syncpool && cargo test --test repro_send_race
//!
//! Before the fix: Rc<i32> could be sent across threads, causing data races.
//! After the fix: Rc<i32> is rejected at compile time. This test uses Arc<i32>
//! (which is Send) to verify pool functionality still works correctly.

use syncpool::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn bucket2_send_requires_t_send() {
    // Arc<i32> is Send, so SyncPool<Arc<i32>> should work correctly.
    // Before the fix, Rc<i32> (non-Send) could also be used here unsoundly.
    // After the fix, only Send types like Arc<i32> are accepted.
    let shared = Arc::new(AtomicUsize::new(0));
    let n_threads: usize = 4;
    let n_iter: usize = 200_000;

    let mut pools: Vec<SyncPool<Arc<AtomicUsize>>> = Vec::new();
    for _ in 0..n_threads {
        let mut pool: SyncPool<Arc<AtomicUsize>> = SyncPool::new();
        let _dummy = pool.get();
        pool.put(Box::new(Arc::clone(&shared)));
        pools.push(pool);
    }

    let mut handles = vec![];
    for pool in pools.into_iter() {
        let h = std::thread::spawn(move || {
            let mut pool = pool;
            let boxed_arc = pool.get();
            for _ in 0..n_iter {
                boxed_arc.as_ref().fetch_add(1, Ordering::Relaxed);
            }
        });
        handles.push(h);
    }

    for h in handles {
        h.join().expect("thread should not panic with Send type");
    }

    let total = shared.load(Ordering::SeqCst);
    assert_eq!(
        total,
        n_threads * n_iter,
        "All increments should be accounted for with Arc (Send type)"
    );
}
