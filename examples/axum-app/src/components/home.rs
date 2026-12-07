use rust_wire::Component;
use serde::{Deserialize, Serialize};

use super::Tally;

#[derive(Default, Serialize, Deserialize, Component)]
#[rw(title = "Home", layout = crate::render_layout)]
pub struct Home {}

#[rust_wire::actions]
impl Home {}
