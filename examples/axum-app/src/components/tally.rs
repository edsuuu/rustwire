use rust_wire::Component;
use serde::{Deserialize, Serialize};

/// Nested twice on the home page. No `#[url]`: both would read the same query key.
#[derive(Default, Serialize, Deserialize, Component)]
pub struct Tally {
    #[locked]
    name: String,
    count: i64,
}

#[rust_wire::actions]
impl Tally {
    pub fn increment(&mut self) {
        self.count = self.count.saturating_add(1);
    }
}
