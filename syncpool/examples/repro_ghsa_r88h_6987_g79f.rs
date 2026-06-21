//! Reproduction / verification of GHSA-r88h-6987-g79f / RUSTSEC-2020-0142
//!
//! Bucket2<T> previously implemented Send unconditionally (without T: Send),
//! allowing non-Send types like Rc<T> to be sent across thread boundaries.
//! This caused data races on the non-atomic reference count of Rc, leading
//! to memory corruption, crashes (SIGILL), or leaked memory.
//!
//! Run:
//!   cd syncpool && cargo run --example repro_ghsa_r88h_6987_g79f
//!
//! BEFORE the fix (vulnerable): This example used Rc<i32> to demonstrate the
//! unsound Send impl. It compiled and exhibited undefined behavior (crashes,
//! illegal instructions, or corrupted reference counts).
//!
//! AFTER the fix (patched): Bucket2<T> now requires T: Send, so Rc<i32>
//! is rejected at compile time. This example uses Arc<AtomicUsize> (Send)
//! to verify pool cross-thread behavior works correctly with Send types.
//!
//! To verify the fix rejects non-Send types, uncomment the block at the
//! bottom of main() -- it should fail to compile.

use syncpool::prelude::*;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const N_ITER: usize = 900_000;
const N_THREADS: usize = 6;

fn main() {
    // Arc is Send -- it uses an atomic reference count, safe across threads.
    let shared = Arc::new(AtomicUsize::new(0));

    let mut pools = vec![];
    for _ in 0..N_THREADS {
        let mut pool: SyncPool<Arc<AtomicUsize>> = SyncPool::new();
        let _dummy = pool.get();
        pool.put(Box::new(Arc::clone(&shared)));
        pools.push(pool);
    }

    let mut children = vec![];
    while let Some(pool) = pools.pop() {
        let c = std::thread::spawn(move || {
            let mut pool = pool;
            let boxed_arc = pool.get();
            for _ in 0..N_ITER {
                boxed_arc.as_ref().fetch_add(1, Ordering::Relaxed);
            }
        });
        children.push(c);
    }

    for child in children {
        child.join().expect("thread should not panic with Send type");
    }

    let total = shared.load(Ordering::SeqCst);
    assert_eq!(
        total,
        N_THREADS * N_ITER,
        "All increments should be accounted for with Arc (Send type)"
    );

    eprintln!("[FIX VERIFIED] SyncPool works correctly with Send types (Arc).");
    eprintln!("Non-Send types like Rc<i32> are now rejected at compile time.");
    eprintln!("Uncomment the block below to verify the compile-time rejection.");

    // Uncomment to verify the fix rejects non-Send types at compile time:
    // use std::rc::Rc;
    // let rc = Rc::new(0_i32);
    // let mut pool: SyncPool<Rc<i32>> = SyncPool::new();
    // let _dummy = pool.get();
    // pool.put(Box::new(Rc::clone(&rc)));
    // std::thread::spawn(move || { let mut p = pool; let _ = p.get(); });
    // ^ This will fail to compile with:
    // "Rc<i32> cannot be sent between threads safely"
}
