//! Benchmark composition. Distribute whole documents and share only the
//! immutable program. Each input transaction lives entirely on one worker.
use crossbeam_channel::{Receiver, bounded};
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::thread;

/// Manifest access is local to the sole reader or distributed by path.
pub enum Paths<I, P> {
    Manifest(I),
    Assigned(Receiver<P>),
}

impl<P, I: Iterator<Item = io::Result<P>>> Iterator for Paths<I, P> {
    type Item = io::Result<P>;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Manifest(files) => files.next(),
            Self::Assigned(queue) => queue.recv().ok().map(Ok),
        }
    }
}

/// Each worker receives complete documents. A single worker reads the
/// manifest directly, so there is no producer thread competing for its CPU.
pub fn distribute<P: Send, I: Iterator<Item = io::Result<P>>>(
    workers: NonZeroUsize,
    mut paths: I,
    consume: impl Fn(Paths<I, P>) -> io::Result<()> + Sync,
) -> io::Result<()> {
    let count = paths
        .size_hint()
        .1
        .map_or(workers.get(), |n| n.min(workers.get()));
    if count <= 1 {
        return consume(Paths::Manifest(paths));
    }
    let (send, jobs) = bounded(count);
    thread::scope(|scope| {
        let mut threads = Vec::with_capacity(count);
        // Exactly one receive handle per worker. With all workers gone,
        // a blocked producer immediately observes disconnection.
        for queue in std::iter::repeat_n(jobs, count) {
            let run = &consume;
            threads.push(
                thread::Builder::new().spawn_scoped(scope, move || run(Paths::Assigned(queue)))?,
            );
        }
        let sent = paths.try_for_each(|path| {
            send.send(path?)
                .map_err(|_| io::Error::other("workers stopped"))
        });
        drop(send);
        for worker in threads {
            worker
                .join()
                .map_err(|_| io::Error::other("worker panicked"))??;
        }
        sent
    })
}

const BATCH: usize = 64 * 1024;

/// Lock only at a complete row boundary, including for rows larger than a batch.
pub struct Rows<'a, W> {
    target: &'a Mutex<W>,
    bytes: Vec<u8>,
}

impl<'a, W> Rows<'a, W> {
    pub fn new(target: &'a Mutex<W>) -> Self {
        Self {
            target,
            bytes: Vec::new(),
        }
    }
}

impl<W: Write> Write for Rows<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        if self.bytes.len() >= BATCH && bytes.ends_with(b"\n") {
            self.flush()?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.target
            .lock()
            .map_err(|_| io::Error::other("writer panicked"))?
            .write_all(&self.bytes)?;
        self.bytes.clear();
        self.bytes.shrink_to(BATCH);
        Ok(())
    }
}
