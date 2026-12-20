type Read<T> = core::result::Result<T, ()>;

#[derive(Default)]
pub struct PlanNodeId(pub u32);

pub fn discard(read: Read<u32>) {
    let _ = read.ok();
    let _ = read.unwrap_or(9);
    let _ = read.unwrap_or_else(|_| 8);
    let _ = read.unwrap_or_default();
    let _ = Result::ok(read);
    let _ = Read::unwrap_or(read, 0);
    let _ = (&read).unwrap_or_default();
}

pub fn narrow(raw: u64, id: Read<PlanNodeId>) {
    let _ = PlanNodeId(u32::try_from(raw).unwrap_or(u32::MAX));
    let _ = PlanNodeId(TryFrom::try_from(raw).unwrap_or_default());
    let _ = id.unwrap_or_default();
    let _ = raw.try_into().unwrap_or(0u16);
}

pub fn additional(raw: usize, value: Read<u32>, lock: &std::sync::Mutex<u32>) {
    let _ = PlanNodeId(u32::try_from(raw).unwrap_or(u32::MAX));
    let _ = value.map(PlanNodeId).unwrap_or_else(|_| PlanNodeId(0));
    let _ = lock.lock().map(|guard| *guard).unwrap_or(0);
    let _ = value.ok().unwrap_or_default();
    let _ = value.unwrap_or_else(|_| 1u32.saturating_add(2));
}

pub fn indirect(value: Read<u32>) {
    let discard = Read::ok;
    let _ = discard(value);
}

pub fn higher_order(values: Vec<Read<u32>>) {
    let _f: fn(Read<u32>) -> Option<u32> = Result::ok;
    let _ = values.iter().copied().filter_map(Result::ok).count();
    let _ = values.into_iter().map(Result::unwrap_or_default).sum::<u32>();
    let _fallback: fn(Read<u32>, u32) -> u32 = Read::unwrap_or;
    let _recover: fn(Read<u32>, fn(()) -> u32) -> u32 = Result::unwrap_or_else;
}

#[cfg(not(test))]
pub fn production(value: Read<u32>) -> Option<u32> {
    value.ok()
}
