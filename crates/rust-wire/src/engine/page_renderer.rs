use std::ops::ControlFlow;
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::engine::ComponentMounter;
use crate::view::HtmlDocument;
use crate::{Component, Result, WireRequest, WireResponse};

/// The page's GET.
pub struct PageRenderer;

impl PageRenderer {
    /// Mounts the component and returns the document.
    pub async fn render_page<ComponentType: Component>(
        request: WireRequest,
        parameters: Map<String, Value>,
    ) -> Result<WireResponse> {
        let request = Arc::new(request);
        let mounted = match ComponentMounter::mount_component::<ComponentType>(&request, parameters, 0).await? {
            ControlFlow::Continue(mounted) => mounted,
            ControlFlow::Break(url) => return Ok(WireResponse::Redirect(url)),
        };
        Ok(match mounted.redirect {
            Some(url) => WireResponse::Redirect(url),
            None => {
                let document = ComponentType::wrap_in_layout(ComponentType::TITLE, &mounted.html);
                WireResponse::Html(HtmlDocument::inject_client_assets(document, &request))
            }
        })
    }
}
