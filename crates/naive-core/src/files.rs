//! Reading a project's files.
//!
//! Natively these are the files on disk. In the browser there is no disk: the
//! page fetches the game's files and hands them to [`install`] before the
//! engine starts, and every read comes from memory. Code that loads a game
//! reads through here, never `std::fs` directly, so one loader serves both.

use std::io;
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::io;
    use std::path::Path;

    pub fn read(path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    pub fn is_file(path: &Path) -> bool {
        path.is_file()
    }

    pub fn exists(path: &Path) -> bool {
        path.exists()
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::io;
    use std::path::{Component, Path, PathBuf};
    use std::rc::Rc;

    #[derive(Default)]
    struct Store {
        files: HashMap<PathBuf, Rc<[u8]>>,
        directories: HashSet<PathBuf>,
    }

    thread_local! {
        static STORE: RefCell<Store> = RefCell::new(Store::default());
    }

    /// Drop `.` parts and resolve `..` lexically, so a path names one key.
    pub fn normalize(path: &Path) -> PathBuf {
        let mut out = PathBuf::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                other => out.push(other),
            }
        }
        out
    }

    pub fn install(root: &Path, files: Vec<(String, Vec<u8>)>) {
        STORE.with(|store| {
            let mut store = store.borrow_mut();
            let root = normalize(root);
            store.directories.insert(root.clone());
            for (relative, bytes) in files {
                let path = normalize(&root.join(relative));
                let mut parent = path.parent();
                while let Some(dir) = parent {
                    if !store.directories.insert(dir.to_path_buf()) {
                        break;
                    }
                    parent = dir.parent();
                }
                store.files.insert(path, bytes.into());
            }
        });
    }

    pub fn read(path: &Path) -> io::Result<Vec<u8>> {
        STORE.with(|store| {
            store
                .borrow()
                .files
                .get(&normalize(path))
                .map(|bytes| bytes.to_vec())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("{} is not in the game's files", path.display()),
                    )
                })
        })
    }

    pub fn is_file(path: &Path) -> bool {
        STORE.with(|store| store.borrow().files.contains_key(&normalize(path)))
    }

    pub fn exists(path: &Path) -> bool {
        let path = normalize(path);
        STORE.with(|store| {
            let store = store.borrow();
            store.files.contains_key(&path) || store.directories.contains(&path)
        })
    }
}

/// Read a whole file.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    imp::read(path)
}

/// Read a whole file as UTF-8.
pub fn read_to_string(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Open a file for buffered reading. Natively this streams from disk, which
/// matters for large captures; in the browser it reads from memory.
pub fn open_buffered(path: &Path) -> io::Result<Box<dyn io::BufRead>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(Box::new(io::BufReader::new(std::fs::File::open(path)?)))
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok(Box::new(io::Cursor::new(read(path)?)))
    }
}

/// Whether `path` names a file.
pub fn is_file(path: &Path) -> bool {
    imp::is_file(path)
}

/// Whether `path` names a file or directory.
pub fn exists(path: &Path) -> bool {
    imp::exists(path)
}

/// Install the game's files under `root` (browser only). Each entry is a path
/// relative to `root` and the file's bytes. Installing a path again replaces it.
#[cfg(target_arch = "wasm32")]
pub fn install(root: &Path, files: Vec<(String, Vec<u8>)>) {
    imp::install(root, files)
}

/// `path` with `.` parts dropped and `..` resolved lexically (browser only,
/// where there are no symlinks to follow).
#[cfg(target_arch = "wasm32")]
pub fn normalize(path: &Path) -> std::path::PathBuf {
    imp::normalize(path)
}
