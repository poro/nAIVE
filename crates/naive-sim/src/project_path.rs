//! Resolve paths supplied by scenes, scripts and editor commands inside a project.
//!
//! Existing ancestors are canonicalized, so a symlink cannot silently redirect
//! a read or a new output outside the project. Projects must not be modified by
//! an untrusted process concurrently with engine filesystem operations.
//!
//! In the browser a project's files live in memory (`naive_core::files`),
//! where there are no symlinks, so a path resolves lexically.

use std::path::{Component, Path, PathBuf};

/// The project root as paths inside it are compared against: canonical on
/// disk, lexically normalized in the browser.
pub fn canonical_root(root: &Path) -> Result<PathBuf, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        root.canonicalize()
            .map_err(|error| format!("cannot resolve project {}: {error}", root.display()))
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok(naive_core::files::normalize(root))
    }
}

fn check_relative(relative: &Path) -> Result<(), String> {
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err("path must be relative to the project, nonempty and contain no '..'".into());
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn resolve(root: &Path, relative: impl AsRef<Path>) -> Result<PathBuf, String> {
    let relative = relative.as_ref();
    check_relative(relative)?;
    let root = naive_core::files::normalize(root);
    let resolved = naive_core::files::normalize(&root.join(relative));
    if resolved == root {
        return Err("path must name a file inside the project".into());
    }
    Ok(resolved)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn resolve(root: &Path, relative: impl AsRef<Path>) -> Result<PathBuf, String> {
    let relative = relative.as_ref();
    check_relative(relative)?;
    let root = root
        .canonicalize()
        .map_err(|e| format!("cannot resolve project {}: {e}", root.display()))?;
    let mut resolved = root.clone();
    for part in relative.components() {
        if let Component::Normal(name) = part {
            resolved.push(name);
            match std::fs::symlink_metadata(&resolved) {
                Ok(_) => {
                    resolved = resolved.canonicalize().map_err(|e| {
                        format!("cannot resolve project path {}: {e}", resolved.display())
                    })?;
                    if !is_within(&root, &resolved) {
                        return Err("path resolves outside the project through a symlink".into());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot inspect {}: {e}", resolved.display())),
            }
        }
    }
    if resolved == root {
        return Err("path must name a file inside the project".into());
    }
    Ok(resolved)
}

pub fn resolve_with_extension(
    root: &Path,
    relative: impl AsRef<Path>,
    extension: &str,
) -> Result<PathBuf, String> {
    let relative = relative.as_ref();
    if !relative
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Err(format!("path must end in .{extension}"));
    }
    resolve(root, relative)
}

/// True when `path` is `root` or a descendant. Windows compares components
/// case-insensitively because the filesystem does.
fn is_within(root: &Path, path: &Path) -> bool {
    #[cfg(not(windows))]
    {
        path.starts_with(root)
    }
    #[cfg(windows)]
    {
        let mut path_parts = path.components();
        for root_part in root.components() {
            match path_parts.next() {
                Some(part) if component_eq(part, root_part) => {}
                _ => return false,
            }
        }
        true
    }
}

#[cfg(windows)]
fn component_eq(left: Component<'_>, right: Component<'_>) -> bool {
    match (left, right) {
        (Component::Prefix(a), Component::Prefix(b)) => {
            a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
        }
        (Component::Normal(a), Component::Normal(b)) => a.eq_ignore_ascii_case(b),
        _ => left == right,
    }
}

/// glTF can reference external buffers and images. Check those before the
/// importer opens them; checking just the top-level .gltf/.glb is insufficient.
pub fn validate_gltf_resources(root: &Path, file: &Path) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    let (canonical_root, file) = (
        root.canonicalize().map_err(|e| e.to_string())?,
        file.canonicalize().map_err(|e| e.to_string())?,
    );
    #[cfg(target_arch = "wasm32")]
    let (canonical_root, file) = (
        naive_core::files::normalize(root),
        naive_core::files::normalize(file),
    );
    if !is_within(&canonical_root, &file) {
        return Err("glTF path resolves outside the project".into());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let document = gltf::Gltf::open(&file);
    #[cfg(target_arch = "wasm32")]
    let document = naive_core::files::read(&file)
        .map_err(gltf::Error::Io)
        .and_then(|bytes| gltf::Gltf::from_slice(&bytes));
    let document = document.map_err(|e| format!("cannot inspect glTF: {e}"))?;
    let base = file.parent().ok_or("glTF has no parent directory")?;
    let base_relative = base
        .strip_prefix(&canonical_root)
        .map_err(|e| e.to_string())?;
    let uris = document
        .buffers()
        .filter_map(|buffer| match buffer.source() {
            gltf::buffer::Source::Uri(uri) => Some(uri),
            _ => None,
        })
        .chain(document.images().filter_map(|image| match image.source() {
            gltf::image::Source::Uri { uri, .. } => Some(uri),
            _ => None,
        }));
    for uri in uris {
        if uri.starts_with("data:") {
            continue;
        }
        // Percent-encoded URI paths are decoded by gltf's importer. Reject
        // them here rather than validate a different path from the one opened.
        if uri.contains('%') || uri.contains(':') || Path::new(uri).is_absolute() {
            return Err("external glTF resources must use plain relative project paths".into());
        }
        resolve(root, base_relative.join(uri))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gltf_secondary_files_cannot_escape_the_project() {
        let root = std::env::temp_dir().join(format!("naive-gltf-path-{}", std::process::id()));
        std::fs::create_dir_all(root.join("meshes")).unwrap();
        let file = root.join("meshes/test.gltf");
        for uri in [
            "../../outside.bin",
            "/tmp/outside.bin",
            "%2e%2e/outside.bin",
            "file:///tmp/outside.bin",
        ] {
            let document = serde_json::json!({"asset":{"version":"2.0"},"buffers":[{"uri":uri,"byteLength":4}]});
            std::fs::write(&file, document.to_string()).unwrap();
            assert!(
                validate_gltf_resources(&root, &file).is_err(),
                "accepted {uri}"
            );
        }
        let document = serde_json::json!({"asset":{"version":"2.0"},"buffers":[{"uri":"data:application/octet-stream;base64,AAAAAA==","byteLength":4}]});
        std::fs::write(&file, document.to_string()).unwrap();
        assert!(validate_gltf_resources(&root, &file).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn paths_cannot_escape_through_traversal_or_symlinks() {
        let parent = std::env::temp_dir().join(format!(
            "naive-path-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = parent.join("project");
        let outside = parent.join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir(&outside).unwrap();
        let canonical_root = root.canonicalize().unwrap();
        assert_eq!(
            resolve(&root, "captures/new.png").unwrap(),
            canonical_root.join("captures/new.png")
        );
        for path in ["", ".", "..", "../outside/a", "captures/../../a", "/tmp/a"] {
            assert!(resolve(&root, path).is_err(), "accepted {path}");
        }
        #[cfg(windows)]
        for path in [r"C:\outside\a", r"\\server\share\a", r"\Windows\a"] {
            assert!(resolve(&root, path).is_err(), "accepted {path}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, root.join("escape")).unwrap();
            std::os::unix::fs::symlink(outside.join("missing"), root.join("dangling")).unwrap();
            assert!(resolve(&root, "escape/new.yaml").is_err());
            assert!(resolve(&root, "dangling").is_err());
            std::fs::create_dir(root.join("assets")).unwrap();
            std::os::unix::fs::symlink(root.join("assets"), root.join("inside")).unwrap();
            assert_eq!(
                resolve(&root, "inside/new.yaml").unwrap(),
                canonical_root.join("assets/new.yaml")
            );
        }
        std::fs::remove_dir_all(parent).unwrap();
    }
}
