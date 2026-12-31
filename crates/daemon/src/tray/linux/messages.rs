//! Background banners for a Linux desktop. A window owns notifications
//! while attached. Headless runs never start this worker.

use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use chrono::Timelike as _;
use notify_rust::{Hint, Notification, NotificationResponse};
use serde::Deserialize;
use tokio::sync::{Semaphore, mpsc};

use crate::state::StateHub;
use crate::tray::TrayHub;

const APP_ID: &str = "io.github.RuchinAudichya.Velo";
const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const READ_CHECK: Duration = Duration::from_secs(3);
static NOTICES: OnceLock<mpsc::Sender<Notice>> = OnceLock::new();
// Each live action handle keeps a bus connection. Continue delivering
// banners without actions if a desktop never reports closed notifications.
static ACTIONS: Semaphore = Semaphore::const_new(64);

struct Notice {
    hub: Weak<StateHub>,
    generation: usize,
    queued_at: wacore::time::Instant,
    jid: String,
    title: String,
    body: String,
}

impl Notice {
    fn current(&self) -> bool {
        self.hub
            .upgrade()
            .is_some_and(|hub| !hub.is_logged_out() && hub.account_generation() == self.generation)
    }
}

pub(crate) fn deliver(
    hub: Weak<StateHub>,
    jid: &str,
    title: String,
    body: String,
    _message: Option<Box<velo_core::ChatMessage>>,
) {
    let Some(sender) = NOTICES.get() else { return };
    let Some(account) = hub.upgrade() else { return };
    let notice = Notice {
        hub,
        generation: account.account_generation(),
        queued_at: wacore::time::Instant::now(),
        jid: jid.to_owned(),
        title: plain(&title, 128),
        body: escaped_body(&body),
    };
    if sender.try_send(notice).is_err() {
        log::warn!("could not queue a background notification");
    }
}

fn plain(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|ch| !ch.is_control())
        .take(limit)
        .collect()
}

fn escaped_body(text: &str) -> String {
    // Freedesktop notification bodies may be parsed as markup.
    plain(text, 240)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// Only the notification fields of the window's labs.json are needed here.
// Ignore unrelated fields so the daemon never needs GUI-specific types.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Policy {
    enabled: bool,
    focus: bool,
    focus_exceptions: Vec<String>,
    quiet_hours: bool,
    quiet_start: u8,
    quiet_end: u8,
    hidden_chats: Vec<String>,
}

impl Policy {
    fn allows(&self, jid: &str, hour: u8) -> bool {
        if !self.enabled {
            return true;
        }
        if self.hidden_chats.iter().any(|hidden| hidden == jid) {
            return false;
        }
        let (start, end) = match (self.quiet_start, self.quiet_end) {
            (0, 0) => (22, 7),
            hours => hours,
        };
        let quiet = if start > end {
            hour >= start || hour < end
        } else {
            (start..end).contains(&hour)
        };
        !(self.focus || self.quiet_hours && quiet)
            || self.focus_exceptions.iter().any(|allowed| allowed == jid)
    }
}

async fn settings<T: serde::de::DeserializeOwned + Default>(name: &str) -> Option<T> {
    let path = velo_ipc::data_dir()?.join(name);
    match tokio::fs::read(path).await {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(T::default()),
        Err(_) => None,
    }
}

pub(super) fn start(accounts: Arc<TrayHub>) {
    let (tx, mut rx) = mpsc::channel(64);
    if NOTICES.set(tx).is_err() {
        return;
    }
    tokio::spawn(async move {
        while let Some(notice) = rx.recv().await {
            // A suspended machine or a stalled bus must not release a
            // burst of old alerts when the service comes back.
            if notice.queued_at.elapsed() > Duration::from_secs(10) {
                continue;
            }
            // Read after enqueue, off the session task. Fail closed during
            // a partial settings write rather than bypassing Focus.
            let Some(policy) = settings::<Policy>("labs.json").await else {
                continue;
            };
            let hour = velo_core::clock::now_utc()
                .with_timezone(&chrono::Local)
                .hour();
            if !policy.allows(&notice.jid, hour as u8) {
                continue;
            }
            let sound = settings::<serde_json::Value>("notification-sound.json").await;
            let silent = sound.is_none_or(|s| s["enabled"] == false || s["volume"] == 0);
            if notice.current() {
                show(Arc::clone(&accounts), notice, silent).await;
            }
        }
    });
}

