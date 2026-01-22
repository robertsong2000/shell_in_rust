//! Built-in commands implementation
//!
//! Implements shell built-in commands like cd, pwd, echo, exit, etc.

use crate::env::Environment;
use crate::jobs::JobTable;
use std::path::PathBuf;
use std::process::ExitCode;

/// Result of executing a built-in command
pub type BuiltinResult = Result<Option<ExitCode>, String>;

/// Built-in command function type
pub type BuiltinFn = fn(&[String], &mut Environment, &mut JobTable) -> BuiltinResult;

/// Information about a built-in command
#[derive(Clone)]
pub struct BuiltinInfo {
    /// Name of the command
    pub name: &'static str,
    /// Short description
    pub description: &'static str,
    /// Usage string
    pub usage: &'static str,
    /// The function to execute
    pub func: BuiltinFn,
}

/// Get all built-in commands
pub fn get_builtins() -> Vec<BuiltinInfo> {
    vec![
        BuiltinInfo {
            name: "cd",
            description: "Change the current directory",
            usage: "cd [dir]",
            func: builtin_cd,
        },
        BuiltinInfo {
            name: "pwd",
            description: "Print the current working directory",
            usage: "pwd",
            func: builtin_pwd,
        },
        BuiltinInfo {
            name: "echo",
            description: "Print arguments to stdout",
            usage: "echo [-n] [args...]",
            func: builtin_echo,
        },
        BuiltinInfo {
            name: "exit",
            description: "Exit the shell",
            usage: "exit [status]",
            func: builtin_exit,
        },
        BuiltinInfo {
            name: "export",
            description: "Set an environment variable",
            usage: "export NAME[=value]",
            func: builtin_export,
        },
        BuiltinInfo {
            name: "unset",
            description: "Unset a variable",
            usage: "unset name",
            func: builtin_unset,
        },
        BuiltinInfo {
            name: "env",
            description: "Print environment variables",
            usage: "env",
            func: builtin_env,
        },
        BuiltinInfo {
            name: "jobs",
            description: "List active jobs",
            usage: "jobs",
            func: builtin_jobs,
        },
        BuiltinInfo {
            name: "fg",
            description: "Bring a job to the foreground",
            usage: "fg [job_id]",
            func: builtin_fg,
        },
        BuiltinInfo {
            name: "bg",
            description: "Resume a stopped job in the background",
            usage: "bg [job_id]",
            func: builtin_bg,
        },
        BuiltinInfo {
            name: "help",
            description: "Display help information",
            usage: "help [command]",
            func: builtin_help,
        },
    ]
}

/// Check if a command name is a built-in
pub fn is_builtin(name: &str) -> bool {
    get_builtins().iter().any(|b| b.name == name)
}

/// Get a built-in command by name
pub fn get_builtin(name: &str) -> Option<BuiltinInfo> {
    get_builtins().into_iter().find(|b| b.name == name)
}

/// cd: Change directory
fn builtin_cd(args: &[String], env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    let target = if args.is_empty() {
        // No argument: go to home directory
        env.home_dir().ok_or("HOME not set")?
    } else {
        // Expand tilde and resolve path
        let path = env.expand_tilde(&args[0]);
        let path = PathBuf::from(path);

        if path.is_absolute() {
            path
        } else {
            // Relative to current directory
            env.current_dir().join(&path)
        }
    };

    // Check if directory exists
    if !target.exists() {
        return Err(format!("cd: {}: No such file or directory", target.display()));
    }

    if !target.is_dir() {
        return Err(format!("cd: {}: Not a directory", target.display()));
    }

    // Change directory
    std::env::set_current_dir(&target)
        .map_err(|e| format!("cd: {}: {}", target.display(), e))?;

    // Update PWD
    if let Ok(pwd) = std::env::current_dir() {
        env.export("PWD".to_string(), pwd.to_string_lossy().to_string());
    }

    Ok(None)
}

/// pwd: Print working directory
fn builtin_pwd(_args: &[String], env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    let cwd = env.current_dir();
    println!("{}", cwd.display());
    Ok(None)
}

