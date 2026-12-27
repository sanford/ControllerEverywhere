//! Keeps the app up to date by itself.
//!
//! It looks for a newer release soon after it starts and every few hours, unless
//! that's turned off in settings. What it finds is downloaded, and has to be
//! signed by Awesome Machinery and say it's the newer version. It's then put in
//! place once nobody has used the controller for a while.
//!
//! Nothing else would start the app again if a new version couldn't run, and some
//! people can't start it without a controller. So the version being replaced is
//! copied, and the copy does the work: it has Velopack's updater put the new one in
//! place, starts it, and waits for it to say it's well. If it doesn't, the
//! copy puts the old version back.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::store::Chosen;

const FROM: &str = "https://github.com/sanford/ControllerEverywhere/releases";
const NOW: &str = env!("CARGO_PKG_VERSION");
/// What the copy is started with.
pub const UPDATING: &str = "--updating";
pub const VERSION: &str = "--version";

/// After it starts, and then how often.
const FIRST: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How long a new version runs before it's well, and how long it has to.
const WELL: Duration = Duration::from_secs(30);
const TO_BE_WELL: Duration = Duration::from_secs(120);
/// Before a version that wouldn't go in, or wouldn't run, is left alone.
const TRIES: u32 = 2;
/// More than this isn't one of ours.
const MOST: u64 = 300 << 20;

/// In our folder: the version being tried, until it says it's well.
const TRYING: &str = "update-trying";
/// The version that failed, and how many times.
const FAILED: &str = "update-failed";
const LOG: &str = "update.log";
/// What's downloaded, and the version being replaced. Neither's name ends in
/// .app, so macOS doesn't take the copy for the app.
const NEW: &str = "update-new";
const OLD: &str = "update-old";

/// `updates.json`, beside the newest release's downloads.
#[derive(Debug, Deserialize)]
struct Release {
    version: String,
    mac: Option<Package>,
    windows: Option<Package>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Package {
    name: String,
    size: u64,
}

/// Three numbers, as all of our versions are.
fn number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

fn newer(a: &str, b: &str) -> bool {
    matches!((number(a), number(b)), (Some(a), Some(b)) if a > b)
}

impl Release {
    /// The package for this computer, if it's newer than this version.
    fn wanted(json: &[u8]) -> Result<Option<(String, Package)>, String> {
        let release: Release = serde_json::from_slice(json).map_err(|e| format!("updates.json: {e}"))?;
        if number(&release.version).is_none() {
            return Err("updates.json has no version".into());
        }
        let package = if cfg!(windows) { release.windows } else { release.mac };
        let Some(package) = package.filter(|_| newer(&release.version, NOW)) else { return Ok(None) };
        // It goes in an address and names a file.
        let plain = package.name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) && package.name.ends_with(".nupkg");
        if !plain || package.size > MOST {
            return Err("updates.json names something that isn't a package of ours".into());
        }
        Ok(Some((release.version, package)))
    }
}

/// An app that Velopack's updater can replace: not one that was just built.
#[derive(Clone)]
struct Place {
    /// `ControllerEverywhere.app`, or Windows' `current` folder.
    live: PathBuf,
    updater: PathBuf,
}

/// The program inside `live`, or inside a copy of it.
fn program(live: &Path) -> PathBuf {
    live.join(if cfg!(windows) { "ControllerEverywhere.exe" } else { "Contents/MacOS/ControllerEverywhere" })
}

impl Place {
    fn of(live: &Path) -> Option<Self> {
        let updater = if cfg!(windows) { live.parent()?.join("Update.exe") } else { live.join("Contents/MacOS/UpdateMac") };
        (updater.is_file() && program(live).is_file()).then(|| Self { live: live.into(), updater })
    }

