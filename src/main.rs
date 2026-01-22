//! Rust Shell (rsh)
//!
//! A simple Unix shell implementation in Rust for learning purposes.

mod builtin;
mod env;
mod executor;
mod jobs;
mod parser;
mod pipeline;
mod redirect;

use env::Environment;
use executor::{Executor, reap_zombies};
use jobs::JobTable;
use parser::parse;
use rustyline::DefaultEditor;
use rustyline::error::ReadlineError;
use std::process::ExitCode;

/// Shell version
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Shell configuration
struct ShellConfig {
    /// Interactive mode
    interactive: bool,
    /// Verbose mode
    verbose: bool,
    /// Login shell
    login: bool,
}

impl Default for ShellConfig {
    fn default() -> Self {
        ShellConfig {
            interactive: true,
            verbose: false,
            login: false,
        }
    }
}

/// Main shell structure
struct Shell {
    /// Environment variables
    env: Environment,
    /// Job table
    jobs: JobTable,
    /// Command executor
    executor: Executor,
    /// Readline editor
    editor: DefaultEditor,
    /// Shell configuration
    config: ShellConfig,
}

impl Shell {
    /// Create a new shell instance
    fn new() -> Self {
        let mut editor = DefaultEditor::new().expect("Failed to initialize readline");

        // Load history from file if available
        let history_path = dirs::home_dir()
            .map(|p| p.join(".rsh_history"));
        if let Some(ref path) = history_path {
            let _ = editor.load_history(path);
        }

        Shell {
            env: Environment::new(),
            jobs: JobTable::new(),
            executor: Executor::new(),
            editor,
            config: ShellConfig::default(),
        }
    }

    /// Get the prompt string
    fn prompt(&self) -> String {
        let cwd = self.env.current_dir();
        let cwd_str = if let Ok(home) = std::env::var("HOME") {
            cwd.display().to_string().replace(&home, "~")
        } else {
            cwd.display().to_string()
        };

        let user = self.env.username();
        let hostname = self.env.hostname();

        // Simple bash-like prompt
        format!("\x1b[1;32m{}@{}\x1b[0m:\x1b[1;34m{}\x1b[0m$ ", user, hostname, cwd_str)
    }

    /// Read a line of input
    fn read_line(&mut self) -> Result<String, ReadlineError> {
        self.editor.readline(&self.prompt())
    }

    /// Execute a single command line
    fn execute_line(&mut self, line: &str) -> Result<Option<ExitCode>, String> {
        // Expand variables in the input
        let expanded = self.env.expand_variables(line);

        // Expand tilde
        let expanded = self.env.expand_tilde(&expanded);

        // Parse the command
        let input = parse(&expanded)?;

        // Execute the parsed input
        Ok(self.executor.execute(input, &mut self.env, &mut self.jobs))
    }

    /// Run the main REPL loop
    fn run(&mut self) -> ExitCode {
        // Print welcome message if interactive
        if self.config.interactive {
            println!("Rust Shell (rsh) v{}", VERSION);
            println!("Type 'help' for available commands\n");
        }

        loop {
            // Reap any zombie processes before reading input
            reap_zombies(&mut self.jobs);

            // Read input
            let line = match self.read_line() {
                Ok(l) => l,
                Err(ReadlineError::Eof) => {
                    // Ctrl+D - exit
                    println!();
                    break;
                }
                Err(ReadlineError::Interrupted) => {
                    // Ctrl+C - print newline and continue
                    println!();
                    continue;
                }
                Err(e) => {
                    eprintln!("rsh: readline error: {}", e);
                    break;
                }
            };

            let line = line.trim();

            // Skip empty lines and comments
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            // Add to history
            let _ = self.editor.add_history_entry(line.to_string());

            // Execute the command
            match self.execute_line(line) {
                Ok(Some(code)) => {
                    // Save history before exiting
                    self.save_history();
                    return code;
                }
                Ok(None) => {
                    // Continue
                }
                Err(e) => {
                    eprintln!("rsh: {}", e);
                }
            }
        }

        // Save history on normal exit
        self.save_history();

        ExitCode::SUCCESS
    }

    /// Save command history
    fn save_history(&mut self) {
        if let Some(home) = dirs::home_dir() {
            let history_path = home.join(".rsh_history");
            let _ = self.editor.save_history(&history_path);
        }
    }

    /// Load configuration files
    fn load_config(&mut self) {
        // Load ~/.rshrc if it exists
        if let Some(home) = dirs::home_dir() {
            let rc_path = home.join(".rshrc");
            if rc_path.exists() {
                if let Ok(content) = std::fs::read_to_string(&rc_path) {
                    for line in content.lines() {
                        let line = line.trim();
                        if !line.is_empty() && !line.starts_with('#') {
                            let _ = self.execute_line(line);
                        }
                    }
                }
            }
        }
    }

    /// Run shell with arguments (for script execution)
    fn run_script(&mut self, script_path: &str) -> ExitCode {
        self.config.interactive = false;

        match std::fs::read_to_string(script_path) {
            Ok(content) => {
                for line in content.lines() {
                    let line = line.trim();

                    // Skip empty lines and comments
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }

                    // Handle multi-line commands ending with backslash
                    // (for now, just execute line by line)

                    match self.execute_line(line) {
                        Ok(Some(code)) => return code,
                        Ok(None) => {}
                        Err(e) => {
                            eprintln!("rsh: {}:{}: {}", script_path, line, e);
                            return ExitCode::FAILURE;
                        }
                    }
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("rsh: {}: {}", script_path, e);
                ExitCode::FAILURE
            }
        }
    }
}

/// Print usage information
fn print_usage(program_name: &str) {
    println!("Usage: {} [options] [script_file]", program_name);
    println!();
    println!("Options:");
    println!("  -h, --help     Print this help message");
    println!("  -v, --version  Print version information");
    println!("  -c <command>   Execute command and exit");
    println!();
    println!("A simple Unix shell implementation in Rust.");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let program_name = &args[0];

    // Parse command line arguments
    let mut execute_command = None;
    let mut script_file = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage(program_name);
                return ExitCode::SUCCESS;
            }
            "-v" | "--version" => {
                println!("rsh v{}", VERSION);
                return ExitCode::SUCCESS;
            }
            "-c" => {
                if i + 1 < args.len() {
                    execute_command = Some(args[i + 1].clone());
                    i += 1;
                } else {
                    eprintln!("rsh: -c requires an argument");
                    return ExitCode::FAILURE;
                }
            }
            arg if arg.starts_with('-') => {
                eprintln!("rsh: invalid option: {}", arg);
                return ExitCode::FAILURE;
            }
            arg => {
                script_file = Some(arg.clone());
            }
        }
        i += 1;
    }

    let mut shell = Shell::new();
    shell.load_config();

    // Execute command or run shell
    if let Some(cmd) = execute_command {
        match shell.execute_line(&cmd) {
            Ok(Some(code)) => code,
            Ok(None) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rsh: {}", e);
                ExitCode::FAILURE
            }
        }
    } else if let Some(script) = script_file {
        shell.run_script(&script)
    } else {
        shell.run()
    }
}

// Temporary helper for home directory
mod dirs {
    use std::path::PathBuf;
    pub fn home_dir() -> Option<PathBuf> {
        std::env::var("HOME").ok().map(PathBuf::from)
    }
}