/// echo: Print arguments
fn builtin_echo(args: &[String], _env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    let mut newline = true;
    let mut start = 0;

    if !args.is_empty() && args[0] == "-n" {
        newline = false;
        start = 1;
    }

    let output = args[start..].join(" ");
    if newline {
        println!("{}", output);
    } else {
        print!("{}", output);
    }

    Ok(None)
}

/// exit: Exit the shell
fn builtin_exit(args: &[String], _env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    let code = if args.is_empty() {
        0
    } else {
        args[0].parse::<i32>().unwrap_or(1)
    };
    Ok(Some(ExitCode::from(code as u8)))
}

/// export: Set environment variable
fn builtin_export(args: &[String], env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    for arg in args {
        if let Some((name, value)) = arg.split_once('=') {
            env.export(name.to_string(), value.to_string());
        } else {
            // Just mark as exported if no value
            env.mark_exported(arg);
        }
    }
    Ok(None)
}

/// unset: Unset variable
fn builtin_unset(args: &[String], env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    for arg in args {
        env.unset(arg);
    }
    Ok(None)
}

/// env: Print environment
fn builtin_env(_args: &[String], env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    for var in env.get_exports() {
        println!("{}", var);
    }
    Ok(None)
}

/// jobs: List active jobs
fn builtin_jobs(_args: &[String], _env: &mut Environment, jobs: &mut JobTable) -> BuiltinResult {
    let active = jobs.active();

    if active.is_empty() {
        println!("No active jobs");
        return Ok(None);
    }

    for job in active {
        let bg = if job.background { "&" } else { "" };
        println!("[{}] {} {} {}", job.id, job.state_string(), job.command, bg);
    }

    Ok(None)
}

/// fg: Bring job to foreground
fn builtin_fg(args: &[String], _env: &mut Environment, jobs: &mut JobTable) -> BuiltinResult {
    let job_id = if args.is_empty() {
        // Use most recent background job
        jobs.last_background()
            .ok_or("fg: no current job")?
            .id
    } else {
        args[0].parse::<usize>()
            .map_err(|_| format!("fg: {}: invalid job id", args[0]))?
    };

    let job = jobs.get(job_id)
        .ok_or_else(|| format!("fg: {}: no such job", job_id))?;

    // TODO: Implement actual foregrounding with process control
    println!("Bringing job {} to foreground: {}", job_id, job.command);

    Ok(None)
}

/// bg: Resume job in background
fn builtin_bg(args: &[String], _env: &mut Environment, jobs: &mut JobTable) -> BuiltinResult {
    let job_id = if args.is_empty() {
        // Use most recent stopped job
        jobs.last_stopped()
            .ok_or("bg: no stopped job")?
            .id
    } else {
        args[0].parse::<usize>()
            .map_err(|_| format!("bg: {}: invalid job id", args[0]))?
    };

    let job = jobs.get(job_id)
        .ok_or_else(|| format!("bg: {}: no such job", job_id))?;

    // TODO: Implement actual background resuming with signal (SIGCONT)
    println!("Resuming job {} in background: {}", job_id, job.command);

    Ok(None)
}

/// help: Display help
fn builtin_help(args: &[String], _env: &mut Environment, _jobs: &mut JobTable) -> BuiltinResult {
    if args.is_empty() {
        println!("Available built-in commands:");
        for builtin in get_builtins() {
            println!("  {:10} - {}", builtin.name, builtin.description);
        }
        println!("\nType 'help <command>' for more information on a specific command.");
    } else {
        let name = &args[0];
        if let Some(builtin) = get_builtin(name) {
            println!("{} - {}", builtin.name, builtin.description);
            println!("Usage: {}", builtin.usage);
        } else {
            return Err(format!("help: no help topics match '{}'", name));
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_builtin() {
        assert!(is_builtin("cd"));
        assert!(is_builtin("echo"));
        assert!(is_builtin("exit"));
        assert!(!is_builtin("ls"));
        assert!(!is_builtin("cat"));
    }

    #[test]
    fn test_echo() {
        let mut env = Environment::new();
        let mut jobs = JobTable::new();

        builtin_echo(&["hello".to_string(), "world".to_string()], &mut env, &mut jobs).unwrap();
        builtin_echo(&["-n".to_string(), "test".to_string()], &mut env, &mut jobs).unwrap();
    }
}
