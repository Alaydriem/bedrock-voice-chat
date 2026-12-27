use std::sync::atomic::{AtomicU8, Ordering};

// The usage switch: on, off, or not chosen yet. Nothing is enabled until it is on.
pub struct Telemetry {
    state: AtomicU8,
}

impl Telemetry {
    const NOT_CHOSEN: u8 = 0;
    const OFF: u8 = 1;
    const ON: u8 = 2;

    pub fn new(state: bool) -> Self {
        Self::from_choice(Some(state))
    }

    // `None` is a store with no value: the choice has not been made.
    pub fn from_choice(choice: Option<bool>) -> Self {
        Self {
            state: AtomicU8::new(choice.map_or(Self::NOT_CHOSEN, Self::encode)),
        }
    }

    pub fn set(&self, state: bool) {
        self.state.store(Self::encode(state), Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.state.load(Ordering::Relaxed) == Self::ON
    }

    pub fn is_chosen(&self) -> bool {
        self.state.load(Ordering::Relaxed) != Self::NOT_CHOSEN
    }

    fn encode(state: bool) -> u8 {
        if state { Self::ON } else { Self::OFF }
    }
}
