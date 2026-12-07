use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::routing::Router;
use rust_wire_laravel::{ComponentHandler, ComponentRoutes, Provider};

use crate::components::{Contact, Counter};

pub struct DemoApplication;

impl DemoApplication {
    pub fn configure() -> ApplicationBuilder {
        Application::configure()
            .with_providers(|providers| {
                providers.add(Provider);
            })
            .with_routing(|routing, _| {
                routing.web(Self::register_web_routes);
            })
    }

    fn register_web_routes(route: &mut Router) {
        route.register_component_route("/counter", ComponentHandler::handle_component::<Counter>);
        route.register_component_route("/contact", ComponentHandler::handle_component::<Contact>);
    }
}
