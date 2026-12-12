use crate::error::AppError;
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct OutputRoot {
    canonical: PathBuf,
}

impl OutputRoot {
    pub fn path(&self) -> &Path {
        &self.canonical
    }
}

#[derive(Debug, Clone)]
pub struct SafeOutputPath {
    absolute: PathBuf,
    relative: PathBuf,
}

impl SafeOutputPath {
    pub fn absolute(&self) -> &Path {
        &self.absolute
    }

    pub fn relative(&self) -> &Path {
        &self.relative
    }
}

fn unsafe_path(message: impl Into<String>) -> AppError {
    AppError::new("unsafe_export_path", message)
}

/// Create and canonicalize the user-selected export root. A symlink supplied by
/// the user as the root itself is resolved; links below that root are not followed.
pub fn prepare_output_root(target: &Path) -> Result<OutputRoot, AppError> {
    fs::create_dir_all(target)?;
    if !fs::metadata(target)?.is_dir() {
        return Err(AppError::new(
            "invalid_path",
            "export target is not a directory",
        ));
    }
    let canonical = fs::canonicalize(target)?;
    if !canonical.is_dir() {
        return Err(AppError::new(
            "invalid_path",
            "canonical export target is not a directory",
        ));
    }
    Ok(OutputRoot { canonical })
}

/// Validate an archive/container path without ever normalizing away `..`.
/// The returned path uses platform-native components and contains no root/prefix.
pub fn sanitize_relative_path(container: &str, file_name: &str) -> Result<PathBuf, AppError> {
    let normalized_name = file_name.replace('\\', "/");
    if normalized_name.is_empty() || normalized_name.contains('/') {
        return Err(unsafe_path(
            "output file name must be a non-empty base name",
        ));
    }
    validate_component(&normalized_name)?;

    let normalized_container = container.replace('\\', "/");
    let combined = if normalized_container.is_empty() || normalized_container == "." {
        normalized_name
    } else {
        format!("{normalized_container}/{normalized_name}")
    };
    if combined.starts_with('/') || combined.contains("//") {
        return Err(unsafe_path(
            "absolute, UNC and empty-separator export paths are forbidden",
        ));
    }
    if combined.chars().any(|character| character == '\0') {
        return Err(unsafe_path("NUL is not valid in an export path"));
    }

    let mut relative = PathBuf::new();
    for component in combined.split('/') {
        match component {
            "" | "." => continue,
            ".." => {
                return Err(unsafe_path(
                    "parent-directory components are forbidden in export paths",
                ))
            }
            value => {
                validate_component(value)?;
                relative.push(value);
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Err(unsafe_path("export path resolves to an empty file name"));
    }
    Ok(relative)
}

fn validate_component(component: &str) -> Result<(), AppError> {
    if component.is_empty() {
        return Err(unsafe_path(
            "empty path components are not valid file names",
        ));
    }
    if component.ends_with([' ', '.']) {
        return Err(unsafe_path(
            "Windows paths may not end components with a space or dot",
        ));
    }
    if component
        .chars()
        .any(|character| character == ':' || (character as u32) < 0x20)
    {
        return Err(unsafe_path(
            "drive prefixes, ADS and control characters are forbidden",
        ));
    }
    let stem = component.split('.').next().unwrap_or_default();
    let upper = stem.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes()[3], b'1'..=b'9'));
    if reserved {
        return Err(unsafe_path("Windows reserved device names are forbidden"));
    }
    Ok(())
}

