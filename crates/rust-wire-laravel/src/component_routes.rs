use laravel::http::Method;
use laravel::routing::{Handler, Route, Router};

/// Component routes:
/// `route.register_component_route(uri, ComponentHandler::handle_component::<C>)`.
pub trait ComponentRoutes {
    /// Registers GET and POST.
    fn register_component_route<HandlerType, Arguments>(&mut self, uri: &str, handler: HandlerType) -> &mut Route
    where
        HandlerType: Handler<Arguments>,
        Arguments: 'static;
}

impl ComponentRoutes for Router {
    #[track_caller]
    fn register_component_route<HandlerType, Arguments>(&mut self, uri: &str, handler: HandlerType) -> &mut Route
    where
        HandlerType: Handler<Arguments>,
        Arguments: 'static,
    {
        self.on(&[Method::GET, Method::POST], uri, handler)
    }
}
