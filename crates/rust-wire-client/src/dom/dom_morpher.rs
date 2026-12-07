use super::ElementFinder;
use std::collections::HashMap;
use wasm_bindgen::JsCast;
use web_sys::{Element, Node};

/// Makes the live DOM look like freshly rendered HTML while keeping the nodes that still apply.
pub struct DomMorpher {
    /// The live nested components, so a stub can be filled wherever the new HTML puts it.
    live_components: HashMap<String, Element>,
}

impl DomMorpher {
    /// Morphs the component root `old_root` into `html`; returns the root (a new node only if the tag
    /// changed).
    pub fn morph_component_root(old_root: &Element, html: &str) -> Option<Element> {
        let document = old_root.owner_document()?;
        let template = document.create_element("template").ok()?.dyn_into::<web_sys::HtmlTemplateElement>().ok()?;
        template.set_inner_html(html);
        let new_root = template.content().first_element_child()?;
        let live_components = ElementFinder::find_component_root_elements(old_root)
            .into_iter()
            .filter_map(|element| Some((element.get_attribute("rw:id")?, element)))
            .collect();
        Self { live_components }.morph_node(old_root, &new_root).dyn_into().ok()
    }

    // `rw:id` wins over `rw:key`: a stub carries only the former.
    fn read_node_key(node: &Node) -> Option<String> {
        let element = node.dyn_ref::<Element>()?;
        element.get_attribute("rw:id").or_else(|| element.get_attribute("rw:key").map(|key| format!("key:{key}")))
    }

    fn is_same_kind(first: &Node, second: &Node) -> bool {
        first.node_type() == second.node_type() && first.node_name() == second.node_name()
    }

    /// Puts an imported copy of `new_node` before `cursor`, with stubs swapped for the live components.
    fn insert_node_copy(&self, parent: &Node, new_node: &Node, cursor: &mut Option<Node>) {
        let Some(document) = parent.owner_document() else { return };
        let Ok(copy) = document.import_node_with_deep(new_node, true) else { return };
        if parent.insert_before(&copy, cursor.as_ref()).is_err() {
            return;
        }
        let Some(element) = copy.dyn_ref::<Element>() else { return };
        for stub in ElementFinder::find_matching_elements(element, "[rw\\:stub]") {
            if let Some(child) = stub.get_attribute("rw:id").and_then(|id| self.live_components.get(&id)) {
                if cursor.as_ref() == Some(child.as_ref()) {
                    *cursor = child.next_sibling();
                }
                let _ = stub.replace_with_with_node_1(child);
            }
        }
    }

    fn morph_node(&self, old_node: &Node, new_node: &Node) -> Node {
        let new_element = new_node.dyn_ref::<Element>();
        if new_element.is_some_and(|element| element.has_attribute("rw:stub")) || old_node.is_equal_node(Some(new_node))
        {
            return old_node.clone();
        }
        if !Self::is_same_kind(old_node, new_node) {
            // Only a component root whose tag changed gets here.
            let Some(parent) = old_node.parent_node() else { return old_node.clone() };
            let mut cursor = Some(old_node.clone());
            self.insert_node_copy(&parent, new_node, &mut cursor);
            let copy = old_node.previous_sibling();
            let _ = parent.remove_child(old_node);
            return copy.unwrap_or_else(|| old_node.clone());
        }
        let (Some(old_element), Some(new_element)) = (old_node.dyn_ref::<Element>(), new_element) else {
            old_node.set_node_value(new_node.node_value().as_deref());
            return old_node.clone();
        };
        Self::copy_attributes(old_element, new_element);
        if !old_element.has_attribute("rw:ignore") {
            self.morph_children(old_node, new_node);
        }
        old_node.clone()
    }

    fn copy_attributes(old_element: &Element, new_element: &Element) {
        for name in old_element.get_attribute_names().iter().filter_map(|name| name.as_string()) {
            if !new_element.has_attribute(&name) {
                let _ = old_element.remove_attribute(&name);
            }
        }
        for name in new_element.get_attribute_names().iter().filter_map(|name| name.as_string()) {
            let value = new_element.get_attribute(&name).unwrap_or_default();
            if old_element.get_attribute(&name).as_deref() != Some(&value) {
                let _ = old_element.set_attribute(&name, &value);
            }
        }
    }

    fn morph_children(&self, old_parent: &Node, new_parent: &Node) {
        let mut keyed_children = HashMap::new();
        let mut node = old_parent.first_child();
        while let Some(child) = node {
            node = child.next_sibling();
            if let Some(key) = Self::read_node_key(&child) {
                keyed_children.insert(key, child);
            }
        }
        let mut cursor = old_parent.first_child();
        let mut next = new_parent.first_child();
        while let Some(new_child) = next {
            next = new_child.next_sibling();
            let key = Self::read_node_key(&new_child);
            if let Some(found) = key
                .as_ref()
                .and_then(|key| keyed_children.remove(key))
                .filter(|found| Self::is_same_kind(found, &new_child))
            {
                // ponytail: moving a focused keyed node can drop focus; use moveBefore when widely available
                if cursor.as_ref() == Some(&found) {
                    cursor = found.next_sibling();
                } else {
                    let _ = old_parent.insert_before(&found, cursor.as_ref());
                }
                self.morph_node(&found, &new_child);
                continue;
            }
            // An element may sit further on, behind something that is gone now (an error message).
            let mut found = cursor.clone().filter(|_| key.is_none());
            while let Some(candidate) = &found {
                if Self::read_node_key(candidate).is_none() && Self::is_same_kind(candidate, &new_child) {
                    break;
                }
                found = if new_child.node_type() == Node::ELEMENT_NODE { candidate.next_sibling() } else { None };
            }
            let Some(found) = found else {
                self.insert_node_copy(old_parent, &new_child, &mut cursor);
                continue;
            };
            // Push what was skipped behind the match rather than moving the match, which keeps focus.
            let after = found.next_sibling();
            while let Some(skipped) = cursor.take().filter(|current| *current != found) {
                cursor = skipped.next_sibling();
                let _ = old_parent.insert_before(&skipped, after.as_ref());
            }
            cursor = found.next_sibling();
            self.morph_node(&found, &new_child);
        }
        while let Some(rest) = cursor {
            cursor = rest.next_sibling();
            let _ = old_parent.remove_child(&rest);
        }
    }
}
