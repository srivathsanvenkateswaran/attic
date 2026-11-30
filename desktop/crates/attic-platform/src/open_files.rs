//! Files handed to Attic by another app or by the OS.
//!
//! Call [`OpenFiles::start`] first thing in `main`, before eframe is created. It reads the file and
//! folder paths in the process arguments, then either hands them to the running instance and
//! returns [`StartOutcome::Forwarded`] (main should exit), or becomes the single instance and
//! returns [`StartOutcome::Primary`]. The primary instance reads requests from
//! [`OpenFiles::receiver`] each frame and wakes egui with [`OpenFiles::set_waker`].
//!
//! Windows and Linux pass opened files as command-line arguments. LaunchServices on macOS instead
//! sends a `kAEOpenDocuments` Apple Event, which winit's event loop ignores: winit owns the
//! `NSApplicationDelegate`, so Attic cannot add its own `application:openFiles:` method there. A
//! small Objective-C class registers with `NSAppleEventManager` as the handler for `aevt`/`odoc`
//! before eframe starts, and again when AppKit finishes launching: winit's delegate would otherwise
//! replace the first registration before a first-launch event is delivered. Apple Events sent while
//! Attic is already running reach the same handler.
//!
//! On macOS the Apple Event path needs a real app bundle. To check it by hand, build the example,
//! assemble a bundle from it with the document types in `packaging/macos/Info.plist.template`,
//! register it with LaunchServices (`lsregister -f /path/to/Attic.app`), then run the example and
//! use `open -a Attic ~/Music/song.mp3` (or Finder's "Open With"). Each request prints its paths.
//! Terminal launches can be checked with `cargo run -p attic-platform --example open_files -- song.mp3`.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use interprocess::ConnectWaitMode;
use interprocess::local_socket::traits::{Listener as _, Stream as _};
use interprocess::local_socket::{ConnectOptions, ListenerOptions, Name, ToFsName as _};
use serde::{Deserialize, Serialize};

#[cfg(unix)]
use std::os::unix::fs::FileTypeExt;

#[cfg(unix)]
use interprocess::os::unix::local_socket::FilesystemUdSocket;
#[cfg(windows)]
use interprocess::os::windows::local_socket::NamedPipe;

/// A set of paths opened from outside the library, or a request to show the running app.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OpenRequest {
    /// Absolute paths to files or folders that exist at delivery time.
    pub paths: Vec<PathBuf>,
    /// Set when the running app should bring its window forward. Opening a file from another app
    /// raises the player, as it does on Android.
    pub show: bool,
}

/// What [`OpenFiles::start`] decided for this launch.
#[derive(Debug)]
pub enum StartOutcome {
    /// This process owns the socket and must run the app.
    Primary(OpenFiles),
    /// Another instance received the paths; `main` should return at once.
    Forwarded,
}

/// A failure while setting up the single-instance socket or its message.
#[derive(Debug, thiserror::Error)]
pub enum OpenFilesError {
    /// The OS could not create or connect to the local socket.
    #[error("local socket: {0}")]
    Io(#[from] io::Error),
    /// The forwarded message was not a valid `OpenRequest`.
    #[error("open request message: {0}")]
    Json(#[from] serde_json::Error),
    /// A message exceeded the size the listener accepts.
    #[error("open request is {actual} bytes, limit is {limit}")]
    TooLarge {
        /// Size the peer announced.
        actual: usize,
        /// Largest message accepted.
        limit: usize,
    },
}

type Waker = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

#[cfg(test)]
static NEXT_TEST_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
fn open_files_id() -> usize {
    NEXT_TEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The single instance's stream of open requests.
pub struct OpenFiles {
    receiver: Receiver<OpenRequest>,
    #[cfg(target_os = "macos")]
    sender: Sender<OpenRequest>,
    waker: Waker,
}

impl std::fmt::Debug for OpenFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenFiles").finish_non_exhaustive()
    }
}

impl OpenFiles {
    /// Sets up the socket, forwards this launch's paths to a running instance, or becomes primary.
    ///
    /// Call this before eframe starts. On macOS it also installs the Apple Event handler while the
    /// process is still on the main thread. `app_id` identifies the app: use the bundle id on macOS
    /// and keep it the same in every process of the app.
    pub fn start(app_id: &str) -> Result<StartOutcome, OpenFilesError> {
        let outcome = start_with_args(app_id, std::env::args_os().skip(1))?;
        #[cfg(target_os = "macos")]
        if let StartOutcome::Primary(open_files) = &outcome {
            macos::install(&open_files.sender, &open_files.waker);
        }
        Ok(outcome)
    }

