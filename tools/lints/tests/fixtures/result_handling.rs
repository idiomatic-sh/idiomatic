pub struct Result(pub u32);

pub struct Inspector;

impl Inspector {
    pub fn ok(input: std::result::Result<u32, ()>) -> bool {
        input.is_ok()
    }
}

impl Result {
    pub fn ok(self) -> u32 {
        self.0
    }
    pub fn unwrap_or(self, _: u32) -> u32 {
        self.0
    }
}

pub fn read(
    raw: u64,
    optional: Option<u32>,
) -> std::result::Result<u32, std::num::TryFromIntError> {
    let value = u32::try_from(raw)?;
    let _ = Inspector::ok(Ok(value));
    let _ = Result(value).ok();
    let _ = Result(value).unwrap_or(5);
    let _ = optional.unwrap_or_else(|| value);
    let _ = Option::unwrap_or_default(optional);
    Ok(optional
        .unwrap_or(value)
        .saturating_add(optional.unwrap_or_default()))
}

pub fn telemetry(total: u32, bytes: u64) -> u32 {
    match u32::try_from(bytes) {
        Ok(added) => total.saturating_add(added),
        Err(_) => u32::MAX,
    }
}

#[cfg(test)]
mod tests {
    pub fn helper(input: std::result::Result<u32, ()>) -> u32 {
        input.unwrap_or_default()
    }
}

#[test]
fn test_only() {
    assert_eq!(tests::helper(Err(())), 0);
    assert_eq!(Err::<u32, _>(()).ok(), None);
}

pub fn widened(index: u32, size: usize) -> (usize, u64) {
    (
        usize::try_from(index).unwrap_or(0),
        u64::try_from(size).unwrap_or(u64::MAX),
    )
}

pub fn recover(lock: &std::sync::Mutex<u32>) -> u32 {
    *lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(any(test, feature = "fixtures"))]
pub fn fixture(value: std::result::Result<u32, ()>) -> u32 {
    value.unwrap_or(0)
}

#[cfg(target_pointer_width = "64")]
pub fn address(word: u64) -> usize {
    usize::try_from(word).unwrap_or(usize::MAX)
}

#[cfg(not(not(test)))]
pub fn nested(value: std::result::Result<u32, ()>) -> Option<u32> {
    value.ok()
}

pub fn recover_direct(lock: &std::sync::Mutex<u32>) -> u32 {
    *std::result::Result::unwrap_or_else(lock.lock(), std::sync::PoisonError::into_inner)
}
