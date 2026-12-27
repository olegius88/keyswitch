//! Whether a program in a terminal waits for a password. A terminal shows nothing of one, and neither AT-SPI nor the window
//! says so: `gfhjkm` typed at `su` was sent as `пароль`, and nobody could see why it was refused. The terminal driver knows:
//! such a prompt turns the echo off and still reads a line, where a shell, an editor or a pager reads key by key.

#![expect(unsafe_code, reason = "the settings of a terminal are asked of the C library")]
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::Path;

use crate::constants::{MAX_PROCESS_ANCESTOR_DEPTH, TERMINALS_FOLDER};

/// What `/proc/<pid>/stat` says of a process: its parent and its terminal, as `st_rdev` numbers one (0 for none).
fn parent_and_terminal(process: u32) -> Option<(u32, u64)> {
    let line = std::fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    // The name in brackets may hold spaces and brackets of its own; behind it stand the state, the parent, the group, the
    // session and the terminal.
    let mut fields = line.rsplit_once(')')?.1.split_whitespace().skip(1);
    Some((fields.next()?.parse().ok()?, fields.nth(2)?.parse().ok()?))
}

/// The settings of a terminal, None for one that is gone or is another user's.
fn local_modes(terminal: &File) -> Option<libc::tcflag_t> {
    // SAFETY: `termios` is a C struct of integers; all-zero is a valid value of it.
    let mut settings: libc::termios = unsafe { std::mem::zeroed() };
    // SAFETY: the descriptor is open for the length of the call, which writes only into `settings`.
    (unsafe { libc::tcgetattr(terminal.as_raw_fd(), &raw mut settings) } == 0).then_some(settings.c_lflag)
}

/// The echo is off, and the line is read whole (`getpass`, `su`, `ssh`, `read -s`) or its end alone is shown (`sudo` of Ubuntu,
/// which reads key by key to show stars).
const fn hides_a_line(modes: libc::tcflag_t) -> bool {
    modes & libc::ECHO == 0 && modes & (libc::ICANON | libc::ECHONL) != 0
}

/// The terminals of this user where a password is asked for now. Opening one neither waits nor makes it this process's own.
fn prompts() -> Vec<u64> {
    let Ok(entries) = std::fs::read_dir(TERMINALS_FOLDER) else { return Vec::new() };
    let asks = |path: &Path| {
        let terminal = OpenOptions::new().read(true).custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK).open(path).ok()?;
        local_modes(&terminal).filter(|modes| hides_a_line(*modes))?;
        terminal.metadata().ok().map(|about| about.rdev())
    };
    // `ptmx` beside them makes a new terminal when it is opened.
    entries.flatten().filter(|entry| entry.file_name().to_string_lossy().parse::<u32>().is_ok()).filter_map(|entry| asks(&entry.path())).collect()
}

/// Whether a program run in the window of `process` waits for a password: one on a terminal that asks for it, started by that
/// process or by one it started. The programs are looked through only while some terminal asks.
#[must_use]
pub fn password_asked_in(process: u32) -> bool {
    let prompts = prompts();
    if process == 0 || prompts.is_empty() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir("/proc") else { return false };
    entries.flatten().filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok()).any(|program| {
        parent_and_terminal(program).is_some_and(|(_, terminal)| prompts.contains(&terminal))
            && std::iter::successors(Some(program), |program| parent_and_terminal(*program).map(|(parent, _)| parent)).take(MAX_PROCESS_ANCESTOR_DEPTH).any(|ancestor| ancestor == process)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    #[test]
    fn a_prompt_reads_a_line_and_shows_nothing_of_it() {
        assert!(hides_a_line(libc::ICANON) && hides_a_line(libc::ECHONL));
        // An ordinary line, a shell or an editor, and one that shows what it reads key by key.
        assert!(!hides_a_line(libc::ICANON | libc::ECHO) && !hides_a_line(0) && !hides_a_line(libc::ECHO | libc::ECHONL));
    }

    /// `script` runs its command on a terminal of its own, as a terminal window does.
    #[test]
    fn a_password_is_asked_for_in_the_window_of_the_terminal_it_is_typed_in() {
        for (modes, asked) in [("-echo", true), ("-echo -icanon", false), ("echo", false)] {
            let command = format!("stty {modes}; echo ready; sleep 30");
            let mut window = Command::new("script").args(["-qec", &command, "/dev/null"]).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().expect("script");
            let mut line = [0; 5];
            std::io::Read::read_exact(window.stdout.as_mut().expect("piped"), &mut line).expect("the prompt stands");
            let deadline = Instant::now() + Duration::from_secs(5);
            while asked && !password_asked_in(window.id()) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(password_asked_in(window.id()), asked, "{modes}");
            // Whose window is not known, or another program's.
            assert!(!password_asked_in(0));
            window.kill().expect("running");
            window.wait().expect("ended");
        }
        assert_eq!(parent_and_terminal(u32::MAX), None);
    }
}
