use rust_wire::{Component, ComponentContext};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
pub struct TodoForm {
    title: String,
}

#[rust_wire::actions]
impl TodoForm {
    pub fn save(&mut self, context: &mut ComponentContext) {
        context.clear_errors();
        let title = std::mem::take(&mut self.title);
        if title.trim().is_empty() {
            context.add_error("title", "Write something first.");
            return;
        }
        context.dispatch("todo-added", (title.trim(),));
    }
}
