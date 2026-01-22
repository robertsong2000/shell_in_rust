//! I/O Redirection handling
//!
//! Manages file descriptor redirection for shell commands.

use std::path::PathBuf;

/// Represents a single I/O redirection
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Redirection {
    /// Redirect stdin from file: command < file
    Stdin(PathBuf),
    /// Redirect stdout to file: command > file
    Stdout(PathBuf),
    /// Redirect stdout to file (append): command >> file
    StdoutAppend(PathBuf),
    /// Redirect stderr to file: command 2> file
    Stderr(PathBuf),
    /// Redirect stderr to file (append): command 2>> file
    StderrAppend(PathBuf),
    /// Redirect both stdout and stderr to file: command &> file
    StdoutStderr(PathBuf),
    /// Redirect stdout and stderr to file (append): command &>> file
    StdoutStderrAppend(PathBuf),
}

impl Redirection {
    /// Get the file path being redirected to/from
    pub fn path(&self) -> &PathBuf {
        match self {
            Redirection::Stdin(p) => p,
            Redirection::Stdout(p) => p,
            Redirection::StdoutAppend(p) => p,
            Redirection::Stderr(p) => p,
            Redirection::StderrAppend(p) => p,
            Redirection::StdoutStderr(p) => p,
            Redirection::StdoutStderrAppend(p) => p,
        }
    }

    /// Check if this is an input redirection
    pub fn is_input(&self) -> bool {
        matches!(self, Redirection::Stdin(_))
    }

    /// Check if this is an output redirection
    pub fn is_output(&self) -> bool {
        !self.is_input()
    }

    /// Check if this is an append mode redirection
    pub fn is_append(&self) -> bool {
        matches!(
            self,
            Redirection::StdoutAppend(_)
                | Redirection::StderrAppend(_)
                | Redirection::StdoutStderrAppend(_)
        )
    }
}

/// Error that can occur during redirection
#[derive(Debug)]
pub enum RedirectError {
    /// File not found
    FileNotFound(PathBuf),
    /// Permission denied
    PermissionDenied(PathBuf),
    /// Invalid file descriptor
    InvalidFd(String),
    /// IO error
    Io(std::io::Error),
}

impl std::fmt::Display for RedirectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RedirectError::FileNotFound(p) => write!(f, "file not found: {}", p.display()),
            RedirectError::PermissionDenied(p) => {
                write!(f, "permission denied: {}", p.display())
            }
            RedirectError::InvalidFd(s) => write!(f, "invalid file descriptor: {}", s),
            RedirectError::Io(e) => write!(f, "io error: {}", e),
        }
    }
}

impl std::error::Error for RedirectError {}

impl From<std::io::Error> for RedirectError {
    fn from(e: std::io::Error) -> Self {
        RedirectError::Io(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redirection_types() {
        let r = Redirection::Stdin(PathBuf::from("/tmp/input.txt"));
        assert!(r.is_input());
        assert!(!r.is_output());

        let r = Redirection::Stdout(PathBuf::from("/tmp/output.txt"));
        assert!(!r.is_input());
        assert!(r.is_output());
        assert!(!r.is_append());

        let r = Redirection::StdoutAppend(PathBuf::from("/tmp/output.txt"));
        assert!(r.is_output());
        assert!(r.is_append());
    }
}
