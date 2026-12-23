use crate::Click;
use futures::channel::mpsc::UnboundedSender;
use ksni::blocking::{Handle, TrayMethods as _};

struct Icon(UnboundedSender<()>);

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        "neodlp-platform-check".into()
    }
    fn icon_name(&self) -> String {
        "folder-download".into()
    }
    fn activate(&mut self, _: i32, _: i32) {
        let _ = self.0.unbounded_send(());
    }
}

pub struct Tray(#[allow(dead_code)] Handle<Icon>);

impl Tray {
    pub fn new(clicks: UnboundedSender<()>) -> Result<Self, String> {
        Icon(clicks).spawn().map(Self).map_err(|e| e.to_string())
    }

    pub fn click(&self) -> Click {
        Click::Impossible("click it by hand with --interactive")
    }
}
