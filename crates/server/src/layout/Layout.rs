// CL5-Monitor-Mix - crates/server/src/layout/Layout.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{
	layout::{
		Group::*,
	},
};

// endregion

// ============================================================================================== //
// region: struct Layout
// ============================================================================================== //

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub order: Vec<u8>,
    pub hidden: Vec<u8>,
    pub groups: Vec<Group>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            order: (0..80).collect(),
            hidden: Vec::new(),
            groups: Vec::new(),
        }
    }
}

impl Layout {
    pub fn validate(&self) -> Result<(), &'static str> {
        fn valid_channels(channels: &[u8]) -> bool {
            channels.len() <= 80
                && channels.iter().all(|channel| *channel < 80)
                && channels.iter().collect::<HashSet<_>>().len() == channels.len()
        }
        if self.order.len() != 80 || !valid_channels(&self.order) {
            return Err("Channel order must include every channel exactly once.");
        }
        if !valid_channels(&self.hidden) {
            return Err("Hidden channels must be distinct channel numbers from 1 through 80.");
        }
        if self.groups.len() > 80 {
            return Err("You can save up to 80 groups.");
        }
        let mut ids = HashSet::new();
        for group in &self.groups {
            if group.id.is_empty() || group.id.len() > 64 || !ids.insert(&group.id) {
                return Err("Each group needs a distinct identifier.");
            }
            if group.name.trim().is_empty() || group.name.chars().count() > 80 {
                return Err("Give each group a name of 1 to 80 characters.");
            }
            if group.channels.is_empty() || !valid_channels(&group.channels) {
                return Err("Choose distinct channels from 1 through 80 for each group.");
            }
        }
        Ok(())
    }
}

// endregion

// ============================================================================================== //