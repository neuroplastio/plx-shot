//! The pictures on their way from the controller to the `plx shot` that asked
//! for them, which are larger than plx carries: files in a directory that only
//! this user can read.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a picture waits for `plx shot` to take it.
const KEPT: Duration = Duration::from_secs(120);

/// The most bytes a picture may take. The largest one drawn is 300 MB of
/// pixels before it is compressed.
const MOST: u64 = 512 << 20;

const DIR: &str = "plx-shot-";
const FILE: &str = ".png";

/// The controller's end. The pictures nothing took go with it.
#[derive(Default)]
pub struct Spool {
    dir: Option<PathBuf>,
    waiting: Vec<(Instant, PathBuf)>,
}

impl Spool {
    /// Keeps a picture, and says where.
    pub fn put(&mut self, png: &[u8]) -> Result<PathBuf, String> {
        self.file(png)
            .map_err(|e| format!("keeping the picture: {e}"))
    }

    fn file(&mut self, png: &[u8]) -> io::Result<PathBuf> {
        let dir = match &self.dir {
            Some(d) if d.is_dir() => d,
            _ => {
                let parent = std::env::var_os("XDG_RUNTIME_DIR")
                    .map(PathBuf::from)
                    .filter(|d| d.is_absolute() && d.is_dir())
                    .unwrap_or_else(std::env::temp_dir);
                let dir = std::path::absolute(parent)?.join(format!("{DIR}{}", random()?));
                DirBuilder::new().mode(0o700).create(&dir)?;
                self.dir.insert(dir)
            }
        };
        let path = dir.join(format!("{}{FILE}", random()?));
        self.waiting.push((Instant::now(), path.clone()));
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?
            .write_all(png)?;
        Ok(path)
    }

    /// Removes the pictures nothing took.
    pub fn sweep(&mut self) {
        self.waiting.retain(|(at, path)| {
            let keep = at.elapsed() < KEPT;
            if !keep {
                let _ = fs::remove_file(path);
            }
            keep
        });
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        for (_, path) in &self.waiting {
            let _ = fs::remove_file(path);
        }
        if let Some(dir) = &self.dir {
            let _ = fs::remove_dir(dir);
        }
    }
}

/// `plx shot`'s end: the picture at `path`, which is then gone. The path is
/// what an answer said, so nothing is read or removed there but a picture in a
/// spool of this user's.
pub fn take(path: &Path) -> Result<Vec<u8>, String> {
    let png = read(path).map_err(|e| format!("the picture {path:?}: {e}"))?;
    let _ = fs::remove_file(path);
    Ok(png)
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let no = |why| Err(io::Error::new(io::ErrorKind::InvalidData, why));
    let name = |p: Option<&OsStr>| p.and_then(OsStr::to_str).unwrap_or_default().to_string();
    let dir = path.parent().unwrap_or(path);
    if !path.is_absolute()
        || !name(dir.file_name())
            .strip_prefix(DIR)
            .is_some_and(is_random)
        || !name(path.file_name())
            .strip_suffix(FILE)
            .is_some_and(is_random)
    {
        return no("it is in no spool of plx-shot's");
    }
    let d = fs::symlink_metadata(dir)?;
    if !d.is_dir() || !private(&d) {
        return no("its directory is open to others");
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let f = file.metadata()?;
    if !f.is_file() || !private(&f) {
        return no("it is no file of this user's alone");
    }
    // It is measured first, and then read no further than that, however it
    // grows.
    let mut png = Vec::new();
    if f.len() <= MOST {
        file.take(MOST + 1).read_to_end(&mut png)?;
    }
    if f.len().max(png.len() as u64) > MOST {
        return no("it is larger than any picture");
    }
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return no("it is no picture");
    }
    Ok(png)
}

/// Whether this user owns it, and nobody else may do anything with it.
fn private(m: &Metadata) -> bool {
    // SAFETY: it only returns a number.
    m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0
}

fn random() -> io::Result<String> {
    let mut b = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

fn is_random(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n and the rest";

    #[test]
    fn a_picture_is_taken_once() {
        let mut spool = Spool::default();
        let path = spool.put(PNG).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o777;
        assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
        assert_eq!(take(&path).unwrap(), PNG);
        assert!(take(&path).is_err());

        // What nothing took goes with the controller.
        let path = spool.put(PNG).unwrap();
        drop(spool);
        assert!(!path.parent().unwrap().exists());
    }

    #[test]
    fn a_picture_waits_two_minutes() {
        let mut spool = Spool::default();
        let path = spool.put(PNG).unwrap();
        spool.sweep();
        assert!(path.exists());
        let Some(long_ago) = Instant::now().checked_sub(KEPT) else {
            return; // a machine that has just started
        };
        spool.waiting[0].0 = long_ago;
        spool.sweep();
        assert!(!path.exists());
    }

    #[test]
    fn nothing_else_is_taken_or_removed() {
        let mut spool = Spool::default();
        let picture = spool.put(PNG).unwrap();
        let dir = picture.parent().unwrap().to_path_buf();
        let named = |n: u8| dir.join(format!("{}{FILE}", format!("{n:02x}").repeat(16)));
        let mut left = Vec::new();
        let mut file = |path: PathBuf, holds: &[u8], mode: u32| {
            fs::write(&path, holds).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            left.push(path.clone());
            path
        };
        let outside = file(dir.join("mine.png"), PNG, 0o600);
        let text = file(named(1), b"no picture", 0o600);
        let open = file(named(2), PNG, 0o644);
        // Sparse, and refused before any of it is read.
        let huge = file(named(5), PNG, 0o600);
        let grown = OpenOptions::new().write(true).open(&huge).unwrap();
        grown.set_len(MOST + 1).unwrap();
        assert!(take(&huge).unwrap_err().contains("larger than any"));
        let link = named(3);
        symlink(&picture, &link).unwrap();
        left.push(link.clone());
        let nested = named(4);
        fs::create_dir(&nested).unwrap();
        let relative = PathBuf::from(dir.file_name().unwrap()).join(picture.file_name().unwrap());
        let linked = dir.with_file_name(format!("{DIR}{}", random().unwrap()));
        symlink(&dir, &linked).unwrap();
        let through = linked.join(picture.file_name().unwrap());
        for path in [
            &outside, &text, &open, &link, &nested, &relative, &through, &dir,
        ] {
            assert!(take(path).is_err(), "{path:?}");
        }
        assert!(take(Path::new("")).is_err() && take(Path::new("/")).is_err());
        assert!(left.iter().all(|p| fs::symlink_metadata(p).is_ok()) && nested.is_dir());

        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(take(&picture).is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(take(&picture).unwrap(), PNG);
        fs::remove_file(linked).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
