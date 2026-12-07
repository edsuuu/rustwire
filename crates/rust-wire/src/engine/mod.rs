//! The lifecycle of a page GET and of an update.

mod component_mounter;
mod page_renderer;
mod update_processor;

pub(crate) use component_mounter::ComponentMounter;
pub use page_renderer::PageRenderer;
pub(crate) use update_processor::ActionCall;
pub use update_processor::{ComponentUpdate, UpdateProcessor, UpdatedComponent};
