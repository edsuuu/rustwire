use super::Browser;
use wasm_bindgen::JsCast;
use web_sys::Element;

const COMPONENT_ROOT_SELECTOR: &str = "[rw\\:id]";

/// Searches for elements, respecting component boundaries.
pub struct ElementFinder;

impl ElementFinder {
    /// `element` itself and its descendants matching `selector`.
    pub fn find_matching_elements(element: &Element, selector: &str) -> Vec<Element> {
        let mut found = Vec::new();
        if element.matches(selector).unwrap_or(false) {
            found.push(element.clone());
        }
        if let Ok(list) = element.query_selector_all(selector) {
            found.extend((0..list.length()).filter_map(|index| list.get(index)?.dyn_into().ok()));
        }
        found
    }

    pub fn find_elements_in_page(selector: &str) -> Vec<Element> {
        Browser::find_document()
            .document_element()
            .map(|page| Self::find_matching_elements(&page, selector))
            .unwrap_or_default()
    }

    /// Like `find_matching_elements`, without what belongs to nested components.
    pub fn find_owned_elements(root: &Element, selector: &str) -> Vec<Element> {
        let is_owned = |element: &Element| Self::find_component_root_element(element).as_ref() == Some(root);
        Self::find_matching_elements(root, selector).into_iter().filter(is_owned).collect()
    }

    /// The root of the closest component around `element`, itself included.
    pub fn find_component_root_element(element: &Element) -> Option<Element> {
        element.closest(COMPONENT_ROOT_SELECTOR).ok().flatten()
    }

    /// `root` itself and the roots of the components nested in it.
    pub fn find_component_root_elements(root: &Element) -> Vec<Element> {
        Self::find_matching_elements(root, COMPONENT_ROOT_SELECTOR)
    }
}
