//! Environment variable management
//!
//! Handles shell variables and environment variable exports.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::env;

/// Shell environment storing variables and exports
#[derive(Debug, Clone)]
pub struct Environment {
    /// Shell variables (local to shell)
    vars: HashMap<String, String>,
    /// Variables exported to child processes
    exports: HashSet<String>,
}

impl Default for Environment {
    fn default() -> Self {
        Self::new()
    }
}

impl Environment {
    /// Create a new environment, initialized with current process environment
    pub fn new() -> Self {
        let vars: HashMap<String, String> = env::vars().collect();
        let exports = vars.keys().cloned().collect();

        Self { vars, exports }
    }

    /// Get a variable value
    pub fn get(&self, key: &str) -> Option<String> {
        self.vars.get(key).cloned()
    }

    /// Set a variable
    pub fn set(&mut self, key: String, value: String) {
        self.vars.insert(key, value);
    }

    /// Export a variable to child processes
    pub fn export(&mut self, key: String, value: String) {
        self.vars.insert(key.clone(), value);
        self.exports.insert(key);
    }

    /// Mark an existing variable as exported
    pub fn mark_exported(&mut self, key: &str) {
        if self.vars.contains_key(key) {
            self.exports.insert(key.to_string());
        }
    }

    /// Check if a variable is exported
    pub fn is_exported(&self, key: &str) -> bool {
        self.exports.contains(key)
    }

    /// Unset a variable
    pub fn unset(&mut self, key: &str) {
        self.vars.remove(key);
        self.exports.remove(key);
    }

    /// Get all exported variables as a vector suitable for exec
    pub fn get_exports(&self) -> Vec<String> {
        self.exports
            .iter()
            .filter_map(|key| {
                self.vars.get(key).map(|value| {
                    format!("{}={}", key, value)
                })
            })
            .collect()
    }

    /// Get current working directory
    pub fn current_dir(&self) -> PathBuf {
        env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
    }

    /// Get home directory from environment
    pub fn home_dir(&self) -> Option<PathBuf> {
        // Try HOME variable first
        if let Some(home) = self.get("HOME") {
            return Some(PathBuf::from(home));
        }
        // Fallback to env::var
        env::var("HOME").ok().map(PathBuf::from)
    }

    /// Expand tilde (~) in path to home directory
    pub fn expand_tilde(&self, path: &str) -> String {
        if path.starts_with("~/") || path == "~" {
            if let Some(home) = self.home_dir() {
                if path == "~" {
                    return home.to_string_lossy().to_string();
                }
                return home.join(&path[2..]).to_string_lossy().to_string();
            }
        }
        path.to_string()
    }

    /// Expand variables in string ($VAR or ${VAR})
    pub fn expand_variables(&self, input: &str) -> String {
        let mut result = String::new();
        let mut chars = input.chars().peekable();

        while let Some(c) = chars.next() {
            if c == '$' {
                // Check for ${VAR} syntax
                if chars.peek() == Some(&'{') {
                    chars.next(); // consume '{'
                    let var_name = self.extract_braced_var(&mut chars);
                    if let Some(value) = self.get(&var_name) {
                        result.push_str(&value);
                    }
                } else {
                    // $VAR syntax
                    let var_name = self.extract_var_name(&mut chars);
                    if let Some(value) = self.get(&var_name) {
                        result.push_str(&value);
                    }
                }
            } else {
                result.push(c);
            }
        }

        result
    }

    /// Extract variable name from ${VAR}
    fn extract_braced_var(&self, chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
        let mut name = String::new();
        while let Some(&c) = chars.peek() {
            if c == '}' {
                chars.next(); // consume '}'
                break;
            }
            name.push(c);
            chars.next();
        }
        name
    }

    /// Extract variable name from $VAR
    fn extract_var_name(&self, chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
        let mut name = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_alphanumeric() || c == '_' {
                name.push(c);
                chars.next();
            } else {
                break;
            }
        }
        name
    }

    /// Get hostname for prompt
    pub fn hostname(&self) -> String {
        self.get("HOSTNAME")
            .or_else(|| sys_info::hostname().ok())
            .unwrap_or_else(|| "localhost".to_string())
    }

    /// Get username for prompt
    pub fn username(&self) -> String {
        self.get("USER")
            .or_else(|| env::var("USER").ok())
            .unwrap_or_else(|| "user".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_set_get() {
        let mut env = Environment::new();
        env.set("TEST".to_string(), "value".to_string());
        assert_eq!(env.get("TEST"), Some("value".to_string()));
    }

    #[test]
    fn test_export() {
        let mut env = Environment::new();
        env.export("PATH".to_string(), "/bin".to_string());
        assert!(env.is_exported("PATH"));
        assert_eq!(env.get("PATH"), Some("/bin".to_string()));
    }

    #[test]
    fn test_unset() {
        let mut env = Environment::new();
        env.set("TEST".to_string(), "value".to_string());
        env.unset("TEST");
        assert_eq!(env.get("TEST"), None);
    }

    #[test]
    fn test_expand_variables() {
        let mut env = Environment::new();
        env.set("FOO".to_string(), "bar".to_string());
        assert_eq!(env.expand_variables("$FOO"), "bar");
        assert_eq!(env.expand_variables("${FOO}"), "bar");
        assert_eq!(env.expand_variables("echo $FOO"), "echo bar");
    }

    #[test]
    fn test_expand_tilde() {
        let mut env = Environment::new();
        env.set("HOME".to_string(), "/home/user".to_string());
        assert_eq!(env.expand_tilde("~"), "/home/user");
        assert_eq!(env.expand_tilde("~/docs"), "/home/user/docs");
    }
}
