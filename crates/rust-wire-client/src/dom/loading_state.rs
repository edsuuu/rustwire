use super::ElementFinder;
use web_sys::Element;

/// What was added to the page to show that a component is loading, so it can be taken back.
pub struct LoadingState {
    /// (element, is a class, name).
    added: Vec<(Element, bool, String)>,
}

impl LoadingState {
    /// `rw:loading.attr` waits for an action: disabling a button because a `.blur` sync started on its
    /// mousedown would swallow the click.
    pub fn show_loading_state(root: &Element, has_action: bool) -> Self {
        let mut state = Self { added: Vec::new() };
        state.add_attribute(root, "rw:busy", "");
        state.add_attribute(root, "aria-busy", "true");
        if has_action {
            for element in ElementFinder::find_owned_elements(root, "[rw\\:loading\\.attr]") {
                let name = element.get_attribute("rw:loading.attr").unwrap_or_default();
                state.add_attribute(&element, &name, &name);
            }
        }
        for element in ElementFinder::find_owned_elements(root, "[rw\\:loading\\.class]") {
            for class in element.get_attribute("rw:loading.class").unwrap_or_default().split_whitespace() {
                state.add_class(&element, class);
            }
        }
        state
    }

    pub fn remove_loading_state(&self) {
        for (element, is_class, name) in &self.added {
            let _ = if *is_class { element.class_list().remove_1(name) } else { element.remove_attribute(name) };
        }
    }

    fn add_attribute(&mut self, element: &Element, name: &str, value: &str) {
        if !element.has_attribute(name) && element.set_attribute(name, value).is_ok() {
            self.added.push((element.clone(), false, name.to_string()));
        }
    }

    fn add_class(&mut self, element: &Element, class: &str) {
        if !element.class_list().contains(class) && element.class_list().add_1(class).is_ok() {
            self.added.push((element.clone(), true, class.to_string()));
        }
    }
}
