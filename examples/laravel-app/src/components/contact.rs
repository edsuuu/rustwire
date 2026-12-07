use laravel::validation::Validate;
use rust_wire::{Component, ComponentContext, Result};
use rust_wire_laravel::ComponentValidator;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Validate, Component)]
#[rw(title = "Contact")]
pub struct Contact {
    #[validate(required, min_length(3))]
    pub name: String,
    #[validate(required, email)]
    pub email: String,
    #[validate(required, max_length(500))]
    pub message: String,
    pub sent: bool,
}

#[rust_wire::actions]
impl Contact {
    pub async fn updated_email(&mut self, context: &mut ComponentContext) -> Result {
        ComponentValidator::validate_field(context, &*self, "email").await
    }

    pub async fn send(&mut self, context: &mut ComponentContext) -> Result {
        self.sent = false;
        ComponentValidator::validate_component(context, &*self).await?;
        *self = Self { sent: true, ..Self::default() };
        Ok(())
    }
}
