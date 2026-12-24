//! The components, in shadcn's style. They come from `gpuicn`; a module declared here replaces the
//! crate's module of the same name. The ones copied from gpuicn 0.16.3 (MIT, see `LICENSE-gpuicn`)
//! differ from it only in what makes them look like shadcn's "Vega" style, and refer to each other
//! through `super`, so the crate's modules fill in for whatever is not here.

pub use gpuicn::*;

pub mod alert_dialog;
pub mod badge;
pub mod button;
pub mod card;
pub mod checkbox;
pub mod dialog;
pub mod field;
pub mod input;
pub mod label;
pub mod progress;
pub mod radio_group;
pub mod select;
pub mod slider;
pub mod switch;
pub mod tabs;
pub mod textarea;
pub mod theme;
pub mod toast;
pub mod toggle;
pub mod toggle_group;
pub mod tooltip;

#[cfg(test)]
mod tests;
