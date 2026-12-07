/// The browser sent something it is not allowed to.
#[derive(Debug)]
pub enum SecurityError {
    /// The request did not come from the page's own origin.
    CrossSiteRequest,
    /// An update of a `#[locked]` property.
    LockedProperty {
        /// The field.
        property: String,
    },
    /// The snapshot's signature does not match.
    TamperedSnapshot,
    /// The snapshot was rendered by another host, path or query.
    SnapshotFromAnotherPage,
    /// The snapshot no longer fits the component.
    OutdatedSnapshot,
    /// The application refused the action, as in an authorization check.
    Forbidden {
        /// Why. The browser sees it.
        reason: String,
    },
}

impl SecurityError {
    /// HTTP status.
    pub fn get_status(&self) -> u16 {
        match self {
            Self::CrossSiteRequest | Self::LockedProperty { .. } | Self::Forbidden { .. } => 403,
            Self::TamperedSnapshot | Self::SnapshotFromAnotherPage | Self::OutdatedSnapshot => 419,
        }
    }

    /// What went wrong.
    pub fn get_message(&self) -> String {
        match self {
            Self::CrossSiteRequest => "Cross-site request refused.".to_owned(),
            Self::LockedProperty { property } => format!("The property `{property}` is locked."),
            Self::TamperedSnapshot => "The component's snapshot was tampered with.".to_owned(),
            Self::SnapshotFromAnotherPage => "The component's snapshot belongs to another page.".to_owned(),
            Self::OutdatedSnapshot => "The snapshot no longer fits the component.".to_owned(),
            Self::Forbidden { reason } => reason.clone(),
        }
    }
}
