//! Integration test for GHSA-r88h-6987-g79f / RUSTSEC-2020-0142
//!
//! Demonstrates that Bucket2<T> unsoundly implements Send without T: Send,
//! allowing Rc<T> to cross thread boundaries and cause data races on
//! the non-atomic reference count.
//!
//! Run: cd syncpool && cargo test --test repro_send_race
//!
//! On vulnerable versions (< 0.1.6): compiles and the test detects corruption.
//! On patched versions (>= 0.1.6): fails to compile (Rc is not Send).

use syncpool::prelude::*;
use std::rc::Rc;

#[test]
fn bucket2_unsound_send_allows_rc_data_race() {
    let rc = Rc::new(42_i32);
    let n_threads: usize = 4;
    let n_iter: usize = 200_000;

    let mut pools: Vec<SyncPool<Rc<i32>>> = Vec::new();
    for _ in 0..n_threads {
        let mut pool: SyncPool<Rc<i32>> = SyncPool::new();
        let _dummy = pool.get();
        pool.put(Box::new(Rc::clone(&rc)));
        pools.push(pool);
    }

    let mut handles = vec![];
    for pool in pools.into_iter() {
        let h = std::thread::spawn(move || {
            let mut pool = pool;
            let boxed_rc = pool.get();
            for _ in 0..n_iter {
                let _c = Rc::clone(boxed_rc.as_ref());
            }
        });
        handles.push(h);
    }

    let mut any_panic = false;
    for h in handles {
        if h.join().is_err() {
            any_panic = true;
        }
    }

    let count = Rc::strong_count(&rc);

    // The vulnerability is confirmed if either:
    //  - a thread panicked/crashed (data race corruption), or
    //  - the reference count is wrong (should be 1, all clones dropped)
    assert!(
        any_panic || count != 1,
        "GHSA-r88h-6987-g79f: Rc<i32> was sent across threads via unsound \
         Send impl. Expected data race corruption (strong_count != 1 or crash). \
         Got strong_count={}. Re-run: the race is timing-dependent.",
        count,
    );
}
