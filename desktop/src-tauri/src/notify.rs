//! Desktop notifications with action buttons (owner request, 2026-11-19). Received files: one
//! notification per batch from a sender (owner request, 2026-11-29: "15 files, 15 notifications"),
//! updated in place while files keep coming; "Copy" / "Copy all" puts every file of the batch on the
//! clipboard, clicking the notification shows them in their folder, selected. Windows adds "Open"
//! (one file) and "Show in folder" buttons, shown directly there. A link offers "Open link" /
//! "Copy", a text "Copy"; clicking opens the link / copies the text.
//! macOS: UNUserNotificationCenter categories (one action only, so it is a button and not an
//! "Options" menu); Windows: toast buttons. Debug runs outside an app bundle fall back to the
//! notification plugin (no buttons).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_notification::NotificationExt;

/// What a notification's actions act on.
#[derive(Clone, Debug)]
pub enum Target {
    /// Received files of one batch (at least one).
    Files(Vec<PathBuf>),
    Link(String),
    Text(String),
    /// Opens the main window (problems, status).
    Window,
}

impl Target {
    #[cfg(target_os = "macos")]
    fn category(&self) -> &'static str {
        match self {
            Target::Files(f) if f.len() == 1 => "file",
            Target::Files(_) => "files",
            Target::Link(_) => "link",
            Target::Text(_) => "text",
            Target::Window => "window",
        }
    }
}

static APP: OnceLock<AppHandle> = OnceLock::new();
/// Recent notification targets by id; old ones are dropped (their buttons then do nothing).
static TARGETS: Mutex<(u64, VecDeque<(String, Target)>)> = Mutex::new((0, VecDeque::new()));
const KEEP: usize = 50;

fn remember(target: Target) -> String {
    let mut t = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    t.0 += 1;
    let id = format!("kitedrop-{}", t.0);
    t.1.push_back((id.clone(), target));
    if t.1.len() > KEEP {
        t.1.pop_front();
    }
    id
}

/// Replaces the target of a notification that is updated in place (a growing batch).
fn update(id: &str, target: Target) {
    let mut t = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = t.1.iter_mut().find(|(i, _)| i == id) {
        e.1 = target;
    } else {
        t.1.push_back((id.to_owned(), target));
        if t.1.len() > KEEP {
            t.1.pop_front();
        }
    }
}

fn lookup(id: &str) -> Option<Target> {
    let t = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    t.1.iter().find(|(i, _)| i == id).map(|(_, t)| t.clone())
}

/// Files that arrive from one sender less than this apart belong to one batch.
const BATCH_GAP: Duration = Duration::from_secs(120);
/// The notification is posted (or updated) once no new file came for this long.
const QUIET: Duration = Duration::from_millis(1500);

struct Batch {
    sender: String,
    id: String,
    files: Vec<PathBuf>,
    last: Instant,
    /// Bumped on every file; a delayed post only goes out if it is still the newest.
    generation: u64,
}

static BATCHES: Mutex<Vec<Batch>> = Mutex::new(Vec::new());

/// A file was received: add it to the sender's batch and post / update its notification after a
/// short quiet time, so a burst of files gives one notification.
pub fn file_received(sender_id: &str, sender_name: &str, path: PathBuf) {
    let (id, generation) = {
        let mut b = BATCHES.lock().unwrap_or_else(|e| e.into_inner());
        b.retain(|x| x.last.elapsed() < BATCH_GAP);
        let batch = match b.iter().position(|x| x.sender == sender_id) {
            Some(i) => &mut b[i],
            None => {
                let id = remember(Target::Files(Vec::new()));
                b.push(Batch {
                    sender: sender_id.to_owned(),
                    id,
                    files: Vec::new(),
                    last: Instant::now(),
                    generation: 0,
                });
                b.last_mut().expect("just pushed")
            }
        };
        batch.files.push(path);
        batch.last = Instant::now();
        batch.generation += 1;
        update(&batch.id, Target::Files(batch.files.clone()));
        (batch.id.clone(), batch.generation)
    };
    let sender_name = sender_name.to_owned();
    std::thread::spawn(move || {
        std::thread::sleep(QUIET);
        let files = {
            let b = BATCHES.lock().unwrap_or_else(|e| e.into_inner());
            match b.iter().find(|x| x.id == id && x.generation == generation) {
                Some(x) => x.files.clone(),
                None => return,
            }
        };
        let (title, body) = describe_files(&sender_name, &files);
        post(&id, &title, &body, &Target::Files(files));
    });
}