    /// The channel that carries opened paths. Use `try_recv` once per frame.
    pub fn receiver(&self) -> &Receiver<OpenRequest> {
        &self.receiver
    }

    /// Returns the next pending request, if any.
    pub fn try_recv(&self) -> Option<OpenRequest> {
        self.receiver.try_recv().ok()
    }

    /// Called when a request arrives, so the app can ask egui to repaint.
    ///
    /// The callback runs on the socket thread, and on the main thread for Apple Events. Keep it
    /// cheap: a `egui::Context::request_repaint` clone is enough.
    pub fn set_waker(&self, waker: Box<dyn Fn() + Send + Sync>) {
        if let Ok(mut current) = self.waker.lock() {
            *current = Some(Arc::from(waker));
        }
    }

    /// Registers the macOS `kAEOpenDocuments` handler again once the event loop has started.
    /// AppKit installs its own delegate during `finishLaunching`, which can replace a handler
    /// registered in `main`. Other systems forward files on the command line and do nothing.
    #[cfg(target_os = "macos")]
    pub fn install_macos_handler(&self) {
        macos::install(&self.sender, &self.waker);
    }

    /// See the macOS version of this method.
    #[cfg(not(target_os = "macos"))]
    pub fn install_macos_handler(&self) {}
}

fn start_with_args<I, S>(app_id: &str, args: I) -> Result<StartOutcome, OpenFilesError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let own_paths = paths_from_args(args);
    let (sender, receiver) = crossbeam_channel::unbounded();
    let waker: Waker = Arc::new(Mutex::new(None));
    let name = socket_name(app_id)?;
    let request = OpenRequest {
        paths: own_paths.clone(),
        // A relaunch with no paths shows the app; a file opening raises the player too.
        show: true,
    };

    match forward(&name, &request) {
        Ok(()) => return Ok(StartOutcome::Forwarded),
        Err(error) => log::debug!("no running Attic to forward to: {error}"),
    }

    #[cfg(unix)]
    remove_stale_socket(&socket_path(app_id));

    let listener = match ListenerOptions::new().name(name.clone()).create_sync() {
        Ok(listener) => listener,
        Err(error) if listener_conflict(&error, cfg!(windows)) => {
            // Another process bound the name while we were checking for a stale socket. On Windows
            // that can be ERROR_ACCESS_DENIED instead of AddrInUse. Keep trying to forward until
            // the other process has had time to start listening; never become a second primary
            // while the name is taken.
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                if forward(&name, &request).is_ok() {
                    return Ok(StartOutcome::Forwarded);
                }
                if Instant::now() >= deadline {
                    return Err(error.into());
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
        Err(error) => return Err(error.into()),
    };

    if !own_paths.is_empty() {
        let _ = sender.send(OpenRequest {
            paths: own_paths,
            show: true,
        });
    }

    let listener_waker = Arc::clone(&waker);
    let listener_sender = sender.clone();
    thread::Builder::new()
        .name("attic-open-files".into())
        .spawn(move || listen(listener, listener_sender, listener_waker))?;

    Ok(StartOutcome::Primary(OpenFiles {
        receiver,
        #[cfg(target_os = "macos")]
        sender,
        waker,
    }))
}

/// Keeps existing files and folders, resolves them against the working directory, and drops flags.
fn paths_from_args<I, S>(args: I) -> Vec<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut args = args.into_iter().map(|arg| arg.as_ref().to_os_string());
    let mut paths = Vec::new();
    let mut seen = HashSet::new();

    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        if text.starts_with('-') {
            // Attic's own launch arguments take a value unless written as --attic-thing=value.
            if text.starts_with("--attic-") && !text.contains('=') {
                let _ = args.next();
            }
            continue;
        }
        if let Some(path) = usable_path(&arg)
            && seen.insert(path.clone())
        {
            paths.push(path);
        }
    }
    paths
}

