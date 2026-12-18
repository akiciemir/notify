//! Which popups are visible and when each closes. Pure: the caller passes the time.

use std::collections::VecDeque;

use crate::model::Notification;

/// Waiting popups beyond this are dropped oldest first; they stay in the history.
pub const MAX_PENDING: usize = 100;

#[derive(Debug, Clone)]
pub struct Item {
    pub n: Notification,
    pub shown_at_ms: i64,
    /// Time left while the timer runs; `None` for `urgent`, which never closes by itself.
    pub remaining_ms: Option<u32>,
    /// Start of the current running stretch, or `None` while the mouse is over the card.
    running_since_ms: Option<i64>,
}

pub struct PopupQueue {
    max_visible: usize,
    timeout_ms: u32,
    visible: Vec<Item>,
    pending: VecDeque<Notification>,
}

impl PopupQueue {
    pub fn new(max_visible: usize, timeout_ms: u32) -> PopupQueue {
        PopupQueue {
            max_visible: max_visible.max(1),
            timeout_ms,
            visible: Vec::new(),
            pending: VecDeque::new(),
        }
    }

    pub fn visible(&self) -> &[Item] {
        &self.visible
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    pub fn push(&mut self, n: Notification, now_ms: i64) {
        self.pending.push_back(n);
        if self.pending.len() > MAX_PENDING {
            self.pending.pop_front();
        }
        self.fill(now_ms);
    }

    fn fill(&mut self, now_ms: i64) {
        while self.visible.len() < self.max_visible {
            let Some(n) = self.pending.pop_front() else {
                break;
            };
            let urgent = n.priority == crate::model::Priority::Urgent;
            self.visible.push(Item {
                n,
                shown_at_ms: now_ms,
                remaining_ms: (!urgent).then_some(self.timeout_ms),
                running_since_ms: Some(now_ms),
            });
        }
    }

    /// Closes cards whose time ran out and shows waiting ones; returns the closed ids.
    pub fn tick(&mut self, now_ms: i64) -> Vec<i64> {
        let mut closed = Vec::new();
        self.visible.retain(|it| {
            let expired = match (it.remaining_ms, it.running_since_ms) {
                (Some(left), Some(since)) => now_ms - since >= i64::from(left),
                _ => false,
            };
            if expired {
                closed.push(it.n.id);
            }
            !expired
        });
        self.fill(now_ms);
        closed
    }

    /// The mouse entered (`on`) or left a card: its timer stops or goes on from where it stopped.
    pub fn hover(&mut self, id: i64, on: bool, now_ms: i64) {
        let Some(it) = self.visible.iter_mut().find(|it| it.n.id == id) else {
            return;
        };
        match (on, it.running_since_ms) {
            (true, Some(since)) => {
                if let Some(left) = it.remaining_ms.as_mut() {
                    let used = (now_ms - since).clamp(0, i64::from(*left)) as u32;
                    *left -= used;
                }
                it.running_since_ms = None;
            }
            (false, None) => it.running_since_ms = Some(now_ms),
            _ => {}
        }
    }

    pub fn dismiss(&mut self, id: i64, now_ms: i64) {
        self.visible.retain(|it| it.n.id != id);
        self.fill(now_ms);
    }

    /// New limits apply to cards shown from now on.
    pub fn set_limits(&mut self, max_visible: usize, timeout_ms: u32) {
        self.max_visible = max_visible.max(1);
        self.timeout_ms = timeout_ms;
    }

    /// True while some card can still time out, so the caller keeps its timer running.
    pub fn needs_tick(&self) -> bool {
        !self.pending.is_empty() || self.visible.iter().any(|it| it.remaining_ms.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Priority, Source};

    fn note(id: i64, priority: Priority) -> Notification {
        Notification {
            id,
            time_ms: 0,
            source: Source::Cli,
            app: "ci".into(),
            title: format!("n{id}"),
            body: String::new(),
            priority,
            tags: vec![],
            url: None,
            icon: None,
            pinned: false,
            read: false,
            shown: true,
            truncated: false,
        }
    }

    fn ids(q: &PopupQueue) -> Vec<i64> {
        q.visible().iter().map(|i| i.n.id).collect()
    }

    #[test]
    fn queue_caps_visible() {
        let mut q = PopupQueue::new(3, 6000);
        for id in 1..=5 {
            q.push(note(id, Priority::Normal), 0);
        }
        assert_eq!(ids(&q), vec![1, 2, 3]);
        q.dismiss(2, 100);
        assert_eq!(ids(&q), vec![1, 3, 4]);
        assert_eq!(q.visible()[2].shown_at_ms, 100);
        assert_eq!(q.pending_len(), 1);
    }

    #[test]
    fn timeout_closes() {
        let mut q = PopupQueue::new(3, 6000);
        q.push(note(1, Priority::Normal), 0);
        q.push(note(2, Priority::Normal), 1000);
        assert!(q.tick(5999).is_empty());
        assert_eq!(q.tick(6000), vec![1]);
        assert_eq!(q.tick(7000), vec![2]);
        assert!(q.visible().is_empty());
    }

    #[test]
    fn expired_slot_shows_next_with_fresh_timer() {
        let mut q = PopupQueue::new(1, 6000);
        q.push(note(1, Priority::Normal), 0);
        q.push(note(2, Priority::Normal), 0);
        assert_eq!(q.tick(6000), vec![1]);
        assert_eq!(ids(&q), vec![2]);
        assert!(q.tick(11_999).is_empty());
        assert_eq!(q.tick(12_000), vec![2]);
    }

    #[test]
    fn urgent_stays() {
        let mut q = PopupQueue::new(3, 6000);
        q.push(note(1, Priority::Urgent), 0);
        assert!(q.tick(1_000_000).is_empty());
        assert_eq!(q.visible()[0].remaining_ms, None);
        q.dismiss(1, 1_000_000);
        assert!(q.visible().is_empty());
    }

    #[test]
    fn hover_pauses_and_resumes() {
        let mut q = PopupQueue::new(3, 6000);
        q.push(note(1, Priority::Normal), 0);
        q.hover(1, true, 2000);
        assert!(q.tick(9000).is_empty());
        q.hover(1, false, 10_000);
        assert!(q.tick(13_999).is_empty());
        assert_eq!(q.tick(14_000), vec![1]);
    }

    #[test]
    fn burst_drops_oldest_pending() {
        let mut q = PopupQueue::new(3, 6000);
        for id in 1..=108 {
            q.push(note(id, Priority::Normal), 0);
        }
        assert_eq!(q.visible().len(), 3);
        assert_eq!(q.pending_len(), 100);
        q.dismiss(1, 1);
        // 4..=8 were dropped; 9 is the oldest still waiting.
        assert_eq!(ids(&q), vec![2, 3, 9]);
    }
}