    fn ours() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let up = if cfg!(windows) { 1 } else { 3 };
        let live = exe.ancestors().nth(up)?;
        let named = if cfg!(windows) { live.file_name()? == "current" } else { live.extension()? == "app" };
        Self::of(live).filter(|_| named)
    }

    /// Otherwise the updater asks for an administrator's password, when there may
    /// be nobody there to give it.
    fn writable(&self) -> bool {
        let into = |folder: &Path| {
            let probe = folder.join(format!(".ce-{}", std::process::id()));
            std::fs::create_dir(&probe).and_then(|()| std::fs::remove_dir(&probe)).is_ok()
        };
        // Inside a signed app nothing is ever written, so only whose it is counts.
        self.live.parent().is_some_and(into) && (cfg!(windows) || owned(&self.live))
    }
}

#[cfg(unix)]
fn owned(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let home = std::env::var_os("HOME").and_then(|h| std::fs::metadata(h).ok());
    // The updater unpacks beneath the home folder, and moves it from there.
    matches!((std::fs::metadata(path), home), (Ok(p), Some(h)) if p.uid() == h.uid() && p.dev() == h.dev())
}

#[cfg(not(unix))]
fn owned(_: &Path) -> bool {
    true
}

/// To try it out with no real release, in debug builds only: a folder to update
/// from, with no waiting, and nothing sent to the computer. `CE_UPDATE_UNSIGNED` lets in what isn't signed.
pub fn trying_out() -> Option<PathBuf> {
    if cfg!(debug_assertions) { std::env::var_os("CE_UPDATE_FROM").map(PathBuf::from) } else { None }
}

fn wait(usual: Duration) -> Duration {
    if trying_out().is_some() { usual.min(Duration::from_secs(3)) } else { usual }
}

fn note(folder: &Path, what: &str) {
    let path = folder.join(LOG);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 100_000) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(path) {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "{at} {what}");
    }
}

fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    ce_platform::detach(&mut c);
    c
}

/// A program that comes with the system, never one found on the PATH.
fn system(mac: &str, windows: &str) -> PathBuf {
    if cfg!(windows) { std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), PathBuf::from).join("System32").join(windows) } else { mac.into() }
}

fn ran(c: &mut Command, what: &str) -> Result<(), String> {
    match c.stderr(Stdio::piped()).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!("{what}: {} {}", o.status, String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => Err(format!("{what}: {e}")),
    }
}

/// `from` is what follows the releases' address.
fn fetch(from: &str, to: &Path, most: u64) -> Result<(), String> {
    if let Some(folder) = trying_out() {
        return std::fs::copy(folder.join(from.rsplit('/').next().unwrap_or_default()), to).map(|_| ()).map_err(|e| e.to_string());
    }
    let mut c = quiet(system("/usr/bin/curl", "curl.exe"));
    // -q first: nobody's own settings for curl.
    c.args(["-q", "--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "30", "--max-time", "3600", "--max-filesize", &most.to_string(), "--user-agent", "ControllerEverywhere", "--output"]);
    ran(c.arg(to).arg(format!("{FROM}/{from}")), "downloading")
}

fn fresh(folder: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(folder);
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))
}

/// What's inside must be ours, whole, and the version it's meant to be.
fn check(package: &Path, version: &str, folder: &Path) -> Result<(), String> {
    let inside = folder.join("inside");
    fresh(&inside)?;
    if cfg!(windows) {
        ran(quiet(system("", "tar.exe")).arg("-xf").arg(package).arg("-C").arg(&inside), "unpacking")?;
    } else {
        ran(quiet("/usr/bin/ditto").args(["-x", "-k"]).arg(package).arg(&inside), "unpacking")?;
        as_the_updater_does(&inside).map_err(|e| format!("unpacking: {e}"))?;
    }
    let app = inside.join("lib/app");
    if !(cfg!(debug_assertions) && std::env::var_os("CE_UPDATE_UNSIGNED").is_some()) {
        if cfg!(windows) { every_program_signed(&inside)? } else { ce_platform::check_signed(&app)? }
    }
    if says(&app).as_deref() != Some(version) {
        return Err(format!("the program inside isn't version {version}"));
    }
    let _ = std::fs::remove_dir_all(inside);
    Ok(())
}

