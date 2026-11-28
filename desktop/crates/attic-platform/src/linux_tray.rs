//! GTK's event loop for the Linux tray icon.
//!
//! winit drives its own event loop and never pumps GTK, so tray-icon's AppIndicator backend would
//! otherwise never see a click. This starts a second loop on a dedicated thread. The GTK objects
//! are created on the main thread by [`crate::tray::Tray::new`]; GTK is not thread-safe, so this
//! arrangement needs a real Linux desktop to confirm and may have to move into the main loop.

use std::sync::Once;
use std::thread;
use std::time::Duration;

static STARTED: Once = Once::new();

/// Starts the GTK loop once. Safe to call before creating a tray icon.
pub fn ensure_gtk_loop() {
    STARTED.call_once(|| {
        let started = thread::Builder::new()
            .name("attic-gtk-tray".to_owned())
            .spawn(|| {
                if let Err(error) = gtk::init() {
                    log::warn!("cannot initialize GTK for the tray: {error}");
                    return;
                }
                loop {
                    while gtk::events_pending() {
                        gtk::main_iteration_do(false);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            });
        if let Err(error) = started {
            log::warn!("cannot start the GTK tray loop: {error}");
        }
    });
}
