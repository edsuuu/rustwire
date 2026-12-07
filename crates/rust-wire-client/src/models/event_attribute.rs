/// `rw:keydown.enter.prevent` is the event `keydown` with the modifiers `enter` and `prevent`.
#[derive(Debug, PartialEq)]
pub struct EventAttribute<'text> {
    pub event_name: &'text str,
    pub modifiers: Vec<&'text str>,
}

impl<'text> EventAttribute<'text> {
    pub fn parse_attribute_name(name: &'text str) -> Option<Self> {
        let mut parts = name.strip_prefix("rw:")?.split('.');
        Some(Self { event_name: parts.next()?, modifiers: parts.collect() })
    }

    pub fn has_modifier(&self, modifier: &str) -> bool {
        self.modifiers.contains(&modifier)
    }

    /// True when there is no key modifier, or one of them names the pressed key.
    pub fn matches_pressed_key(&self, pressed_key: &str) -> bool {
        let mut wanted_keys = self
            .modifiers
            .iter()
            .filter_map(|modifier| match *modifier {
                "enter" => Some("Enter"),
                "escape" => Some("Escape"),
                "space" => Some(" "),
                "tab" => Some("Tab"),
                _ => None,
            })
            .peekable();
        wanted_keys.peek().is_none() || wanted_keys.any(|wanted_key| wanted_key == pressed_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_attributes_and_matches_keys() {
        let parse = EventAttribute::parse_attribute_name;
        assert_eq!(
            parse("rw:keydown.enter.prevent"),
            Some(EventAttribute { event_name: "keydown", modifiers: vec!["enter", "prevent"] })
        );
        assert_eq!(parse("rw:click"), Some(EventAttribute { event_name: "click", modifiers: vec![] }));
        assert_eq!(parse("class"), None);
        let matches = |modifiers: &[&str], key: &str| {
            EventAttribute { event_name: "keydown", modifiers: modifiers.to_vec() }.matches_pressed_key(key)
        };
        assert!(matches(&[], "a"));
        assert!(matches(&["prevent"], "a"));
        assert!(matches(&["enter"], "Enter"));
        assert!(matches(&["escape", "space"], " "));
        assert!(!matches(&["tab"], "a"));
    }
}
