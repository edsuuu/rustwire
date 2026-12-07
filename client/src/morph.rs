//! Makes the live DOM look like freshly rendered HTML while keeping the nodes that still apply.

use std::collections::HashMap;
use wasm_bindgen::JsCast;
use web_sys::{Element, Node};

/// Morphs the component root `old` into `html`; returns the root (a new node only if the tag changed).
pub fn morph_root(old: &Element, html: &str) -> Option<Element> {
    let document = old.owner_document()?;
    let template = document.create_element("template").ok()?.dyn_into::<web_sys::HtmlTemplateElement>().ok()?;
    template.set_inner_html(html);
    let new = template.content().first_element_child()?;
    // The live nested components, so a stub can be filled wherever the new HTML puts it.
    let live = crate::query(old, "[rw\\:id]").into_iter().filter_map(|e| Some((e.get_attribute("rw:id")?, e)));
    morph(old, &new, &live.collect()).dyn_into().ok()
}

type Live = HashMap<String, Element>;

// `rw:id` wins over `rw:key`: a stub carries only the former.
fn key(node: &Node) -> Option<String> {
    let element = node.dyn_ref::<Element>()?;
    element.get_attribute("rw:id").or_else(|| element.get_attribute("rw:key").map(|k| format!("key:{k}")))
}

fn same_kind(a: &Node, b: &Node) -> bool {
    a.node_type() == b.node_type() && a.node_name() == b.node_name()
}

/// An imported copy of `new`, put before `cursor`, with stubs swapped for the live components.
fn insert(parent: &Node, new: &Node, cursor: &mut Option<Node>, live: &Live) {
    let Some(document) = parent.owner_document() else { return };
    let Ok(copy) = document.import_node_with_deep(new, true) else { return };
    if parent.insert_before(&copy, cursor.as_ref()).is_err() {
        return;
    }
    let Some(element) = copy.dyn_ref::<Element>() else { return };
    for stub in crate::query(element, "[rw\\:stub]") {
        if let Some(child) = stub.get_attribute("rw:id").and_then(|id| live.get(&id)) {
            if cursor.as_ref() == Some(child.as_ref()) {
                *cursor = child.next_sibling();
            }
            let _ = stub.replace_with_with_node_1(child);
        }
    }
}

fn morph(old: &Node, new: &Node, live: &Live) -> Node {
    let element = new.dyn_ref::<Element>();
    if element.is_some_and(|n| n.has_attribute("rw:stub")) || old.is_equal_node(Some(new)) {
        return old.clone();
    }
    if !same_kind(old, new) {
        // Only a component root whose tag changed gets here.
        let Some(parent) = old.parent_node() else { return old.clone() };
        let mut cursor = Some(old.clone());
        insert(&parent, new, &mut cursor, live);
        let copy = old.previous_sibling();
        let _ = parent.remove_child(old);
        return copy.unwrap_or_else(|| old.clone());
    }
    let (Some(from), Some(to)) = (old.dyn_ref::<Element>(), element) else {
        old.set_node_value(new.node_value().as_deref());
        return old.clone();
    };
    for name in from.get_attribute_names().iter().filter_map(|n| n.as_string()) {
        if !to.has_attribute(&name) {
            let _ = from.remove_attribute(&name);
        }
    }
    for name in to.get_attribute_names().iter().filter_map(|n| n.as_string()) {
        let value = to.get_attribute(&name).unwrap_or_default();
        if from.get_attribute(&name).as_deref() != Some(&value) {
            let _ = from.set_attribute(&name, &value);
        }
    }
    if !from.has_attribute("rw:ignore") {
        children(old, new, live);
    }
    old.clone()
}

fn children(old: &Node, new: &Node, live: &Live) {
    let mut keyed = HashMap::new();
    let mut node = old.first_child();
    while let Some(child) = node {
        node = child.next_sibling();
        if let Some(k) = key(&child) {
            keyed.insert(k, child);
        }
    }
    let mut cursor = old.first_child();
    let mut next = new.first_child();
    while let Some(n) = next {
        next = n.next_sibling();
        let k = key(&n);
        if let Some(found) = k.as_ref().and_then(|k| keyed.remove(k)).filter(|f| same_kind(f, &n)) {
            // ponytail: moving a focused keyed node can drop focus; use moveBefore when widely available
            if cursor.as_ref() == Some(&found) {
                cursor = found.next_sibling();
            } else {
                let _ = old.insert_before(&found, cursor.as_ref());
            }
            morph(&found, &n, live);
            continue;
        }
        // An element may sit further on, behind something that is gone now (an error message).
        let mut found = cursor.clone().filter(|_| k.is_none());
        while let Some(c) = &found {
            if key(c).is_none() && same_kind(c, &n) {
                break;
            }
            found = if n.node_type() == Node::ELEMENT_NODE { c.next_sibling() } else { None };
        }
        let Some(found) = found else {
            insert(old, &n, &mut cursor, live);
            continue;
        };
        // Push what was skipped behind the match rather than moving the match, which keeps focus.
        let after = found.next_sibling();
        while let Some(skipped) = cursor.take().filter(|c| *c != found) {
            cursor = skipped.next_sibling();
            let _ = old.insert_before(&skipped, after.as_ref());
        }
        cursor = found.next_sibling();
        morph(&found, &n, live);
    }
    while let Some(rest) = cursor {
        cursor = rest.next_sibling();
        let _ = old.remove_child(&rest);
    }
}
