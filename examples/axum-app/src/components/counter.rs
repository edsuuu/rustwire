use rust_wire::Component;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(title = "Counter", layout = crate::render_layout)]
pub struct Counter {
    #[url]
    count: i64,
    #[locked]
    step: i64,
    label: String,
}

#[rust_wire::actions]
impl Counter {
    pub fn mount(&mut self, step: Option<i64>) {
        self.step = step.unwrap_or(1);
    }

    pub fn increment(&mut self) {
        self.add(self.step);
    }

    pub fn add(&mut self, by: i64) {
        self.count = self.count.saturating_add(by);
    }

    pub fn updated_label(&mut self) {
        self.label = self.label.chars().take(40).collect();
    }

    fn calculate_doubled(&self) -> i64 {
        self.count.saturating_mul(2)
    }
}
