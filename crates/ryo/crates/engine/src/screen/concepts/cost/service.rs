//! Fixed-price witness ordering service.

use super::interface::Price;
use super::types::default_family_cost;
use crate::screen::concepts::compile::types::WitnessProgram;
use crate::screen::constants::SCREEN_PRICE;
use instrumentation::Instruments;

/// Default [`Price`] service applying build 139's fixed cost per witness family.
#[derive(Clone, Debug)]
pub struct PriceService<I> {
    /// Measuring adapter injected at composition time.
    instruments: I,
}

impl<I> PriceService<I>
where
    I: Instruments,
{
    /// Builds the fixed-price cost-ordering service with its measuring kit.
    #[must_use = "Constructing PriceService has no effect unless handed to ScreenService or Price::arrange is called."]
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> Price for PriceService<I>
where
    I: Instruments,
{
    fn arrange(&self, program: &mut WitnessProgram) {
        let start = self.instruments.enter(SCREEN_PRICE);
        program.arrange_by(default_family_cost);
        self.instruments.leave(start, &[]);
    }
}
