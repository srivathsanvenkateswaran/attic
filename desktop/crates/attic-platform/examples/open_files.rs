//! Prints every file-open request the platform layer delivers.
//!
//! Run directly with `cargo run -p attic-platform --example open_files -- ~/Music/song.mp3` to
//! check argument forwarding. For Apple Events, copy this binary into a `.app` bundle with the
//! document types from `packaging/macos/Info.plist.template`, register the bundle, then use
//! `open -a <bundle name> ~/Music/song.mp3`. A second launch of the example forwards its paths to
//! the first and exits.

use std::io::Write;

use attic_platform::open_files::{OpenFiles, StartOutcome};

fn main() {
    let _ = env_logger::try_init();
    match OpenFiles::start("app.attic.desktop.open-files-example") {
        Ok(StartOutcome::Forwarded) => {
            println!("forwarded this launch's paths to the running instance");
        }
        Ok(StartOutcome::Primary(open_files)) => {
            open_files.set_waker(Box::new(|| println!("wake requested")));
            println!("waiting for opened files");
            for request in open_files.receiver().iter() {
                for path in &request.paths {
                    println!("open: {}", path.display());
                }
                let _ = std::io::stdout().flush();
            }
        }
        Err(error) => eprintln!("could not start open-files: {error}"),
    }
}
