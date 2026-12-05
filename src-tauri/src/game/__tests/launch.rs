//! Tests for `game/launch.rs`.

use super::*;

#[test]
fn only_enforced_state_blocks() {
    assert!(smart_app_control_enforced(Some(1)));
    assert!(!smart_app_control_enforced(Some(0)));
    assert!(!smart_app_control_enforced(Some(2)));
    assert!(!smart_app_control_enforced(None));
}