fn usable_path(path: &OsStr) -> Option<PathBuf> {
    let canonical = dunce::canonicalize(Path::new(path)).ok()?;
    let metadata = fs::metadata(&canonical).ok()?;
    (metadata.is_file() || metadata.is_dir()).then_some(canonical)
}

/// Whether a listener creation error means another instance owns the name. Windows reports an
/// access denied error where Unix reports AddrInUse.
fn listener_conflict(error: &io::Error, windows: bool) -> bool {
    match error.kind() {
        io::ErrorKind::AddrInUse => true,
        io::ErrorKind::PermissionDenied => windows,
        _ => false,
    }
}

fn deliver(sender: &Sender<OpenRequest>, waker: &Waker, request: OpenRequest) {
    let paths: Vec<PathBuf> = request
        .paths
        .iter()
        .filter_map(|path| usable_path(path.as_os_str()))
        .collect();
    if paths.is_empty() && !request.show {
        return;
    }
    if sender
        .send(OpenRequest {
            paths,
            show: request.show,
        })
        .is_ok()
    {
        wake(waker);
    }
}

fn wake(waker: &Waker) {
    let callback = waker.lock().ok().and_then(|guard| guard.clone());
    if let Some(callback) = callback {
        callback();
    }
}

/// FNV-1a, the same hash used for volume ids in the library. `DefaultHasher` can change between
/// Rust versions, which would split running apps after an update.
fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x100_0000_01b3;
    let mut hash = OFFSET;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

fn hash_prefix(app_id: &str) -> String {
    let mut hash = fnv1a_bytes(app_id.as_bytes());
    // Keep two accounts on one machine from sharing a socket name.
    let home = directories::BaseDirs::new()
        .map(|dirs| dirs.home_dir().as_os_str().to_os_string())
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|home| home.to_os_string())
        })
        .unwrap_or_default();
    hash = fnv1a_bytes(&[hash.to_le_bytes().as_slice(), home.as_encoded_bytes()].concat());
    format!("{hash:016x}")
}

#[cfg(unix)]
fn socket_dir(home_override: Option<&OsStr>) -> PathBuf {
    match home_override {
        Some(root) if !root.is_empty() => {
            // A screenshot run with its own ATTIC_HOME must not forward to the real app.
            let root = PathBuf::from(root);
            let _ = fs::create_dir_all(&root);
            root
        }
        _ => directories::BaseDirs::new()
            .and_then(|dirs| dirs.runtime_dir().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir),
    }
}

#[cfg(unix)]
fn socket_path(app_id: &str) -> PathBuf {
    #[cfg(target_os = "linux")]
    let home_override = std::env::var_os(crate::paths::HOME_OVERRIDE);
    #[cfg(not(target_os = "linux"))]
    let home_override: Option<std::ffi::OsString> = None;
    let dir = socket_dir(home_override.as_deref());
    dir.join(format!("attic-{}.sock", hash_prefix(app_id)))
}

fn socket_name(app_id: &str) -> Result<Name<'static>, OpenFilesError> {
    #[cfg(unix)]
    {
        socket_path(app_id)
            .to_fs_name::<FilesystemUdSocket>()
            .map_err(OpenFilesError::Io)
    }
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\attic-{}", hash_prefix(app_id))
            .to_fs_name::<NamedPipe>()
            .map_err(OpenFilesError::Io)
    }
}

#[cfg(unix)]
fn remove_stale_socket(path: &Path) {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_socket() => {
            if let Err(error) = fs::remove_file(path) {
                log::warn!("cannot remove stale socket {}: {error}", path.display());
            }
        }
        Ok(_) => log::warn!("not removing non-socket at {}", path.display()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => log::warn!("cannot check socket {}: {error}", path.display()),
    }
}

const MAX_MESSAGE: usize = 1 << 20;

