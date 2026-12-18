use std::io;
use std::path::{Path, PathBuf};

use bvc_client_lib::platform::FileReplacer;
use tempfile::TempDir;

#[cfg(windows)]
fn cross_volume(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(17))
}

// nextest runs each test in its own process, so this flag belongs to one test.
#[cfg(windows)]
static COPYING_MOVE_RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
fn recorded_copying_move(from: &Path, to: &Path) -> io::Result<()> {
    COPYING_MOVE_RAN.store(true, std::sync::atomic::Ordering::SeqCst);
    FileReplacer::copying_move(from, to)
}

fn denied(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(5))
}

fn never(_: &Path, _: &Path) -> io::Result<()> {
    panic!("no fallback may run for this failure")
}

struct Paths {
    _dir: TempDir,
    path: PathBuf,
    temporary: PathBuf,
}

impl Paths {
    fn new() -> Self {
        let dir = TempDir::new().expect("temp dir");
        let path = dir.path().join("x.vault");
        let temporary = dir.path().join("x.vault.tmp");
        Self {
            _dir: dir,
            path,
            temporary,
        }
    }
}

#[test]
fn a_replace_moves_the_contents_into_place() {
    let paths = Paths::new();

    FileReplacer::system()
        .replace(&paths.temporary, &paths.path, b"new")
        .expect("replace");

    assert_eq!(std::fs::read(&paths.path).expect("read"), b"new");
    assert!(!paths.temporary.exists());
}

#[cfg(windows)]
#[test]
fn a_cross_volume_rename_is_retried_as_a_copying_move() {
    let paths = Paths::new();
    std::fs::write(&paths.path, b"an older and longer file").expect("seed");

    FileReplacer::new(cross_volume, recorded_copying_move)
        .replace(&paths.temporary, &paths.path, b"new")
        .expect("replace");

    assert!(
        COPYING_MOVE_RAN.load(std::sync::atomic::Ordering::SeqCst),
        "the copying move ran, not only the in-place write"
    );
    assert_eq!(std::fs::read(&paths.path).expect("read"), b"new");
    assert!(!paths.temporary.exists());
}

#[cfg(windows)]
#[test]
fn a_failed_copying_move_writes_the_file_in_place() {
    let paths = Paths::new();
    std::fs::write(&paths.path, b"an older and longer file").expect("seed");

    FileReplacer::new(cross_volume, cross_volume)
        .replace(&paths.temporary, &paths.path, b"new")
        .expect("replace");

    assert_eq!(std::fs::read(&paths.path).expect("read"), b"new");
    assert!(!paths.temporary.exists());
}

#[cfg(windows)]
#[test]
fn a_replace_that_fails_every_step_is_an_error() {
    let paths = Paths::new();
    std::fs::create_dir(&paths.path).expect("a folder on the target name");

    let replaced = FileReplacer::new(cross_volume, cross_volume).replace(
        &paths.temporary,
        &paths.path,
        b"new",
    );

    assert!(replaced.is_err());
    assert!(!paths.temporary.exists());
}

#[test]
fn another_rename_failure_keeps_the_previous_file() {
    let paths = Paths::new();
    std::fs::write(&paths.path, b"old").expect("seed");

    let replaced = FileReplacer::new(denied, never).replace(&paths.temporary, &paths.path, b"new");

    assert!(replaced.is_err());
    assert_eq!(std::fs::read(&paths.path).expect("read"), b"old");
    assert!(!paths.temporary.exists());
}

#[cfg(windows)]
#[test]
fn a_cross_volume_move_is_retried_as_a_copying_move() {
    let paths = Paths::new();
    std::fs::write(&paths.temporary, b"moved").expect("seed");

    FileReplacer::new(cross_volume, recorded_copying_move)
        .move_file(&paths.temporary, &paths.path)
        .expect("move");

    assert!(COPYING_MOVE_RAN.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!paths.temporary.exists());
    assert_eq!(std::fs::read(&paths.path).expect("read"), b"moved");
}

#[test]
fn a_move_failure_other_than_cross_volume_is_returned() {
    let paths = Paths::new();
    std::fs::write(&paths.temporary, b"stays").expect("seed");

    let moved = FileReplacer::new(denied, never).move_file(&paths.temporary, &paths.path);

    assert!(moved.is_err());
    assert!(paths.temporary.exists());
}
