//! Everything the backend reports to the UI, on one ordered channel.

use crate::downloader::manager::{Events, LogLevel, ProgressEvent};
use crate::downloader::repo::DownloadState;
use crate::integrations::Access;
use crate::tools::pot::PotStatus;
use crate::tools::ToolEvents;
use crate::websocket::WsStatus;
use serde_json::Value;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum CoreEvent {
    /// The full row, whenever a download changes status.
    DownloadState(Box<DownloadState>),
    Progress(ProgressEvent),
    /// A download was deleted; holds its id.
    Removed(String),
    /// Shared by the downloader and the helper tools.
    Log { level: LogLevel, source: String, message: String },
    PotState(PotStatus),
    WsState(WsStatus),
    /// Of the HTTP API or the MCP server.
    Integration(Access),
    /// A message from the browser extension. Answer it with `Extension::answer`.
    ExtensionRequest { id: u64, request: Value },
}

pub type EventReceiver = mpsc::UnboundedReceiver<CoreEvent>;

/// Sending never blocks or fails: once the UI is gone, events are dropped.
#[derive(Debug, Clone)]
pub struct EventSender(mpsc::UnboundedSender<CoreEvent>);

pub fn channel() -> (EventSender, EventReceiver) {
    let (sender, receiver) = mpsc::unbounded_channel();
    (EventSender(sender), receiver)
}

impl EventSender {
    pub fn send(&self, event: CoreEvent) {
        let _ = self.0.send(event);
    }

    fn send_log(&self, level: LogLevel, source: &str, message: &str) {
        self.send(CoreEvent::Log { level, source: source.into(), message: message.into() });
    }
}

impl Events for EventSender {
    fn state(&self, state: &DownloadState) {
        self.send(CoreEvent::DownloadState(Box::new(state.clone())));
    }

    fn progress(&self, event: &ProgressEvent) {
        self.send(CoreEvent::Progress(event.clone()));
    }

    fn removed(&self, download_id: &str) {
        self.send(CoreEvent::Removed(download_id.into()));
    }

    fn log(&self, level: LogLevel, source: &str, message: &str) {
        self.send_log(level, source, message);
    }
}

impl ToolEvents for EventSender {
    fn log(&self, level: LogLevel, source: &str, message: &str) {
        self.send_log(level, source, message);
    }

    fn pot_state(&self, status: &PotStatus) {
        self.send(CoreEvent::PotState(status.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn events_from_both_sources_arrive_in_order() {
        let (sender, mut events) = channel();
        Events::log(&sender, LogLevel::Info, "NEODLP", "first");
        ToolEvents::pot_state(&sender, &PotStatus { running: true, ..Default::default() });
        Events::removed(&sender, "d1");
        assert!(matches!(events.recv().await, Some(CoreEvent::Log { message, .. }) if message == "first"));
        assert!(matches!(events.recv().await, Some(CoreEvent::PotState(s)) if s.running));
        assert!(matches!(events.recv().await, Some(CoreEvent::Removed(id)) if id == "d1"));
    }

    #[test]
    fn sending_after_the_ui_is_gone_is_harmless() {
        let (sender, events) = channel();
        drop(events);
        Events::removed(&sender, "d1");
    }
}
