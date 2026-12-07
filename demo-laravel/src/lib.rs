//! Counter and contact form on laravel-rust.
// Written by hand until the macros exist; they generate exactly these impls.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::routing::Router;
use laravel::validation::Validate;
use rust_wire::engine::update_boxed;
use rust_wire::laravel::{Routes, page, validate, validate_only};
use rust_wire::{Actions, Args, Component, Ctx, Render, Result, UpdateFn, escape};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct Counter {
    pub count: i64,
}

impl Actions for Counter {
    async fn call(&mut self, _cx: &mut Ctx, method: &str, _args: Args) -> Result<bool> {
        match method {
            "increment" => self.count = self.count.saturating_add(1),
            "decrement" => self.count = self.count.saturating_sub(1),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl Component for Counter {
    const NAME: &'static str = "counter";
    const TITLE: &'static str = "Counter";
    const URL: &'static [(&'static str, &'static str)] = &[("count", "count")];

    async fn render(&self, _cx: &mut Render, out: &mut String) -> Result {
        out.push_str(&format!(
            "<div><output>{}</output> <button rw:click=\"decrement\">-</button> \
             <button rw:click=\"increment\">+</button></div>",
            self.count
        ));
        Ok(())
    }

    fn find(name: &str, depth: u8) -> Option<UpdateFn> {
        (depth > 0 && name == Self::NAME).then_some(update_boxed::<Self> as UpdateFn)
    }
}

#[derive(Default, Serialize, Deserialize, Validate)]
pub struct Contact {
    #[validate(required, min_length(3))]
    pub name: String,
    #[validate(required, email)]
    pub email: String,
    #[validate(required, max_length(500))]
    pub message: String,
    pub sent: bool,
}

impl Actions for Contact {
    async fn updated(&mut self, cx: &mut Ctx, path: &str) -> Result {
        if path == "email" {
            validate_only(cx, &*self, "email").await?;
        }
        Ok(())
    }

    async fn call(&mut self, cx: &mut Ctx, method: &str, _args: Args) -> Result<bool> {
        if method != "send" {
            return Ok(false);
        }
        self.sent = false;
        validate(cx, &*self).await?;
        *self = Self { sent: true, ..Self::default() };
        Ok(true)
    }
}

impl Component for Contact {
    const NAME: &'static str = "contact";
    const TITLE: &'static str = "Contact";

    async fn render(&self, cx: &mut Render, out: &mut String) -> Result {
        out.push_str("<form rw:submit=\"send\" novalidate>");
        if self.sent {
            out.push_str("<p role=\"status\">Message sent.</p>");
        }
        for (field, label, model) in
            [("name", "Name", "rw:model"), ("email", "Email", "rw:model.blur"), ("message", "Message", "rw:model")]
        {
            out.push_str(&format!("<label>{label} <input {model}=\"{field}\"></label>"));
            if let Some(message) = cx.error(field) {
                out.push_str(&format!("<p class=\"error\">{}</p>", escape(message)));
            }
        }
        out.push_str("<button type=\"submit\" rw:loading.attr=\"disabled\">Send</button>");
        out.push_str("<span rw:loading>Sending...</span></form>");
        Ok(())
    }

    fn find(name: &str, depth: u8) -> Option<UpdateFn> {
        (depth > 0 && name == Self::NAME).then_some(update_boxed::<Self> as UpdateFn)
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