fn encode(request: &OpenRequest) -> Result<Vec<u8>, OpenFilesError> {
    let json = serde_json::to_vec(request)?;
    let length = u32::try_from(json.len()).map_err(|_| OpenFilesError::TooLarge {
        actual: json.len(),
        limit: MAX_MESSAGE,
    })?;
    let mut bytes = Vec::with_capacity(4 + json.len());
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.extend_from_slice(&json);
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<OpenRequest, OpenFilesError> {
    Ok(serde_json::from_slice(bytes)?)
}

fn read_request(
    stream: &mut interprocess::local_socket::Stream,
) -> Result<OpenRequest, OpenFilesError> {
    // Some Unixes refuse SO_RCVTIMEO on local sockets; the payload length still caps allocation.
    let _ = stream.set_recv_timeout(Some(Duration::from_secs(2)));
    let mut prefix = [0u8; 4];
    stream.read_exact(&mut prefix)?;
    let length = u32::from_le_bytes(prefix) as usize;
    if length > MAX_MESSAGE {
        return Err(OpenFilesError::TooLarge {
            actual: length,
            limit: MAX_MESSAGE,
        });
    }
    let mut bytes = vec![0u8; length];
    stream.read_exact(&mut bytes)?;
    decode(&bytes)
}

fn forward(name: &Name<'_>, request: &OpenRequest) -> Result<(), OpenFilesError> {
    let bytes = encode(request)?;
    let mut stream = ConnectOptions::new()
        .name(name.clone())
        .wait_mode(ConnectWaitMode::Timeout(Duration::from_millis(300)))
        .connect_sync()?;
    let _ = stream.set_send_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_recv_timeout(Some(Duration::from_secs(2)));
    #[cfg(windows)]
    {
        // The primary may be minimized; let it take the foreground when it handles this request.
        use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
        // SAFETY: AllowSetForegroundWindow takes no pointers and ASFW_ANY is the documented value.
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    }
    stream.write_all(&bytes)?;
    // On Windows an unflushed pipe is abandoned when this process exits; wait for the primary's
    // acknowledgement before returning so the request is known to have been decoded.
    let mut ack = [0u8; 1];
    stream.read_exact(&mut ack)?;
    Ok(())
}

fn listen(
    listener: interprocess::local_socket::Listener,
    sender: Sender<OpenRequest>,
    waker: Waker,
) {
    loop {
        match listener.accept() {
            Ok(mut stream) => match read_request(&mut stream) {
                Ok(request) => {
                    let _ = stream.write_all(&[1]);
                    let _ = stream.flush();
                    deliver(&sender, &waker, request);
                }
                Err(error) => log::warn!("bad open request from another instance: {error}"),
            },
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => {
                log::warn!("open-files listener: {error}");
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;
    use std::sync::Arc;

    use crossbeam_channel::Sender;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{AnyThread, DefinedClass, define_class, msg_send, sel};
    use objc2_app_kit::{NSApplication, NSApplicationWillFinishLaunchingNotification};
    use objc2_foundation::{
        MainThreadMarker, NSAppleEventDescriptor, NSAppleEventManager, NSNotificationCenter,
        NSObject, NSObjectProtocol,
    };

    use super::{OpenRequest, Waker, deliver};

    // FourCC values: kCoreEventClass 'aevt', kAEOpenDocuments 'odoc', keyDirectObject '----'.
    const CORE_EVENT_CLASS: u32 = 0x6165_7674;
    const OPEN_DOCUMENTS: u32 = 0x6f64_6f63;
    const DIRECT_OBJECT: u32 = 0x2d2d_2d2d;

    struct HandlerIvars {
        sender: Sender<OpenRequest>,
        waker: Waker,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and the ivars have no Drop impl.
        #[unsafe(super(NSObject))]
        #[name = "AtticOpenDocumentsHandler"]
        #[ivars = HandlerIvars]
        struct OpenDocumentsHandler;

        // SAFETY: NSObjectProtocol has no requirements beyond being an NSObject.
        unsafe impl NSObjectProtocol for OpenDocumentsHandler {}

        impl OpenDocumentsHandler {
            // SAFETY: `handleOpenDocumentsEvent:withReplyEvent:` is the two-argument signature
            // NSAppleEventManager calls for the registered event.
            #[unsafe(method(handleOpenDocumentsEvent:withReplyEvent:))]
            fn handle_open_documents_event(
                &self,
                event: &NSAppleEventDescriptor,
                _reply: &NSAppleEventDescriptor,
            ) {
                let mut paths = Vec::new();
                if let Some(list) = event.paramDescriptorForKeyword(DIRECT_OBJECT) {
                    // Apple Event lists are indexed from 1, not from 0.
                    for index in 1..=list.numberOfItems() {
                        let Some(descriptor) = list.descriptorAtIndex(index) else {
                            continue;
                        };
                        let Some(url) = descriptor.fileURLValue() else {
                            continue;
                        };
                        let Some(path) = url.path() else {
                            continue;
                        };
                        paths.push(PathBuf::from(path.to_string()));
                    }
                }
                let ivars = self.ivars();
                deliver(
                    &ivars.sender,
                    &ivars.waker,
                    OpenRequest {
                        paths,
                        show: true,
                    },
                );
            }

            // AppKit installs its own Open Documents handler while the application finishes
            // launching. Re-register at that point, before queued events are delivered.
            #[unsafe(method(registerForOpenDocumentsAgain))]
            fn register_for_open_documents_again(&self) {
                let ivars = self.ivars();
                set_handler(&ivars.sender, &ivars.waker);
            }
        }
    );

    impl OpenDocumentsHandler {
        fn new(sender: Sender<OpenRequest>, waker: Waker) -> Retained<Self> {
            let this = Self::alloc().set_ivars(HandlerIvars { sender, waker });
            // SAFETY: NSObject's `init` has the signature objc2 expects.
            unsafe { msg_send![super(this), init] }
        }
    }

    pub(super) fn install(sender: &Sender<OpenRequest>, waker: &Waker) {
        let Some(mtm) = MainThreadMarker::new() else {
            log::warn!("cannot install the Open Documents handler off the main thread");
            return;
        };
        // Create the process-wide NSApplication now; winit reuses it when eframe starts.
        let _app = NSApplication::sharedApplication(mtm);
        set_handler(sender, waker);

        let handler = OpenDocumentsHandler::new(sender.clone(), Arc::clone(waker));
        // SAFETY: the observer is a real Objective-C object and the selector names the method
        // defined above, which takes no arguments.
        unsafe {
            let observer: Retained<AnyObject> = Retained::cast_unchecked(handler);
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &observer,
                sel!(registerForOpenDocumentsAgain),
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
            );
            // Neither the notification centre nor the event manager retains its handler.
            std::mem::forget(observer);
        }
    }

    fn set_handler(sender: &Sender<OpenRequest>, waker: &Waker) {
        let handler = OpenDocumentsHandler::new(sender.clone(), Arc::clone(waker));
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: the handler is a real Objective-C object and the selector names the method
        // defined above, with the two arguments NSAppleEventManager passes.
        unsafe {
            // SAFETY: every Objective-C object can be viewed as AnyObject; the cast keeps the
            // single +1 retain count from `new`.
            let handler: Retained<AnyObject> = Retained::cast_unchecked(handler);
            manager.setEventHandler_andSelector_forEventClass_andEventID(
                &handler,
                sel!(handleOpenDocumentsEvent:withReplyEvent:),
                CORE_EVENT_CLASS,
                OPEN_DOCUMENTS,
            );
            std::mem::forget(handler);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    use std::io;

    #[cfg(unix)]
    use super::socket_dir;
    use super::{
        OpenRequest, StartOutcome, decode, encode, fnv1a_bytes, listener_conflict, open_files_id,
        paths_from_args,
    };

    fn unique_id(label: &str) -> String {
        format!(
            "app.attic.test.{}.{}.{}",
            label,
            std::process::id(),
            open_files_id()
        )
    }

    fn song(dir: &Path) -> PathBuf {
        let path = dir.join("song.mp3");
        fs::write(&path, b"not really audio").unwrap();
        path
    }

    #[test]
    fn parses_paths_and_skips_flags() {
        let dir = tempfile::tempdir().unwrap();
        let file = song(dir.path());
        let folder = dir.path().join("Music");
        fs::create_dir(&folder).unwrap();
        let missing = dir.path().join("gone.mp3");

        let args: Vec<OsString> = [
            OsString::from("--attic-log-level"),
            OsString::from("debug"),
            OsString::from("-v"),
            OsString::from("--attic-socket=/tmp/other"),
            OsString::from("--other-flag"),
            file.as_os_str().to_os_string(),
            missing.as_os_str().to_os_string(),
            folder.as_os_str().to_os_string(),
            file.as_os_str().to_os_string(),
        ]
        .to_vec();
        let paths = paths_from_args(args);
        assert_eq!(
            paths,
            vec![
                dunce::canonicalize(&file).unwrap(),
                dunce::canonicalize(&folder).unwrap(),
            ]
        );
    }

    #[test]
    fn resolves_paths_relative_to_the_working_directory() {
        let cwd = std::env::current_dir().unwrap();
        assert!(cwd.join("Cargo.toml").is_file());
        let paths = paths_from_args([OsString::from("Cargo.toml")]);
        assert_eq!(
            paths,
            vec![dunce::canonicalize(cwd.join("Cargo.toml")).unwrap()]
        );
    }

    #[test]
    fn fnv1a_matches_known_vectors() {
        assert_eq!(fnv1a_bytes(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_bytes(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_bytes(b"hello"), 0xa430_d846_80aa_bd0b);
    }

    #[test]
    fn only_a_windows_race_treats_permission_denied_as_a_conflict() {
        let in_use = io::Error::from(io::ErrorKind::AddrInUse);
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(listener_conflict(&in_use, true));
        assert!(listener_conflict(&denied, true));
        assert!(!listener_conflict(&denied, false));
        assert!(!listener_conflict(
            &io::Error::from(io::ErrorKind::NotFound),
            true
        ));
    }

    #[cfg(unix)]
    #[test]
    fn socket_dir_honours_att_home() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            socket_dir(Some(root.path().as_os_str())),
            root.path().to_path_buf()
        );
    }

    #[test]
    fn json_message_round_trip() {
        let request = OpenRequest {
            paths: vec![
                PathBuf::from("/tmp/Songs/one.flac"),
                PathBuf::from("/tmp/Songs/切换到中文.mp3"),
            ],
            show: true,
        };
        let bytes = encode(&request).unwrap();
        let length = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(length, bytes.len() - 4);
        assert_eq!(decode(&bytes[4..]).unwrap(), request);
    }

    #[test]
    fn second_instance_forwards_to_first_and_wakes_it() {
        let id = unique_id("forward");
        let first = match super::start_with_args(&id, std::iter::empty::<OsString>()).unwrap() {
            StartOutcome::Primary(instance) => instance,
            StartOutcome::Forwarded => panic!("first instance must be primary"),
        };
        let woken = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&woken);
        first.set_waker(Box::new(move || flag.store(true, Ordering::SeqCst)));

        let dir = tempfile::tempdir().unwrap();
        let file = song(dir.path());
        let outcome = super::start_with_args(
            &id,
            [
                OsString::from("--attic-thing"),
                OsString::from("value"),
                file.as_os_str().to_os_string(),
            ],
        )
        .unwrap();
        assert!(matches!(outcome, StartOutcome::Forwarded));

        let request = first
            .receiver()
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        assert_eq!(
            request,
            OpenRequest {
                paths: vec![dunce::canonicalize(&file).unwrap()],
                show: true,
            }
        );
        for _ in 0..50 {
            if woken.load(Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(woken.load(Ordering::SeqCst), "waker was not called");
    }

    #[test]
    fn relaunch_without_paths_sends_a_show_request() {
        let id = unique_id("show");
        let first = match super::start_with_args(&id, std::iter::empty::<OsString>()).unwrap() {
            StartOutcome::Primary(instance) => instance,
            StartOutcome::Forwarded => panic!("first instance must be primary"),
        };
        let outcome = super::start_with_args(&id, std::iter::empty::<OsString>()).unwrap();
        assert!(matches!(outcome, StartOutcome::Forwarded));

        let request = first
            .receiver()
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        assert_eq!(
            request,
            OpenRequest {
                paths: vec![],
                show: true
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn recovers_from_a_stale_socket_file() {
        let id = unique_id("stale");
        let path = super::socket_path(&id);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let stale = std::os::unix::net::UnixListener::bind(&path).unwrap();
        drop(stale);
        assert!(path.exists());

        let first = match super::start_with_args(&id, std::iter::empty::<OsString>()).unwrap() {
            StartOutcome::Primary(instance) => instance,
            StartOutcome::Forwarded => panic!("stale socket must not look like a running app"),
        };

        let dir = tempfile::tempdir().unwrap();
        let file = song(dir.path());
        let outcome = super::start_with_args(&id, [file.as_os_str().to_os_string()]).unwrap();
        assert!(matches!(outcome, StartOutcome::Forwarded));
        let request = first
            .receiver()
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        assert_eq!(
            request,
            OpenRequest {
                paths: vec![fs::canonicalize(&file).unwrap()],
                show: true,
            }
        );
    }
}
