//! CPU priority for long background jobs such as song analysis.
//!
//! Call [`lower_current_thread_priority`] once at the start of a worker thread. `Normal` leaves the
//! thread as it was; it does not undo an earlier call. Every call is best effort: a refused change
//! only leaves the worker at its usual priority.

/// How much CPU a worker thread may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    /// Run behind playback and drawing.
    Background,
    /// Leave the thread at its inherited priority.
    Normal,
}

/// Lowers the calling thread's priority. Safe to call more than once; failures are ignored.
pub fn lower_current_thread_priority(level: Priority) {
    let _ = level;
    #[cfg(target_os = "macos")]
    apply_macos(level);
    #[cfg(target_os = "windows")]
    apply_windows(level);
    #[cfg(target_os = "linux")]
    apply_linux(level);
}

#[cfg(target_os = "macos")]
fn apply_macos(level: Priority) {
    if level == Priority::Background {
        // Utility QoS keeps decoding and the model behind playback and drawing.
        // SAFETY: pthread accepts a QoS class for the calling thread.
        unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
    }
}

#[cfg(target_os = "windows")]
fn apply_windows(level: Priority) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        THREAD_PRIORITY_BELOW_NORMAL,
    };

    if level != Priority::Background {
        return;
    }
    // SAFETY: GetCurrentThread returns a pseudo-handle valid for this call.
    let thread = unsafe { GetCurrentThread() };
    // Background mode suits a long analysis run: Windows lowers both CPU and disk I/O priority and
    // eases off when the machine is busy, so playback and drawing stay responsive without the
    // worker being starved. A plain BELOW_NORMAL would leave I/O at full priority and let analysis
    // compete with the UI for the disk.
    // SAFETY: the pseudo-handle stays valid for the duration of the call.
    if unsafe { SetThreadPriority(thread, THREAD_MODE_BACKGROUND_BEGIN) } != 0 {
        return;
    }
    // A thread already in background mode can refuse the begin call. One step down still helps.
    // SAFETY: as above.
    unsafe { SetThreadPriority(thread, THREAD_PRIORITY_BELOW_NORMAL) };
}

#[cfg(target_os = "linux")]
fn apply_linux(level: Priority) {
    if level == Priority::Background {
        // Nice 10 keeps the worker runnable on a loaded machine, unlike a large nice value.
        // SAFETY: with PRIO_PROCESS and who 0, setpriority lowers the calling thread. Linux keeps
        // nice values per thread.
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
    }
}
