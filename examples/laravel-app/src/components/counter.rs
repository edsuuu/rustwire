use rust_wire::Component;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(title = "Counter")]
pub struct Counter {
    #[url]
    pub count: i64,
}

#[rust_wire::actions]
impl Counter {
    pub fn increment(&mut self) {
        self.count = self.count.saturating_add(1);
    }

    pub fn decrement(&mut self) {
        self.count = self.count.saturating_sub(1);
    }
}
