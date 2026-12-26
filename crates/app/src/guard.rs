//! Lets go of everything if the app dies or hangs with something held.
//!
//! A second copy of this program, told what's held down a line at a time. If
//! the lines stop coming while something is, or the pipe closes, it lets go.

use std::io::{BufRead, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use ce_core::Hold;

/// How often a held button is confirmed, and how long without counts as gone.
const CONFIRM: Duration = Duration::from_millis(50);
const GONE: Duration = Duration::from_millis(200);

pub struct Guard {
    child: Option<Child>,
    told: u32,
    at: Instant,
    dry: bool,
}

fn mask(held: impl Iterator<Item = Hold>) -> u32 {
    held.filter_map(|h| Hold::ALL.iter().position(|a| *a == h)).fold(0, |m, i| m | 1 << i)
}

impl Guard {
    pub fn start(dry: bool) -> Self {
        if dry {
            return Self { child: None, told: 0, at: Instant::now(), dry };
        }
        let child = std::env::current_exe().and_then(|exe| {
            let mut c = Command::new(exe);
            c.arg("--guard").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
            ce_platform::detach(&mut c);
            c.spawn()
        });
        if let Err(e) = &child {
            eprintln!("running without a guard: {e}");
        }
        Self { child: child.ok(), told: 0, at: Instant::now(), dry }
    }

    /// Call often. Says what's held when that changes, and while anything is.
    pub fn say(&mut self, held: impl Iterator<Item = Hold>) {
        let m = mask(held);
        if m == self.told && (m == 0 || self.at.elapsed() < CONFIRM) {
            return;
        }
        (self.told, self.at) = (m, Instant::now());
        let sent = self.child.as_mut().and_then(|c| c.stdin.as_mut()).is_some_and(|i| writeln!(i, "{m}").is_ok());
        if !sent && self.child.take().is_some() {
            eprintln!("the guard is gone, so starting another");
            *self = Self::start(self.dry);
        }
    }
}

/// The second copy's whole life.
pub fn run() {
    ce_platform::started();
    watch(std::io::BufReader::new(std::io::stdin()), ce_platform::release);
}

fn watch(lines: impl BufRead + Send + 'static, mut release: impl FnMut(Hold)) {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        for line in lines.lines() {
            let Ok(line) = line else { break };
            if tell.send(line.trim().parse::<u32>().unwrap_or(0)).is_err() {
                break;
            }
        }
    });
    let mut held = 0;
    loop {
        let next = if held == 0 { told.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { told.recv_timeout(GONE) };
        match next {
            Ok(m) => held = m,
            Err(why) => {
                for (_, h) in Hold::ALL.iter().enumerate().filter(|(i, _)| held & 1 << i != 0) {
                    release(*h);
                }
                held = 0;
                if why == RecvTimeoutError::Disconnected {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever `write` says to a guard over a real pipe, and what it then let
    /// go of, and when.
    fn guarded(write: impl FnOnce(std::io::PipeWriter)) -> Vec<(Hold, Duration)> {
        let (from, to) = std::io::pipe().unwrap();
        let start = Instant::now();
        let guard = std::thread::spawn(move || {
            let mut let_go = Vec::new();
            watch(std::io::BufReader::new(from), |h| let_go.push((h, start.elapsed())));
            let_go
        });
        write(to);
        guard.join().unwrap()
    }

    const BOTH: [Hold; 2] = [Hold::LeftClick, Hold::Up];

    #[test]
    fn a_dead_app_is_let_go_of_at_once() {
        let let_go = guarded(|mut to| writeln!(to, "{}", mask(BOTH.into_iter())).unwrap());
        assert_eq!(let_go.iter().map(|l| l.0).collect::<Vec<_>>(), BOTH);
        assert!(let_go[1].1 < GONE, "{let_go:?}");
    }

    #[test]
    fn a_hung_app_is_let_go_of_while_it_hangs() {
        let let_go = guarded(|mut to| {
            writeln!(to, "{}", mask(BOTH.into_iter())).unwrap();
            std::thread::sleep(Duration::from_millis(600));
        });
        assert_eq!(let_go.len(), 2, "{let_go:?}");
        // Well before the pipe closes at 600 ms, with room for a busy computer.
        assert!(let_go[1].1 < Duration::from_millis(450), "{let_go:?}");
    }

    #[test]
    fn a_long_hold_is_left_alone() {
        let let_go = guarded(|mut to| {
            for _ in 0..12 {
                writeln!(to, "{}", mask(BOTH.into_iter())).unwrap();
                std::thread::sleep(CONFIRM);
            }
            writeln!(to, "0").unwrap();
        });
        assert_eq!(let_go, []);
    }
}
