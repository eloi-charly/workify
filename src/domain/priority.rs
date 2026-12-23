use serde::{Deserialize, Serialize};

/// Task priority.
///
/// `High` is the greatest value, so ascending sorts put low priority first;
/// the service layer sorts descending to show urgent tasks on top.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    #[default]
    Medium,
    High,
}