/// Build a contained output path, creating each parent one level at a time.
/// Existing links/reparse points are rejected before and after directory creation.
pub fn prepare_output_path(
    root: &OutputRoot,
    container: &str,
    file_name: &str,
) -> Result<SafeOutputPath, AppError> {
    let relative = sanitize_relative_path(container, file_name)?;
    let mut current = root.canonical.clone();

    if let Some(parent) = relative.parent() {
        for component in parent.components() {
            let Component::Normal(value) = component else {
                return Err(unsafe_path(
                    "sanitized path contains a non-normal component",
                ));
            };
            current.push(value);
            match fs::symlink_metadata(&current) {
                Ok(metadata) => validate_existing_directory(&metadata)?,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    fs::create_dir(&current)?;
                    let metadata = fs::symlink_metadata(&current)?;
                    validate_existing_directory(&metadata)?;
                }
                Err(error) => return Err(AppError::io(error)),
            }
            let canonical = fs::canonicalize(&current)?;
            if !canonical.starts_with(root.path()) {
                return Err(unsafe_path("export parent escapes the output root"));
            }
            current = canonical;
        }
    }

    let file_name = relative
        .file_name()
        .ok_or_else(|| unsafe_path("export path has no final file name"))?;
    let absolute = current.join(file_name);
    if !absolute.starts_with(root.path()) {
        return Err(unsafe_path("export file escapes the output root"));
    }
    match fs::symlink_metadata(&absolute) {
        Ok(metadata) => {
            ensure_not_link(&metadata)?;
            if !metadata.is_file() {
                return Err(unsafe_path("export destination is not a regular file"));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(AppError::io(error)),
    }
    Ok(SafeOutputPath { absolute, relative })
}

fn validate_existing_directory(metadata: &Metadata) -> Result<(), AppError> {
    ensure_not_link(metadata)?;
    if !metadata.is_dir() {
        return Err(unsafe_path("export parent is not a directory"));
    }
    Ok(())
}

fn ensure_not_link(metadata: &Metadata) -> Result<(), AppError> {
    if metadata.file_type().is_symlink() || is_windows_reparse_point(metadata) {
        return Err(unsafe_path(
            "symbolic links and reparse points are forbidden below the export root",
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn is_windows_reparse_point(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_windows_reparse_point(_metadata: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsafe_code(container: &str, name: &str) {
        assert_eq!(
            sanitize_relative_path(container, name).unwrap_err().code,
            "unsafe_export_path",
            "container={container:?}, name={name:?}"
        );
    }

    #[test]
    fn accepts_normal_paths_and_normalizes_dot_components() {
        assert_eq!(
            sanitize_relative_path("www/./img/titles", "Title.png").unwrap(),
            PathBuf::from("www/img/titles/Title.png")
        );
        assert_eq!(
            sanitize_relative_path(".", "plain.txt").unwrap(),
            PathBuf::from("plain.txt")
        );
    }

    #[test]
    fn rejects_traversal_absolute_windows_and_reserved_paths() {
        for (container, name) in [
            ("../outside", "file.png"),
            ("Graphics/../../outside", "file.png"),
            ("/absolute/path", "file.png"),
            ("//server/share", "file.png"),
            ("Game.rgssad//absolute", "file.png"),
            ("Game.rgssad///server/share", "file.png"),
            ("C:/temp", "file.png"),
            ("C:relative", "file.png"),
            ("Graphics", "C:file.png"),
            ("Graphics", "file.png:stream"),
            ("CON", "file.png"),
            ("Graphics", "con.txt"),
            ("Graphics", "LPT9"),
            ("Graphics", "trailing."),
            ("Graphics", "trailing "),
            ("Graphics", "bad/name.png"),
            ("Graphics", ""),
            ("Graphics", ".."),
        ] {
            unsafe_code(container, name);
        }
    }

    #[test]
    fn creates_contained_parents_and_rejects_file_parents() {
        let directory = tempfile::tempdir().unwrap();
        let root = prepare_output_root(directory.path().join("out").as_path()).unwrap();
        let output = prepare_output_path(&root, "Graphics/Pictures", "title.png").unwrap();
        assert!(output.absolute().starts_with(root.path()));
        assert!(output.absolute().parent().unwrap().is_dir());
        assert_eq!(
            output.relative(),
            PathBuf::from("Graphics/Pictures/title.png")
        );

        fs::write(root.path().join("blocked"), b"file").unwrap();
        assert_eq!(
            prepare_output_path(&root, "blocked", "title.png")
                .unwrap_err()
                .code,
            "unsafe_export_path"
        );
    }

    #[cfg(windows)]
    #[test]
    fn rejects_windows_junction_parent_escape() {
        let directory = tempfile::tempdir().unwrap();
        let root = prepare_output_root(&directory.path().join("out")).unwrap();
        let outside = directory.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let junction = root.path().join("linked");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&outside)
            .status()
            .unwrap();
        assert!(
            status.success(),
            "failed to create the junction test fixture"
        );
        assert_eq!(
            prepare_output_path(&root, "linked", "escape.txt")
                .unwrap_err()
                .code,
            "unsafe_export_path"
        );
        assert!(!outside.join("escape.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_parent_and_destination_escape() {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir().unwrap();
        let root = prepare_output_root(&directory.path().join("out")).unwrap();
        let outside = directory.path().join("outside");
        fs::create_dir(&outside).unwrap();
        symlink(&outside, root.path().join("linked")).unwrap();
        assert_eq!(
            prepare_output_path(&root, "linked", "escape.txt")
                .unwrap_err()
                .code,
            "unsafe_export_path"
        );
        assert!(!outside.join("escape.txt").exists());

        symlink(outside.join("target.txt"), root.path().join("existing.txt")).unwrap();
        assert_eq!(
            prepare_output_path(&root, ".", "existing.txt")
                .unwrap_err()
                .code,
            "unsafe_export_path"
        );
    }
}
