//! What the UI shows and decides, without any UI: formatting, choosing formats, checking input.
//! Nothing here touches the disk, the network or a process, so it is tested without a window.

pub mod detected;
pub mod events;
pub mod format;
pub mod formats;
pub mod library;
pub mod media;
pub mod paginate;
pub mod registration;
pub mod selection;
pub mod sponsorblock;
pub mod startup;
pub mod validate;
pub mod ytdlp_update;
