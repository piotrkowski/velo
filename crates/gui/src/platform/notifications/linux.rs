use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use notify_rust::{Hint, Notification};

const APP_ID: &str = "io.github.RuchinAudichya.Velo";

static CLICKED: LazyLock<(smol::channel::Sender<String>, smol::channel::Receiver<String>)> =
    LazyLock::new(smol::channel::unbounded);

pub(super) const fn request_authorization() {}
pub(super) const fn request_gesture_authorization() {}
pub(super) const fn clear_notifications() {}

pub(super) fn show_notification_with_avatar(
    tag: &str,
    title: &str,
    body: &str,
    avatar: impl Fn() -> Option<Arc<Vec<u8>>> + Send + Sync + 'static,
) -> bool {
    if cfg!(test) {
        return false;
    }
    let tag = tag.to_owned();
    let title = title.to_owned();
    let body = escaped(body);
    std::thread::Builder::new()
        .name("system-notification".into())
        .spawn(move || {
            let mut banner = Notification::new();
            banner
                .appname("Velo")
                .icon(APP_ID)
                .summary(&title)
                .body(&body)
                .hint(Hint::DesktopEntry(APP_ID.into()))
                .hint(Hint::Category("im.received".into()))
                .hint(Hint::SuppressSound(true))
                .action("default", "Open");
            let picture = avatar().and_then(|bytes| picture_file(&tag, &bytes));
            if let Some(path) = picture.as_ref().and_then(|path| path.to_str()) {
                banner.hint(Hint::ImagePath(path.into()));
            }
            match banner.show() {
                Ok(handle) => handle.wait_for_action(|action| {
                    if action == "default" {
                        let _ = CLICKED.0.try_send(tag);
                    }
                }),
                Err(error) => log::warn!("failed to show a notification: {error}"),
            }
        })
        .is_ok()
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn picture_file(tag: &str, bytes: &[u8]) -> Option<PathBuf> {
    let extension = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xff, 0xd8, ..] => "jpg",
        _ => return None,
    };
    let directory = std::env::var_os("XDG_RUNTIME_DIR")?;
    let path = PathBuf::from(directory).join(format!("{tag}.{extension}"));
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut file| file.write_all(bytes))
        .ok()?;
    Some(path)
}

pub(super) async fn next_notification_activation() -> String {
    match CLICKED.1.recv().await {
        Ok(tag) => tag,
        Err(_) => std::future::pending().await,
    }
}