/// A package has links as files that say where to, and doesn't say which files are
/// programs. The updater makes the links, and lets every file be run. This does the
/// same, to check just what will be put in place.
#[cfg(unix)]
fn as_the_updater_does(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            as_the_updater_does(&path)?;
        } else if let Some(link) = path.to_str().and_then(|p| p.strip_suffix(".__symlink")) {
            let to = std::fs::read_to_string(&path)?;
            std::fs::remove_file(&path)?;
            symlink(to.trim(), link)?;
        } else if entry.file_type()?.is_file() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn as_the_updater_does(_: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Windows runs whatever programs and libraries lie beside ours, so each has to
/// be signed. It goes by what they are, whatever they're called.
fn every_program_signed(folder: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            every_program_signed(&path)?;
            continue;
        }
        let mut start = Vec::new();
        std::fs::File::open(&path).and_then(|f| f.take(2).read_to_end(&mut start)).map_err(|e| e.to_string())?;
        if start == b"MZ" {
            ce_platform::check_signed(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// The version of the app in `live`, asked of it.
fn says(live: &Path) -> Option<String> {
    let mut child = quiet(program(live)).arg(VERSION).stdout(Stdio::piped()).spawn().ok()?;
    let start = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut said = String::new();
    child.stdout.take()?.read_to_string(&mut said).ok()?;
    Some(said.trim().into())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(to);
    if !cfg!(windows) {
        // Which keeps everything its signature covers.
        return ran(quiet("/usr/bin/ditto").arg(from).arg(to), "copying");
    }
    fn all(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let (from, to) = (entry.as_ref().map(|e| e.path()), entry.as_ref().map(|e| to.join(e.file_name())));
            let (Ok(from), Ok(to)) = (from, to) else { return Err(entry.unwrap_err()) };
            if from.is_dir() { all(&from, &to)? } else { std::fs::copy(from, to).map(|_| ())? }
        }
        Ok(())
    }
    all(from, to).map_err(|e| format!("copying: {e}"))
}

fn failed(folder: &Path, version: &str) -> u32 {
    let text = std::fs::read_to_string(folder.join(FAILED)).unwrap_or_default();
    text.split_once(' ').filter(|(v, _)| *v == version).and_then(|(_, n)| n.trim().parse().ok()).unwrap_or(0)
}

fn fail(folder: &Path, version: &str, times: u32) {
    let _ = std::fs::write(folder.join(FAILED), format!("{version} {times}"));
}

/// A newer version, downloaded and checked.
fn look(folder: &Path) -> Result<Option<(String, PathBuf)>, String> {
    let new = folder.join(NEW);
    fresh(&new)?;
    let list = new.join("updates.json");
    fetch("latest/download/updates.json", &list, 1 << 20)?;
    let Some((version, package)) = Release::wanted(&std::fs::read(&list).map_err(|e| e.to_string())?)? else { return Ok(None) };
    if failed(folder, &version) >= TRIES {
        return Ok(None);
    }
    let to = new.join(&package.name);
    fetch(&format!("download/v{version}/{}", package.name), &to, MOST)?;
    if std::fs::metadata(&to).map(|m| m.len()).ok() != Some(package.size) {
        return Err("the download isn't all there".into());
    }
    if let Err(e) = check(&to, &version, &new) {
        // It would only be the same the next time, and it's a big download.
        fail(folder, &version, failed(folder, &version) + 1);
        return Err(e);
    }
    Ok(Some((version, to)))
}

/// Looks for newer versions for as long as the app runs. `free` is whether nobody
/// would notice it going for a moment, and `quit` ends the app.
pub fn watch(folder: PathBuf, free: impl Fn() -> bool + Send + 'static, quit: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let Some(place) = Place::ours() else { return };
        let on = || Chosen::load(&crate::store::path()).updates;
        std::thread::sleep(wait(FIRST));
        // From last time, once whoever used it has gone.
        let _ = std::fs::remove_dir_all(folder.join(OLD));
        loop {
            if on() && place.writable() {
                match look(&folder) {
                    Ok(Some((version, package))) => {
                        let found = Instant::now();
                        // By then there may be one that's newer still.
                        while found.elapsed() < 4 * EVERY {
                            std::thread::sleep(wait(Duration::from_secs(5)));
                            if !on() {
                                break;
                            }
                            if free() {
                                match hand_over(&folder, &place, &version, &package) {
                                    // Held till the end: the copy takes it going as our end.
                                    Ok(copy) => {
                                        std::mem::forget(copy);
                                        return quit();
                                    }
                                    Err(e) => {
                                        note(&folder, &format!("{version} wasn't started: {e}"));
                                        fail(&folder, &version, failed(&folder, &version) + 1);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(e) => note(&folder, &e),
                }
                let _ = std::fs::remove_dir_all(folder.join(NEW));
            }
            // Not everyone at the same moment.
            let more = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() % 3600);
            std::thread::sleep(wait(EVERY + Duration::from_secs(more.into())));
        }
    });
}

fn hand_over(folder: &Path, place: &Place, version: &str, package: &Path) -> Result<Child, String> {
    let old = folder.join(OLD);
    copy(&place.live, &old)?;
    let mut c = quiet(program(&old));
    c.arg(UPDATING).arg(&place.live).arg(version).arg(package).current_dir(folder).stdin(Stdio::piped());
    c.spawn().map_err(|e| e.to_string())
}

/// Says this version is well, if it's one being tried: after it has run a
/// while, or been quit as usual.
pub fn well(folder: &Path) {
    let trying = folder.join(TRYING);
    if std::fs::read_to_string(&trying).is_ok_and(|v| v == NOW) {
        let _ = std::fs::remove_file(trying);
    }
}

pub fn well_soon(folder: PathBuf) {
    std::thread::spawn(move || {
        std::thread::sleep(wait(WELL));
        well(&folder);
    });
}

fn start(live: &Path) -> std::io::Result<Child> {
    if cfg!(windows) {
        return quiet(program(live)).current_dir(live).spawn();
    }
    // The way a person would, so macOS knows it as the app it gave its permissions
    // to. It ends when the app does.
    let mut c = quiet("/usr/bin/open");
    c.args(["-n", "-W"]);
    if trying_out().is_some() {
        for v in ["HOME", "TMPDIR", "CE_UPDATE_FROM"] {
            c.arg("--env").arg(format!("{v}={}", std::env::var(v).unwrap_or_default()));
        }
    }
    c.arg(live).spawn()
}

/// Starts it, twice if need be, and waits to hear that it's well.
fn runs(folder: &Path, live: &Path) -> bool {
    for _ in 0..TRIES {
        let Ok(mut app) = start(live) else { continue };
        let since = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(200));
            if !folder.join(TRYING).exists() {
                return true;
            }
            if !matches!(app.try_wait(), Ok(None)) {
                break;
            }
            if since.elapsed() > TO_BE_WELL {
                // Stuck, which is no better.
                if cfg!(windows) {
                    let _ = app.kill();
                } else {
                    ce_platform::end_in(live);
                }
                let _ = app.wait();
                return false;
            }
        }
    }
    false
}

/// Puts the version this is a copy of back.
fn put_back(folder: &Path, live: &Path) -> Result<(), String> {
    let (old, aside) = (folder.join(OLD), live.with_extension("not-well"));
    if cfg!(target_os = "macos") && !(cfg!(debug_assertions) && std::env::var_os("CE_UPDATE_UNSIGNED").is_some()) {
        ce_platform::check_signed(&old)?;
    }
    let _ = std::fs::remove_dir_all(&aside);
    // Windows can hold on to a folder for a moment after its program ends.
    let mut tries = 0;
    while live.exists()
        && let Err(e) = std::fs::rename(live, &aside)
    {
        tries += 1;
        if tries > 40 {
            return Err(format!("moving it aside: {e}"));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if let Err(e) = copy(&old, live) {
        let _ = std::fs::remove_dir_all(live);
        let _ = std::fs::rename(&aside, live);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(aside);
    Ok(())
}

/// The copy's whole life: `--updating LIVE VERSION PACKAGE`.
pub fn run(folder: &Path) {
    let mut args = std::env::args_os().skip(2);
    let (Some(live), Some(version), Some(package)) = (args.next(), args.next(), args.next()) else { return };
    let (live, version, package) = (PathBuf::from(live), version.to_string_lossy().into_owned(), PathBuf::from(package));
    let (gone, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        let _ = gone.send(());
    });
    if ended.recv_timeout(Duration::from_secs(30)).is_err() {
        return note(folder, "the app didn't end, so it wasn't updated");
    }
    // A moment more, for its other windows to end too.
    std::thread::sleep(Duration::from_millis(500));
    let done = Place::of(&live).ok_or("there's no updater".to_string()).and_then(|place| {
        let _ = std::fs::write(folder.join(TRYING), &version);
        let mut c = quiet(&place.updater);
        ran(c.args(["--silent", "apply", "--norestart", "--package"]).arg(&package), "the updater")?;
        if says(&live).as_deref() == Some(&*version) { Ok(()) } else { Err("the updater left another version there".into()) }
    });
    let (well, times) = match &done {
        Ok(()) => (runs(folder, &live), TRIES),
        Err(_) => (false, failed(folder, &version) + 1),
    };
    let _ = std::fs::remove_dir_all(folder.join(NEW));
    if well {
        return note(folder, &format!("updated from {NOW} to {version}"));
    }
    note(folder, &format!("{version} didn't work: {}", done.err().unwrap_or("it didn't keep running".into())));
    fail(folder, &version, times);
    let _ = std::fs::remove_file(folder.join(TRYING));
    if says(&live).as_deref() != Some(NOW) {
        match put_back(folder, &live) {
            Ok(()) => note(folder, &format!("{NOW} is back")),
            Err(e) => note(folder, &format!("{NOW} couldn't be put back: {e}")),
        }
    }
    let _ = start(&live);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_is_newer() {
        for (a, b, is) in [("0.10.0", "0.9.9", true), ("1.0.0", "0.9.9", true), ("0.4.0", "0.4.0", false), ("0.3.9", "0.4.0", false), ("0.5", "0.4.0", false), ("0.5.0-beta", "0.4.0", false), ("+1.0.0", "0.4.0", false), ("1.0.0.0", "0.4.0", false)] {
            assert_eq!(newer(a, b), is, "{a} {b}");
        }
    }

    #[test]
    fn only_a_package_of_ours_is_wanted() {
        let json = |version: &str, name: &str, size: u64| format!(r#"{{"version":"{version}","mac":{{"name":"{name}","size":{size}}},"windows":{{"name":"{name}","size":{size}}},"later":1}}"#);
        let wanted = |j: String| Release::wanted(j.as_bytes());
        let one = Package { name: "CE-99.0.0-full.nupkg".into(), size: 5 };
        assert_eq!(wanted(json("99.0.0", &one.name, 5)), Ok(Some(("99.0.0".into(), one.clone()))));
        assert_eq!(wanted(json(NOW, &one.name, 5)), Ok(None));
        assert_eq!(wanted(json("0.0.1", &one.name, 5)), Ok(None));
        assert_eq!(wanted(r#"{"version":"99.0.0"}"#.into()), Ok(None));
        for (version, name, size) in [("99.0.0", "../x.nupkg", 5), ("99.0.0", "x.exe", 5), ("99.0.0", "x y.nupkg", 5), ("99.0.0", &one.name, MOST + 1), ("../99", &one.name, 5)] {
            assert!(wanted(json(version, name, size)).is_err(), "{version} {name}");
        }
        assert!(wanted("<html>".into()).is_err());
    }

    #[test]
    fn a_version_that_failed_is_left_alone_and_a_well_one_says_so() {
        let folder = std::env::temp_dir().join(format!("ce-update-{}", std::process::id()));
        fresh(&folder).unwrap();
        fail(&folder, "9.9.9", 2);
        assert_eq!((failed(&folder, "9.9.9"), failed(&folder, "9.9.10")), (2, 0));
        std::fs::write(folder.join(TRYING), "9.9.9").unwrap();
        well(&folder);
        assert!(folder.join(TRYING).exists(), "another version's");
        std::fs::write(folder.join(TRYING), NOW).unwrap();
        well(&folder);
        assert!(!folder.join(TRYING).exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
