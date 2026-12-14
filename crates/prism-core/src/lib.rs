//! Core domain models, design tokens, policy engines, and logging for PRISM.

pub mod automation;
pub mod error;
pub mod logging;
pub mod media;
pub mod playlist;
pub mod policy;
pub mod settings;
pub mod theme;
pub mod wallpaper;
pub mod widgets;

pub use error::{PrismError, PrismResult};
