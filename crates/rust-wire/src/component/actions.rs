use std::future::Future;

use crate::{ActionArguments, ComponentContext, Result};

/// The behaviour of a component. Implemented by `#[rust_wire::actions]`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no `#[rust_wire::actions]` impl block",
    note = "add `#[rust_wire::actions] impl {Self} {{}}` next to the component"
)]
pub trait Actions: Sized + Send {
    /// `(event, method)` of each `#[on("event")]`.
    const LISTENERS: &'static [(&'static str, &'static str)] = &[];

    /// Runs the component's `mount`.
    fn mount_component(
        &mut self,
        context: &mut ComponentContext,
        arguments: ActionArguments,
    ) -> impl Future<Output = Result> + Send {
        let _ = (context, arguments);
        async { Ok(()) }
    }

    /// Runs the `updated` hooks for `path`.
    fn run_updated_hooks(&mut self, context: &mut ComponentContext, path: &str) -> impl Future<Output = Result> + Send {
        let _ = (context, path);
        async { Ok(()) }
    }

    /// Calls an action. `false` means it does not exist.
    fn call_action(
        &mut self,
        context: &mut ComponentContext,
        method: &str,
        arguments: ActionArguments,
    ) -> impl Future<Output = Result<bool>> + Send {
        let _ = (context, method, arguments);
        async { Ok(false) }
    }
}
