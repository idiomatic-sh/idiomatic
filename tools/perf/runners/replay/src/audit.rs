//! Challenge the verifier independently of decoding, digest checks and recorded timings.
use crate::{Capture, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError};

/// Produce a wrong answer after decoding, without changing the prepared inputs.
/// The owner parameter allows a local replay to challenge a third-party answer type.
/// Implement this once per answer format. A successful edit alone is never proof.
pub trait Counterexample<Owner: ?Sized> {
    /// Change an observable value, preserving the shape and cardinality where possible.
    ///
    /// # Errors
    ///
    /// Return an error without changing the answer when no supported edit exists.
    fn change(&mut self) -> Result<(), ReplayError>;

    /// A spurious item to insert when a container has no editable elements.
    /// Scalar types with no meaningful sentinel can leave this unsupported.
    #[must_use = "insert this item as a negative example when no existing cell can be altered"]
    fn extra_item() -> Option<Self>
    where
        Self: Sized,
    {
        None
    }
}

/// Flip one low bit to preserve the width of an integer answer.
macro_rules! number {
    ($($ty:ty),+) => {$(
        impl<Owner: ?Sized> Counterexample<Owner> for $ty {
            fn change(&mut self) -> Result<(), ReplayError> {
                *self ^= <$ty>::from(1_u8);
                Ok(())
            }
        }
    )+};
}
number!(u8, u16, u32, u64, usize, i32, i64);

impl<Owner: ?Sized> Counterexample<Owner> for bool {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = !*self;
        Ok(())
    }
}
impl<Owner: ?Sized> Counterexample<Owner> for String {
    fn change(&mut self) -> Result<(), ReplayError> {
        let last = self
            .pop()
            .map(|character| if character == 'x' { 'y' } else { 'x' });
        self.push(last.unwrap_or('x'));
        Ok(())
    }
}

impl<Owner: ?Sized, T> Counterexample<Owner> for Vec<T>
where
    T: Counterexample<Owner>,
{
    fn change(&mut self) -> Result<(), ReplayError> {
        for item in self.iter_mut() {
            if item.change().is_ok() {
                return Ok(());
            }
        }
        self.push(
            T::extra_item().ok_or_else(|| ReplayError::new("no editable reference element"))?,
        );
        Ok(())
    }

    fn extra_item() -> Option<Self> {
        Some(Self::new())
    }
}
impl<Owner: ?Sized, T, const N: usize> Counterexample<Owner> for [T; N]
where
    T: Counterexample<Owner>,
{
    fn change(&mut self) -> Result<(), ReplayError> {
        self.first_mut()
            .ok_or_else(|| ReplayError::new("empty reference array"))?
            .change()
    }
}
impl<Owner: ?Sized, T> Counterexample<Owner> for Option<T>
where
    T: Counterexample<Owner> + Default,
{
    fn change(&mut self) -> Result<(), ReplayError> {
        if let Some(value) = self {
            value.change()
        } else {
            *self = Some(T::default());
            Ok(())
        }
    }
}
impl<Owner: ?Sized, K, T> Counterexample<Owner> for std::collections::BTreeMap<K, T>
where
    T: Counterexample<Owner>,
{
    fn change(&mut self) -> Result<(), ReplayError> {
        self.values_mut()
            .next()
            .ok_or_else(|| ReplayError::new("empty reference map"))?
            .change()
    }
}
/// Alter the first observation of a compound answer.
macro_rules! product {
    ($($ty:ident),+) => {
        impl<Owner: ?Sized,T,$($ty),+> Counterexample<Owner> for (T,$($ty),+) where T: Counterexample<Owner> {
            fn change(&mut self) -> Result<(), ReplayError> { self.0.change() }
        }
    };
}
product!(B);
product!(B, C);
product!(B, C, D);

#[cfg(test)]
impl<Owner: ?Sized> Counterexample<Owner> for () {
    fn change(&mut self) -> Result<(), ReplayError> {
        Err(ReplayError::new("unit has no counterexample"))
    }
}

/// Restore clean inputs independently. Only the verifier receives the edited value.
pub(crate) fn challenge<C, Input>(
    capture: &Capture,
    baseline: &C::Expected,
    bind: &impl Fn(RecordingKit) -> Input,
) -> Result<String, ReplayError>
where
    C: ReplayCase<RecordingKit, Input>,
{
    let kit = RecordingKit::for_replay();
    let Preparation {
        mut prepared,
        mut expected,
    } = C::prepare(capture, bind(kit.clone()))?;
    if &expected != baseline {
        return Err(ReplayError::new(
            "prepared reference differs from the verified baseline",
        ));
    }
    kit.begin_sample();
    let output = C::run(&mut prepared);
    kit.observations()?.checks(capture, C::OPERATION).finish()?;
    expected.change()?;
    if &expected == baseline {
        return Err(ReplayError::new(
            "counterexample left the verified answer unchanged",
        ));
    }
    let mut checks = OracleChecks::default();
    C::verify(&expected, output, &mut checks);
    let contract = capture
        .reference()
        .expected_outputs
        .get(<&str>::from(C::OPERATION))
        .ok_or_else(|| ReplayError::new("no reference contract"))?;
    let rejected = checks.rejected_outputs(contract)?;
    if rejected.is_empty() {
        return Err(ReplayError::new("verifier accepted the wrong answer"));
    }
    Ok(format!("rejected={}", rejected.join(",")))
}
