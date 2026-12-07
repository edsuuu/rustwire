use rust_wire::{Component, ComponentContext};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(title = "Admin", layout = crate::render_layout)]
pub struct Admin {}

#[rust_wire::actions]
impl Admin {
    pub fn publish(&mut self, context: &mut ComponentContext) {
        context.redirect("/");
    }
}
