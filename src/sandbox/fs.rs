//! Sandbox filesystem utilities

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// Restricted filesystem for sandboxed execution
pub struct RestrictedFs {
    /// Root directory for the sandbox
    root: PathBuf,

    /// Allowed read paths
    read_paths: Vec<PathBuf>,

    /// Allowed write paths
    write_paths: Vec<PathBuf>,
}

impl RestrictedFs {
    /// Create a new restricted filesystem
    pub fn new(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();

        Self {
            read_paths: vec![root.clone()],
            write_paths: vec![],
            root,
        }
    }

    /// Add a path that can be read
    pub fn allow_read(mut self, path: impl AsRef<Path>) -> Self {
        self.read_paths.push(path.as_ref().to_path_buf());
        self
    }

    /// Add a path that can be written
    pub fn allow_write(mut self, path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        self.read_paths.push(path.clone());
        self.write_paths.push(path);
        self
    }

    /// Check if a path is allowed for reading
    pub fn can_read(&self, path: impl AsRef<Path>) -> bool {
        let path = path.as_ref();

        // Must be under root
        if !path.starts_with(&self.root) {
            return false;
        }

        // Check against allowed paths
        self.read_paths
            .iter()
            .any(|allowed| path.starts_with(allowed))
    }

    /// Check if a path is allowed for writing
    pub fn can_write(&self, path: impl AsRef<Path>) -> bool {
        let path = path.as_ref();

        // Must be allowed for reading and in write paths
        self.can_read(path)
            && self
                .write_paths
                .iter()
                .any(|allowed| path.starts_with(allowed))
    }

    /// Read a file if allowed
    pub async fn read_file(&self, path: impl AsRef<Path>) -> Result<String> {
        let path = path.as_ref();

        if !self.can_read(path) {
            return Err(Error::sandbox(format!("Read not allowed: {:?}", path)));
        }

        tokio::fs::read_to_string(path)
            .await
            .map_err(|e| Error::Io(e))
    }

    /// Write a file if allowed
    pub async fn write_file(
        &self,
        path: impl AsRef<Path>,
        content: impl AsRef<[u8]>,
    ) -> Result<()> {
        let path = path.as_ref();

        if !self.can_write(path) {
            return Err(Error::sandbox(format!("Write not allowed: {:?}", path)));
        }

        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| Error::Io(e))?;
        }

        tokio::fs::write(path, content.as_ref())
            .await
            .map_err(|e| Error::Io(e))
    }

    /// List directory contents if allowed
    pub async fn list_dir(&self, path: impl AsRef<Path>) -> Result<Vec<PathBuf>> {
        let path = path.as_ref();

        if !self.can_read(path) {
            return Err(Error::sandbox(format!("Read not allowed: {:?}", path)));
        }

        let mut entries = vec![];
        let mut dir = tokio::fs::read_dir(path).await.map_err(|e| Error::Io(e))?;

        while let Some(entry) = dir.next_entry().await.map_err(|e| Error::Io(e))? {
            entries.push(entry.path());
        }

        Ok(entries)
    }

    /// Get the root path
    pub fn root(&self) -> &PathBuf {
        &self.root
    }
}

/// File system watcher for detecting changes in the sandbox
pub struct FsWatcher {
    watched_paths: Vec<PathBuf>,
}

impl FsWatcher {
    /// Create a new file system watcher
    pub fn new() -> Self {
        Self {
            watched_paths: vec![],
        }
    }

    /// Watch a path for changes
    pub fn watch(&mut self, path: impl AsRef<Path>) {
        self.watched_paths.push(path.as_ref().to_path_buf());
    }

    /// Check for changes (placeholder - would use notify crate in full impl)
    pub async fn check_changes(&self) -> Result<Vec<PathBuf>> {
        // In a real implementation, this would use the notify crate
        // or similar to watch for filesystem events
        Ok(vec![])
    }
}

impl Default for FsWatcher {
    fn default() -> Self {
        Self::new()
    }
}

/// Utility functions for sandbox file operations
pub mod utils {
    use super::*;

    /// Ensure a directory exists
    pub async fn ensure_dir(path: impl AsRef<Path>) -> Result<()> {
        tokio::fs::create_dir_all(path.as_ref())
            .await
            .map_err(|e| Error::Io(e))
    }

    /// Safely join a path, preventing directory traversal
    pub fn safe_join(base: impl AsRef<Path>, path: impl AsRef<Path>) -> Result<PathBuf> {
        let base = base.as_ref();
        let path = path.as_ref();

        // Normalize the joined path
        let joined = base.join(path);
        let normalized = normalize_path(&joined);

        // Ensure the normalized path is still under base
        if !normalized.starts_with(base) {
            return Err(Error::sandbox("Path traversal attempt detected"));
        }

        Ok(normalized)
    }

    /// Normalize a path (resolve .. and .)
    fn normalize_path(path: &Path) -> PathBuf {
        let mut result = PathBuf::new();

        for component in path.components() {
            match component {
                std::path::Component::ParentDir => {
                    result.pop();
                }
                std::path::Component::CurDir => {}
                _ => {
                    result.push(component);
                }
            }
        }

        result
    }
}
