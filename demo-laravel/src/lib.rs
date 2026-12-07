//! Counter and contact form on laravel-rust.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::routing::Router;
use laravel::validation::Validate;
use rust_wire::laravel::{Routes, page, validate, validate_only};
use rust_wire::{Component, Ctx, Result};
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
    pub async fn updated_email(&mut self, cx: &mut Ctx) -> Result {
        validate_only(cx, &*self, "email").await
    }

    pub async fn send(&mut self, cx: &mut Ctx) -> Result {
        self.sent = false;
        validate(cx, &*self).await?;
        *self = Self { sent: true, ..Self::default() };
        Ok(())
    }
}

fn web(route: &mut Router) {
    route.rw("/counter", page::<Counter>);
    route.rw("/contact", page::<Contact>);
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(rust_wire::laravel::Provider);
        })
        .with_routing(|routing, _| {
            routing.web(web);
        })
}
