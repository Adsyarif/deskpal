//! Internal event bus. Feature modules publish and subscribe to typed
//! `DomainEvent`s instead of calling each other directly.

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::sync::broadcast;

pub use broadcast::error::RecvError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DomainEvent {
    TaskCreated { id: String },
    TaskUpdated { id: String },
    TaskCompleted { id: String },
    CharacterMoved { id: String },
    CharacterUpdated { id: String },
    WellbeingRuleChanged { id: String },
    SettingChanged { key: String },
    RoleChanged { id: String },
    PersonaChanged { id: String },
    PackChanged { id: String },
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<DomainEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        Self {
            tx: broadcast::channel(capacity).0,
        }
    }

    /// Fire-and-forget: having no subscribers is not an error.
    pub fn publish(&self, event: DomainEvent) {
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscribers_receive_published_events() {
        let bus = EventBus::default();
        let mut a = bus.subscribe();
        let mut b = bus.subscribe();
        bus.publish(DomainEvent::TaskCreated { id: "t1".into() });
        assert_eq!(
            a.try_recv().unwrap(),
            DomainEvent::TaskCreated { id: "t1".into() }
        );
        assert_eq!(
            b.try_recv().unwrap(),
            DomainEvent::TaskCreated { id: "t1".into() }
        );
    }

    #[test]
    fn publish_without_subscribers_is_ok() {
        EventBus::default().publish(DomainEvent::SettingChanged {
            key: "locale".into(),
        });
    }
}
