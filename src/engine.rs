//! Compatibility facade retained for existing in-app call sites.
pub use crate::tweaks::{
    apply, inspect_state, is_applied, preview_apply, revert, TweakError, TweakState,
};
