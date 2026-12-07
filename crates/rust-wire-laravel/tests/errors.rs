//! `?` inside actions, and where the errors end up.

use laravel::Application;
use laravel::routing::Router;
use laravel::testing::prelude::*;
use rust_wire::Component;
use rust_wire_laravel::{ComponentHandler, ComponentRoutes};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(inline = "<p>{{ self.number }}</p>")]
struct Failing {
    number: i64,
}

#[rust_wire::actions]
impl Failing {
    pub fn abort(&mut self) -> rust_wire::Result {
        let outcome: laravel::Result<()> = Err(laravel::abort_with(418, "teapot"));
        outcome?;
        Ok(())
    }

    pub fn parse(&mut self) -> rust_wire::Result {
        self.number = "secret".parse()?;
        Ok(())
    }
}

fn register_web_routes(route: &mut Router) {
    route.register_component_route("/failing", ComponentHandler::handle_component::<Failing>);
}

fn create_application() -> Application {
    Application::configure()
        .with_routing(|routing, _| {
            routing.web(register_web_routes);
        })
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        // With debug on the framework shows every message on purpose.
        .with_env("APP_DEBUG", "false")
        .create()
}

#[laravel::test(app = create_application)]
async fn framework_errors_keep_their_status_and_others_are_hidden(application: Application) {
    let page = application.get("/failing").await;
    page.assert_status(200);
    let html = page.text();
    let read_attribute = |name: &str| {
        let value = html.split_once(&format!("{name}=\"")).unwrap().1.split_once('"').unwrap().0;
        value.replace("&quot;", "\"").replace("&amp;", "&")
    };
    let (snapshot, token) = (read_attribute("rw:snapshot"), read_attribute("data-rw-csrf"));

    for (method, status) in [("abort", 418), ("parse", 500)] {
        let response = application
            .post("/failing")
            .with_cookies_from(&page)
            .header("X-RW", "1")
            .header("X-CSRF-TOKEN", &token)
            .json(json!({ "v": 1, "components": [{ "snapshot": snapshot, "calls": [{ "m": method }] }] }))
            .await;
        response.assert_status(status);
        assert!(status != 500 || !response.text().contains("invalid digit"), "{}", response.text());
    }
}
