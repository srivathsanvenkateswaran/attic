//! Spawning short-lived helper processes without leaving zombies behind.

#[cfg(not(target_os = "windows"))]
use std::io;
#[cfg(not(target_os = "windows"))]
use std::process::{Command, ExitStatus};

/// Starts `command` and waits for it on this thread. Helpers run on a worker thread, so waiting
/// here reaps the child instead of leaving a zombie until the app exits.
#[cfg(not(target_os = "windows"))]
pub(crate) fn spawn_and_wait(command: &mut Command) -> io::Result<ExitStatus> {
    let mut child = command.spawn()?;
    child.wait()
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::process::Command;

    use super::spawn_and_wait;

    #[test]
    fn a_finished_helper_is_reaped() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(format!("echo $$ > {}; exec true", pid_file.display()));

        assert!(spawn_and_wait(&mut command).unwrap().success());

        let pid: i32 = fs::read_to_string(pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut status = 0;
        // SAFETY: pid names the child just waited for, and status is a valid out parameter.
        let result = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
        assert_eq!(result, -1, "the child is still waitable");
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
    }
}
