//! Ownership and isolation tests in a process with the profiling allocator installed.
use ryo_profiler::heap::{Heap, HeapAllocator, start};

/// Only this integration test binary uses the wrapper.
#[global_allocator]
static ALLOCATOR: HeapAllocator<std::alloc::System> = HeapAllocator::system();

use serde_json::{Value, json};
use std::{hint::black_box, sync::Arc, thread};

/// Convert the sealed snapshot to the shape consumed by runner reports.
fn finish(heap: &Heap) -> Result<Value, String> {
    serde_json::to_value(heap.snapshot()?).map_err(|error| error.to_string())
}

// A process has one global allocator and one profiling pass at a time.
#[test]
fn allocation_ownership_and_pass_isolation() -> Result<(), String> {
    let prior = black_box(vec![1_u8; 321]);
    let first = start()?;
    assert_eq!(start().unwrap_err(), "heap pass already active");
    let retained;
    let sent;
    {
        let _outer = first.enter("caller");
        assert!(first.snapshot().is_err());
        assert_eq!(start().unwrap_err(), "heap pass already active");
        drop(prior);
        sent = black_box(vec![1_u8; 301]);
        {
            let _child = first.enter("child");
            let mut buffer = black_box(vec![2_u8; 1000]);
            buffer.reserve_exact(1000);
            let _pause = first.pause();
            drop(black_box(vec![0_u8; 7000]));
            drop(buffer);
        }
        retained = black_box(vec![3_u8; 51]);
    }
    let sink = first.clone();
    thread::spawn(move || {
        let _point = sink.enter("sink");
        drop(sent);
    })
    .join()
    .unwrap();
    let first_rows = finish(&first)?;
    assert_eq!(
        first_rows["caller"],
        json!({
            "allocations": 2_usize, "allocated_bytes": 352_usize, "peak_bytes": 352_usize,
            "retained_bytes": 51_usize, "cross_thread_frees": 1_usize,
        })
    );
    assert_eq!(
        first_rows["child"],
        json!({
            "allocations": 2_usize, "allocated_bytes": 3000_usize, "peak_bytes": 3000_usize,
            "retained_bytes": 0_usize, "cross_thread_frees": 0_usize,
        })
    );
    assert_eq!(first_rows["sink"]["allocations"], 0_usize);
    assert!(first.snapshot().is_err());

    let second = start()?;
    {
        let _scope = second.enter("caller");
        drop(retained);
        let _nested = second.enter("caller");
        drop(black_box(vec![0_u8; 11]));
    }
    drop(first);
    assert_eq!(start().unwrap_err(), "heap pass already active");
    let second_rows = finish(&second)?;
    assert_eq!(second_rows["caller"]["allocated_bytes"], 11_usize);
    assert_eq!(second_rows["caller"]["retained_bytes"], 0_usize);

    let parallel = start()?;
    let barrier = Arc::new(std::sync::Barrier::new(4));
    thread::scope(|scope| {
        for _ in 0..4_usize {
            let worker = parallel.clone();
            let ready = Arc::clone(&barrier);
            let _worker = scope.spawn(move || {
                let data = {
                    let _point = worker.enter("shared");
                    black_box(vec![0_u8; 128])
                };
                let _arrival = ready.wait();
                drop(data);
            });
        }
    });
    let parallel_rows = finish(&parallel)?;
    assert_eq!(
        parallel_rows["shared"],
        json!({
            "allocations": 4_usize, "allocated_bytes": 512_usize, "peak_bytes": 512_usize,
            "retained_bytes": 0_usize, "cross_thread_frees": 0_usize,
        })
    );

    let deep = start()?;
    let mut guards = Vec::with_capacity(128_usize);
    for _ in 0..128_usize {
        guards.push(deep.enter("reentrant"));
    }
    while guards.pop().is_some() {}
    assert_eq!(finish(&deep)?["reentrant"]["allocations"], 0_usize);

    let bad = start()?;
    let outer = bad.enter("outer");
    let inner = bad.enter("inner");
    drop(outer);
    drop(inner);
    assert!(bad.snapshot().is_err());
    let next = start()?;
    drop(next.enter("ok"));
    assert_eq!(finish(&next)?["ok"]["allocations"], 0_usize);
    Ok(())
}