fn describe_files(sender: &str, files: &[PathBuf]) -> (String, String) {
    let name = |p: &PathBuf| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let folder = files
        .first()
        .and_then(|p| p.parent())
        .and_then(|d| {
            let day = d.file_name()?.to_string_lossy().into_owned();
            let top = d.parent()?.file_name()?.to_string_lossy().into_owned();
            Some(format!("Downloads/{top}/{day}"))
        })
        .unwrap_or_else(|| "Downloads/kitedrop".into());
    match files {
        [one] => (
            format!("File from {sender}"),
            format!("{} — saved to {folder}", name(one)),
        ),
        [first, second] => (
            format!("2 files from {sender}"),
            format!("{}, {} — saved to {folder}", name(first), name(second)),
        ),
        [first, rest @ ..] => (
            format!("{} files from {sender}", files.len()),
            format!(
                "{} and {} more — saved to {folder}",
                name(first),
                rest.len()
            ),
        ),
        [] => (format!("File from {sender}"), String::new()),
    }
}

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    #[cfg(target_os = "macos")]
    mac::init();
}

pub fn show(title: &str, body: &str, target: Target) {
    let id = remember(target.clone());
    post(&id, title, body, &target);
}

/// Posts a notification; posting again with the same id replaces it (macOS).
fn post(id: &str, title: &str, body: &str, target: &Target) {
    #[cfg(target_os = "macos")]
    if mac::available() {
        mac::post(id, title, body, target.category());
        return;
    }
    #[cfg(windows)]
    if win::post(id, title, body, target) {
        return;
    }
    if let Some(app) = APP.get() {
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

/// Runs an action: `"default"` (the notification was clicked), `"open"`, `"reveal"`, `"copy"`.
pub fn perform(id: &str, action: &str) {
    let Some(target) = lookup(id) else { return };
    let Some(app) = APP.get() else { return };
    match (&target, action) {
        (Target::Files(f), "open") if f.len() == 1 => open(f[0].as_os_str()),
        (Target::Files(f), "copy") => copy_files(f),
        // Clicking the notification itself shows the files in their folder, selected (owner
        // request, 2026-11-20 and 2026-11-29).
        (Target::Files(f), _) => reveal_all(f),
        (Target::Link(url), "copy") => copy(app, url),
        (Target::Link(url), _) if url.starts_with("https://") || url.starts_with("http://") => {
            open(std::ffi::OsStr::new(url))
        }
        (Target::Text(text), _) | (Target::Link(text), _) => copy(app, text),
        (Target::Window, _) => crate::show(app, "main"),
    }
}

fn copy(app: &AppHandle, text: &str) {
    let _ = app.clipboard().write_text(text.to_owned());
}

/// Puts the files themselves on the clipboard, ready to paste into Finder / Explorer, chat or mail.
fn copy_files(paths: &[PathBuf]) {
    #[cfg(target_os = "macos")]
    if !mac::copy_files(paths) {
        tracing::warn!("copy to pasteboard failed: {} files", paths.len());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let list = paths
            .iter()
            .map(|p| format!("'{}'", p.to_string_lossy().replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(",");
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!("Set-Clipboard -LiteralPath {list}"))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

/// Shows the files in their folder with all of them selected (Windows: the first one).
fn reveal_all(paths: &[PathBuf]) {
    #[cfg(target_os = "macos")]
    mac::reveal_all(paths);
    #[cfg(windows)]
    if let Some(p) = paths.first() {
        reveal(p);
    }
}

pub(crate) fn open(what: &std::ffi::OsStr) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(what).spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(what).spawn();
}

pub(crate) fn reveal(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(windows)]
    {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        let _ = std::process::Command::new("explorer").arg(arg).spawn();
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{AnyThread, define_class, msg_send};
    use objc2_foundation::{NSArray, NSError, NSSet, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationAction,
        UNNotificationActionOptions, UNNotificationCategory, UNNotificationCategoryOptions,
        UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
        UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
        UNUserNotificationCenterDelegate,
    };

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "KitedropNotificationDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            /// Show banners even while kitedrop is the active app.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                handler.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                handler: &block2::DynBlock<dyn Fn()>,
            ) {
                let id = response.notification().request().identifier().to_string();
                let action = response.actionIdentifier();
                let action = if &*action == unsafe { UNNotificationDefaultActionIdentifier } {
                    "default".to_owned()
                } else {
                    action.to_string()
                };
                super::perform(&id, &action);
                handler.call(());
            }
        }
    );

    impl Delegate {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    /// UNUserNotificationCenter needs an app bundle; a bare debug binary would crash on it.
    pub fn available() -> bool {
        std::env::current_exe()
            .map(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
            .unwrap_or(false)
    }

    fn action(id: &str, title: &str) -> Retained<UNNotificationAction> {
        UNNotificationAction::actionWithIdentifier_title_options(
            &NSString::from_str(id),
            &NSString::from_str(title),
            UNNotificationActionOptions::empty(),
        )
    }

    fn category(
        id: &str,
        actions: &[Retained<UNNotificationAction>],
    ) -> Retained<UNNotificationCategory> {
        UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
            &NSString::from_str(id),
            &NSArray::from_retained_slice(actions),
            &NSArray::new(),
            UNNotificationCategoryOptions::empty(),
        )
    }

    pub fn init() {
        if !available() {
            return;
        }
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let delegate = Delegate::new();
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The center keeps only a weak reference; the delegate lives as long as the app.
        std::mem::forget(delegate);
        let categories = NSSet::from_retained_slice(&[
            // Only "Copy": with more than one action macOS hides them behind "Options"; a single
            // action is a button right on the notification (owner request, 2026-11-29). Clicking the
            // notification still shows the file in Finder.
            category("file", &[action("copy", "Copy")]),
            category("files", &[action("copy", "Copy all")]),
            category(
                "link",
                &[action("open", "Open link"), action("copy", "Copy")],
            ),
            category("text", &[action("copy", "Copy")]),
        ]);
        center.setNotificationCategories(&categories);
        let done = RcBlock::new(|_granted: Bool, _err: *mut NSError| {});
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &done,
        );
    }

    /// One pasteboard item per file with its file URL (Finder pastes the files) and, for images,
    /// the picture itself: PNG files their own bytes, and for a single image also TIFF (any image
    /// type, through `NSImage`), so chat, mail, Notes and browsers paste the picture. `osascript`'s
    /// `set the clipboard to (POSIX file …)` was used before; on macOS 27 it only empties the
    /// pasteboard (measured 2026-11-28).
    pub fn copy_files(paths: &[PathBuf]) -> bool {
        use objc2_app_kit::{
            NSImage, NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardTypePNG,
            NSPasteboardTypeTIFF, NSPasteboardWriting,
        };
        use objc2_foundation::NSData;

        const IMAGES: &[&str] = &[
            "png", "jpg", "jpeg", "heic", "heif", "gif", "tif", "tiff", "bmp", "webp",
        ];
        let mut items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = Vec::new();
        for path in paths {
            let url = file_url(path);
            let Some(url_string) = url.absoluteString() else {
                continue;
            };
            let item = NSPasteboardItem::new();
            if !item.setString_forType(&url_string, unsafe { NSPasteboardTypeFileURL }) {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if ext == "png"
                && let Ok(bytes) = std::fs::read(path)
            {
                item.setData_forType(&NSData::with_bytes(&bytes), unsafe { NSPasteboardTypePNG });
            }
            // TIFF is large (a phone screenshot is ~15 MB), so only for a single file.
            if paths.len() == 1
                && IMAGES.contains(&ext.as_str())
                && let Some(tiff) = NSImage::initWithContentsOfURL(NSImage::alloc(), &url)
                    .and_then(|img| img.TIFFRepresentation())
            {
                item.setData_forType(&tiff, unsafe { NSPasteboardTypeTIFF });
            }
            items.push(ProtocolObject::from_retained(item));
        }
        if items.is_empty() {
            return false;
        }
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        pb.writeObjects(&NSArray::from_retained_slice(&items))
    }

    /// Opens Finder on the files' folder with every file selected.
    pub fn reveal_all(paths: &[PathBuf]) {
        let urls: Vec<_> = paths.iter().map(|p| file_url(p)).collect();
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
    }

    fn file_url(path: &std::path::Path) -> Retained<objc2_foundation::NSURL> {
        objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
    }

    pub fn post(id: &str, title: &str, body: &str, category: &str) {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        content.setCategoryIdentifier(&NSString::from_str(category));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(id),
            &content,
            None,
        );
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, None);
    }
}

