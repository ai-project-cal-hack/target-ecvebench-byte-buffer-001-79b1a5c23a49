//! Reproduction of GHSA-r88h-6987-g79f / RUSTSEC-2020-0142
//!
//! Bucket2<T> unconditionally implements Send (without requiring T: Send),
//! allowing non-Send types like Rc<T> to be sent across thread boundaries.
//! This causes data races on the non-atomic reference count of Rc, leading
//! to memory corruption, crashes (SIGILL), or leaked memory.
//!
//! Run:
//!   cd syncpool && cargo run --example repro_ghsa_r88h_6987_g79f
//!
//! On vulnerable versions (< 0.1.6), this program will exhibit undefined
//! behavior: crashes, illegal instructions, or the final assert will fail
//! (indicating a reference count data race / memory leak).
//!
//! On patched versions (>= 0.1.6), this program will not compile because
//! the compiler correctly rejects sending Rc<i32> across threads.

use syncpool::prelude::*;

use std::boxed::Box;
use std::rc::Rc;

const N_ITER: usize = 900_000;
const N_THREADS: usize = 6;

fn main() {
    // Rc is not Send -- it uses a non-atomic reference count.
    // Sending it across threads causes data races on that count.
    let rc = Rc::new(0_i32);

    // Create multiple pools, each holding a clone of the Rc.
    // This compiles ONLY because Bucket2<T> unsoundly impls Send for all T.
    let mut pools = vec![];
    for _ in 0..N_THREADS {
        let mut pool: SyncPool<Rc<i32>> = SyncPool::new();
        let _dummy = pool.get(); // ensure pool is initialized
        let malicious = Box::new(Rc::clone(&rc));
        pool.put(malicious);
        pools.push(pool);
    }

    let mut children = vec![];
    while let Some(pool) = pools.pop() {
        let c = std::thread::spawn(move || {
            // Pool is moved to a child thread -- this is the unsound Send.
            // The pool contains an Rc<i32> which is NOT safe to use from
            // another thread.
            let mut pool = pool;
            let boxed_rc = pool.get();

            // Multiple threads now concurrently clone the same Rc,
            // racing on its non-atomic reference count.
            for _ in 0..N_ITER {
                let _cloned = Rc::clone(boxed_rc.as_ref());
            }
        });
        children.push(c);
    }

    for child in children {
        if let Err(e) = child.join() {
            eprintln!("[VULN CONFIRMED] Thread panicked/crashed: {:?}", e);
            eprintln!("This demonstrates GHSA-r88h-6987-g79f: non-Send type \
                       was sent across threads via unsound Send impl on Bucket2.");
            std::process::exit(1);
        }
    }

    // If threads didn't crash, the reference count is almost certainly wrong
    // due to data races. With 6 threads each cloning 900_000 times, the
    // strong_count should be 1 (only `rc` remains), but data races on the
    // non-atomic counter will have corrupted it.
    let count = Rc::strong_count(&rc);
    if count != 1 {
        eprintln!("[VULN CONFIRMED] Rc::strong_count = {} (expected 1)", count);
        eprintln!("The non-atomic reference count was corrupted by concurrent \
                   access from multiple threads.");
        eprintln!("This demonstrates GHSA-r88h-6987-g79f.");
        std::process::exit(1);
    }

    // If we reach here without crashing or miscounting, the race didn't
    // manifest in this run (timing-dependent), but the code is still unsound.
    eprintln!("[NOTE] No crash or miscount observed in this run.");
    eprintln!("The vulnerability is still present: Rc<i32> was sent across \
               thread boundaries, which is undefined behavior.");
    eprintln!("Run with: RUSTFLAGS='-Z sanitizer=thread' for better detection, \
               or re-run -- the race is timing-dependent.");
}
