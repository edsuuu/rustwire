use rust_wire::{Component, ComponentContext};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(title = "Contact", layout = crate::render_layout)]
pub struct Contact {
    name: String,
    email: String,
    message: String,
    sent: bool,
}

#[rust_wire::actions]
impl Contact {
    pub fn updated_email(&mut self, context: &mut ComponentContext) {
        let mut errors = context.get_errors().clone();
        errors.remove("email");
        context.set_errors(errors);
        self.check_email(context);
    }

    pub fn send(&mut self, context: &mut ComponentContext) {
        self.sent = false;
        context.clear_errors();
        if self.name.trim().is_empty() {
            context.add_error("name", "The name is required.");
        }
        self.check_email(context);
        if self.message.trim().is_empty() {
            context.add_error("message", "The message is required.");
        }
        if !context.has_errors() {
            *self = Self { sent: true, ..Self::default() };
        }
    }

    fn check_email(&self, context: &mut ComponentContext) {
        if !self.email.contains('@') {
            context.add_error("email", "A valid email is required.");
        }
    }
}