#[cfg(windows)]
mod win {
    use tauri_winrt_notification::Toast;

    use super::Target;

    const APP_ID: &str = "com.mucahitimre.kitedrop";

    /// Returns false if the toast could not be shown (caller falls back to the plugin).
    pub fn post(id: &str, title: &str, body: &str, target: &Target) -> bool {
        let mut toast = Toast::new(APP_ID).title(title).text1(body);
        toast = match target {
            Target::Files(f) if f.len() == 1 => toast
                .add_button("Open", "open")
                .add_button("Copy", "copy")
                .add_button("Show in folder", "reveal"),
            Target::Files(_) => toast
                .add_button("Copy all", "copy")
                .add_button("Show in folder", "reveal"),
            Target::Link(_) => toast
                .add_button("Open link", "open")
                .add_button("Copy", "copy"),
            Target::Text(_) => toast.add_button("Copy", "copy"),
            Target::Window => toast,
        };
        let id = id.to_owned();
        toast
            .on_activated(move |action| {
                super::perform(&id, action.as_deref().unwrap_or("default"));
                Ok(())
            })
            .show()
            .is_ok()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    /// Writes the real pasteboard, so it only runs on request:
    /// `KITEDROP_COPY_TEST=/a.png,/b.png cargo test -p kitedrop-desktop copy_file -- --ignored`
    #[test]
    #[ignore]
    fn copy_file_puts_file_and_image_on_pasteboard() {
        let path = std::env::var("KITEDROP_COPY_TEST").expect("KITEDROP_COPY_TEST");
        let paths: Vec<_> = path.split(',').map(std::path::PathBuf::from).collect();
        assert!(super::mac::copy_files(&paths));
        // A process that exits right after writing may not hand every item over (seen: later
        // items lost their file URL); the app keeps running, the test waits a moment.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

#[cfg(test)]
mod batch_tests {
    use std::path::PathBuf;

    #[test]
    fn describes_one_two_and_many_files() {
        let f = |n: &str| PathBuf::from(format!("/u/Downloads/kitedrop/2026-11-29/{n}"));
        let (t, b) = super::describe_files("iPhone", &[f("a.png")]);
        assert_eq!(t, "File from iPhone");
        assert_eq!(b, "a.png — saved to Downloads/kitedrop/2026-11-29");
        let (t, b) = super::describe_files("iPhone", &[f("a.png"), f("b.png"), f("c.png")]);
        assert_eq!(t, "3 files from iPhone");
        assert_eq!(
            b,
            "a.png and 2 more — saved to Downloads/kitedrop/2026-11-29"
        );
    }
}
