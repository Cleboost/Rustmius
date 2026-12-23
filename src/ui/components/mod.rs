//! Reusable, domain-agnostic UI primitives (Layer 1).
//!
//! Strict rule: nothing in `components` may import `crate::storage`, `crate::core`,
//! `crate::ui::views`, or `crate::ui::modals`.

pub mod badge;
pub mod button;
pub mod card;
pub mod empty_state;
pub mod input;
pub mod modal;
pub mod popover;
pub mod segmented;
pub mod select;
pub mod setting_row;
pub mod side_panel;
pub mod split_button;
pub mod toggle;