async fn show(accounts: Arc<TrayHub>, notice: Notice, silent: bool) {
    let Some(hub) = notice.hub.upgrade() else {
        return;
    };
    let title = plain(&accounts.titled(&hub, &notice.title), 170);
    let picture = hub
        .chat(&notice.jid)
        .and_then(|chat| chat.avatar_key)
        .and_then(|key| velo_ipc::media_path(&key))
        .filter(|path| path.is_file());
    drop(hub);
    let mut banner = Notification::new();
    banner
        .appname("Velo")
        .icon(APP_ID)
        .summary(&title)
        .body(&notice.body)
        .hint(Hint::DesktopEntry(APP_ID.into()))
        .hint(Hint::Category("im.received".into()))
        .hint(Hint::SuppressSound(silent));
    if let Some(path) = picture.as_ref().and_then(|path| path.to_str()) {
        banner.hint(Hint::ImagePath(path.into()));
    }
    let slot = ACTIONS.try_acquire().ok();
    if slot.is_some() {
        banner.action("default", crate::tray::wording::menu().open);
    }
    let Ok(Ok(handle)) = tokio::time::timeout(Duration::from_secs(4), banner.show_async()).await
    else {
        log::warn!("desktop notification service unavailable");
        return;
    };
    if let Some(slot) = slot {
        tokio::spawn(async move {
            let _slot = slot;
            let read = read_elsewhere(notice.hub.clone(), notice.jid.clone());
            let activation = handle.wait_for_action_async(|response| {
                if matches!(response, NotificationResponse::Default)
                    && notice.current()
                    && let Some(hub) = notice.hub.upgrade()
                {
                    accounts.open_chat(&hub, notice.jid.clone());
                }
            });
            let is_answered = tokio::select! {
                _ = activation => true,
                () = read => false,
                () = tokio::time::sleep(KEPT_FOR) => false,
            };
            if !is_answered {
                // Avoid leaving a clickable banner after dropping its handler.
                let _ = tokio::time::timeout(Duration::from_secs(4), handle.close_async()).await;
            }
        });
    }
}

/// Resolves once the chat has been unread and no longer is, on any device.
async fn read_elsewhere(hub: Weak<StateHub>, jid: String) {
    let mut was_unread = false;
    loop {
        tokio::time::sleep(READ_CHECK).await;
        let Some(hub) = hub.upgrade() else { return };
        let is_unread = hub.chat(&jid).is_some_and(|chat| chat.unread > 0 || chat.manually_unread);
        if was_unread && !is_unread {
            return;
        }
        was_unread |= is_unread;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_text_stays_literal_and_bounded() {
        assert_eq!(escaped_body("<b>A & B</b>"), "&lt;b&gt;A &amp; B&lt;/b&gt;");
        assert_eq!(plain("a\0b🙂c", 3), "ab🙂");
        assert_eq!(escaped_body(&"界".repeat(241)).chars().count(), 240);
    }

    #[test]
    fn background_banners_respect_focus_quiet_hours_and_hidden_chats() {
        let mut policy: Policy = serde_json::from_str(
            r#"{
            "enabled": true, "quiet_hours": true,
            "focus_exceptions": ["allowed", "hidden"], "hidden_chats": ["hidden"]
        }"#,
        )
        .unwrap();
        assert!(policy.allows("ordinary", 7));
        assert!(!policy.allows("ordinary", 22));
        assert!(!policy.allows("ordinary", 1));
        policy.focus = true;
        assert!(!policy.allows("ordinary", 12));
        assert!(policy.allows("allowed", 12));
        assert!(!policy.allows("hidden", 12));
        policy.enabled = false;
        assert!(policy.allows("ordinary", 23));
    }
}
