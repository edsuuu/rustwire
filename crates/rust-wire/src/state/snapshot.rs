use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::security::SnapshotSigner;
use crate::state::PropertyUpdater;
use crate::view::Children;
use crate::{Component, Errors, Result};

/// The signed part of a snapshot besides the state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct SnapshotMemo {
    pub id: String,
    pub name: String,
    pub host: String,
    /// Path plus `?query`, as requested on the GET.
    pub path: String,
    pub children: Children,
    pub errors: Errors,
}

#[derive(Deserialize)]
pub(crate) struct Snapshot {
    pub state: Map<String, Value>,
    pub memo: SnapshotMemo,
}

impl Snapshot {
    pub(crate) fn sign_component<ComponentType: Component>(
        key: &[u8],
        component: &ComponentType,
        memo: &SnapshotMemo,
    ) -> Result<String> {
        let json = json!({ "state": PropertyUpdater::read_state(component)?, "memo": memo }).to_string();
        Ok(SnapshotSigner::sign_snapshot(key, &json))
    }

    pub(crate) fn decode_signed(key: &[u8], signed: &str) -> Option<Self> {
        serde_json::from_str(SnapshotSigner::verify_snapshot_signature(key, signed)?).ok()
    }
}
