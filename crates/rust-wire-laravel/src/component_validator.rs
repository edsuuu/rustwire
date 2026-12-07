use laravel::validation::{Validate, ValidationError};
use rust_wire::{ComponentContext, ComponentError, Errors, Result};

/// Runs `#[derive(Validate)]` on a component.
pub struct ComponentValidator;

impl ComponentValidator {
    /// Fills the errors and stops the action if there is any.
    pub async fn validate_component<ComponentType: Validate + Sync>(
        context: &mut ComponentContext,
        component: &ComponentType,
    ) -> Result {
        let errors = Self::collect_errors(component).await?;
        context.set_errors(errors.clone());
        Self::stop_if_invalid(errors)
    }

    /// [`Self::validate_component`] for a single field (and `field.*`).
    pub async fn validate_field<ComponentType: Validate + Sync>(
        context: &mut ComponentContext,
        component: &ComponentType,
        field: &str,
    ) -> Result {
        let nested = format!("{field}.");
        let belongs_to_field = |key: &String| key == field || key.starts_with(&nested);
        let mut errors = Self::collect_errors(component).await?;
        errors.retain(|key, _| belongs_to_field(key));
        let mut current = context.get_errors().clone();
        current.retain(|key, _| !belongs_to_field(key));
        current.extend(errors.clone());
        context.set_errors(current);
        Self::stop_if_invalid(errors)
    }

    async fn collect_errors<ComponentType: Validate + Sync>(component: &ComponentType) -> Result<Errors> {
        match component.validate().await {
            Ok(()) => Ok(Errors::new()),
            Err(ValidationError::Invalid(invalid)) => {
                Ok(invalid.errors().iter().map(|(field, messages)| (field.clone(), messages.clone())).collect())
            }
            Err(ValidationError::Failed(error)) => Err(error.into()),
        }
    }

    fn stop_if_invalid(errors: Errors) -> Result {
        if errors.is_empty() {
            return Ok(());
        }
        Err(ComponentError::ValidationFailed { errors }.into())
    }
}
