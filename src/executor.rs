//! Command execution
//!
//! Executes parsed commands, handling built-ins, external programs,
//! redirections, and job control.

use crate::parser::{Command, Input};
use crate::env::Environment;
use crate::jobs::{Job, JobState, JobTable};
use crate::builtin::{is_builtin, get_builtin};
use crate::pipeline::execute_pipeline;
use std::path::PathBuf;
use std::process::ExitCode;
use libc::{c_char, c_void, execve, _exit};
use nix::unistd::{fork, ForkResult, dup2, Pid};
use nix::sys::wait::{waitpid, WaitStatus, WaitPidFlag};

/// Executor for shell commands
pub struct Executor {
    /// Last exit status
    last_status: i32,
}

impl Executor {
    /// Create a new executor
    pub fn new() -> Self {
        Executor { last_status: 0 }
    }

    /// Get the last exit status
    pub fn last_status(&self) -> i32 {
        self.last_status
    }

    /// Execute parsed input
    pub fn execute(
        &mut self,
        input: Input,
        env: &mut Environment,
        jobs: &mut JobTable,
    ) -> Option<ExitCode> {
        match input {
            Input::Empty => None,
            Input::Comment => None,
            Input::Single(cmd) => {
                match execute_single_command(&cmd, env, jobs) {
                    Ok(Some(code)) => {
                        // Command returned an exit code (e.g., `exit` command)
                        // This should propagate to exit the shell
                        Some(code)
                    }
                    Ok(None) => {
                        // Command executed successfully, no exit requested
                        None
                    }
                    Err(e) => {
                        self.last_status = 1;
                        eprintln!("rsh: {}", e);
                        None
                    }
                }
            }
            Input::Pipeline(cmds) => {
                match execute_pipeline(cmds, env, jobs) {
                    Ok(_code) => {
                        // Pipeline completed successfully
                        None
                    }
                    Err(e) => {
                        self.last_status = 1;
                        eprintln!("rsh: {}", e);
                        None
                    }
                }
            }
            Input::Sequence(inputs) => {
                for input in inputs {
                    if let Some(code) = self.execute(input, env, jobs) {
                        return Some(code);
                    }
                }
                None
            }
            Input::And(left, right) => {
                if let Some(code) = self.execute(*left, env, jobs) {
                    Some(code)
                } else if self.last_status == 0 {
                    self.execute(*right, env, jobs)
                } else {
                    None
                }
            }
            Input::Or(left, right) => {
                if let Some(code) = self.execute(*left, env, jobs) {
                    Some(code)
                } else if self.last_status != 0 {
                    self.execute(*right, env, jobs)
                } else {
                    None
                }
            }
        }
    }
}

impl Default for Executor {
    fn default() -> Self {
        Self::new()
    }
}

/// Execute a single command
pub fn execute_single_command(
    cmd: &Command,
    env: &mut Environment,
    jobs: &mut JobTable,
) -> Result<Option<ExitCode>, String> {
    // Check for built-in command
    if is_builtin(&cmd.name) {
        let builtin = get_builtin(&cmd.name).unwrap();
        let result = (builtin.func)(&cmd.args, env, jobs);

        return match result {
            Ok(code) => Ok(code),  // Return the Option<ExitCode> as-is
            Err(e) => Err(e),
        };
    }

    // External command - need to fork
    execute_external(cmd, env, jobs)?;
    Ok(None)  // External commands don't exit the shell
}

/// Execute an external command
fn execute_external(
    cmd: &Command,
    env: &mut Environment,
    jobs: &mut JobTable,
) -> Result<(), String> {
    // Find the command in PATH
    let program = find_command(&cmd.name, env)?;

    // Create a job for this command
    let command_str = format!("{} {}", cmd.name, cmd.args.join(" "));
    let mut job = Job::new(0, command_str, cmd.background);

    match unsafe { fork() } {
        Ok(ForkResult::Parent { child }) => {
            let pid = child.as_raw() as u32;
            job.add_pid(pid);
            job.set_pgid(pid);

            let job_id = job.id;

            // Add job to job table
            jobs.add(job);

            // Set up signal handling for foreground jobs
            if !cmd.background {
                // Wait for the child process
                wait_for_child(pid as i32)?;
                Ok(())
            } else {
                // Background job - don't wait
                println!("[{}] {}", job_id, pid);
                Ok(())
            }
        }
        Ok(ForkResult::Child) => {
            // Set process group
            nix::unistd::setpgid(Pid::from_raw(0), Pid::from_raw(0)).ok();

            // Apply redirections
            apply_redirections(cmd)?;

            // Execute the program
            exec_program(&program, &cmd.all_args(), env)?;
            unsafe { _exit(1) };
        }
        Err(e) => {
            return Err(format!("fork failed: {}", e));
        }
    }
}

/// Find a command in PATH
fn find_command(name: &str, env: &Environment) -> Result<PathBuf, String> {
    // If it's an absolute or relative path, use it directly
    if name.contains('/') {
        let path = PathBuf::from(name);
        if path.exists() {
            return Ok(path);
        }
        return Err(format!("{}: command not found", name));
    }

    // Search in PATH
    let path_env = env.get("PATH").unwrap_or_else(|| {
        "/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin".to_string()
    });

    for dir in path_env.split(':') {
        let full_path = PathBuf::from(dir).join(name);
        if full_path.exists() {
            return Ok(full_path);
        }
    }

    Err(format!("{}: command not found", name))
}

/// Execute a program (replaces current process)
fn exec_program(program: &PathBuf, args: &[String], env: &Environment) -> Result<(), String> {
    use std::ffi::CString;

    // Convert arguments to C strings
    let c_args: Vec<CString> = args
        .iter()
        .map(|s| CString::new(s.as_bytes()).unwrap())
        .collect();

    // Prepare argv (pointer array)
    let mut argv: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr() as *const c_char).collect();
    argv.push(std::ptr::null());

    // Get environment strings
    let env_strings = env.get_exports();
    let c_env: Vec<CString> = env_strings
        .iter()
        .map(|s| CString::new(s.as_bytes()).unwrap())
        .collect();

    let mut envp: Vec<*const c_char> = c_env.iter().map(|s| s.as_ptr() as *const c_char).collect();
    envp.push(std::ptr::null());

    // Execute
    unsafe {
        if execve(
            program.to_str().unwrap().as_ptr() as *const c_char,
            argv.as_ptr(),
            envp.as_ptr(),
        ) == -1
        {
            return Err(format!("exec failed: {}", std::io::Error::last_os_error()));
        }
    }

    Ok(())
}

/// Apply I/O redirections to current process
fn apply_redirections(cmd: &Command) -> Result<(), String> {
    use std::fs::OpenOptions;
    use std::os::fd::AsRawFd;

    for redir in &cmd.redirects {
        match redir {
            crate::redirect::Redirection::Stdin(path) => {
                let file = OpenOptions::new()
                    .read(true)
                    .open(path)
                    .map_err(|e| format!("{}: {}", path.display(), e))?;
                dup2(file.as_raw_fd(), 0).map_err(|e| format!("dup2 failed: {}", e))?;
            }
            crate::redirect::Redirection::Stdout(path) => {
                let file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(path)
                    .map_err(|e| format!("{}: {}", path.display(), e))?;
                dup2(file.as_raw_fd(), 1).map_err(|e| format!("dup2 failed: {}", e))?;
            }
            crate::redirect::Redirection::StdoutAppend(path) => {
                let file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| format!("{}: {}", path.display(), e))?;
                dup2(file.as_raw_fd(), 1).map_err(|e| format!("dup2 failed: {}", e))?;
            }
            crate::redirect::Redirection::Stderr(path) => {
                let file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(path)
                    .map_err(|e| format!("{}: {}", path.display(), e))?;
                dup2(file.as_raw_fd(), 2).map_err(|e| format!("dup2 failed: {}", e))?;
            }
            crate::redirect::Redirection::StderrAppend(path) => {
                let file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| format!("{}: {}", path.display(), e))?;
                dup2(file.as_raw_fd(), 2).map_err(|e| format!("dup2 failed: {}", e))?;
            }
            _ => {
                return Err(format!("unsupported redirection: {:?}", redir));
            }
        }
    }

    Ok(())
}

/// Wait for a child process to complete
fn wait_for_child(pid: i32) -> Result<i32, String> {
    loop {
        match waitpid(Pid::from_raw(pid), None) {
            Ok(WaitStatus::Exited(_, code)) => {
                return Ok(code);
            }
            Ok(WaitStatus::Signaled(_, signal, _)) => {
                return Ok(128 + signal as i32);
            }
            Ok(WaitStatus::Stopped(_, _)) => {
                // Child was stopped - send SIGCONT and continue waiting
                nix::sys::signal::kill(Pid::from_raw(pid), nix::sys::signal::Signal::SIGCONT).ok();
            }
            Ok(_) => {
                // Continue waiting
                continue;
            }
            Err(e) => {
                return Err(format!("waitpid failed: {}", e));
            }
        }
    }
}

/// Clean up zombie processes
pub fn reap_zombies(jobs: &mut JobTable) {
    loop {
        match waitpid(Pid::from_raw(-1), Some(WaitPidFlag::WNOHANG)) {
            Ok(WaitStatus::Exited(pid, code)) => {
                let pid_raw = pid.as_raw() as u32;
                // Collect job ids first to avoid borrow issues
                let job_ids: Vec<usize> = jobs.all()
                    .iter()
                    .filter(|job| job.pids.contains(&pid_raw))
                    .map(|job| job.id)
                    .collect();
                for job_id in job_ids {
                    jobs.update_state(job_id, JobState::Done(code)).ok();
                }
            }
            Ok(WaitStatus::Signaled(pid, signal, _)) => {
                let pid_raw = pid.as_raw() as u32;
                let job_ids: Vec<usize> = jobs.all()
                    .iter()
                    .filter(|job| job.pids.contains(&pid_raw))
                    .map(|job| job.id)
                    .collect();
                for job_id in job_ids {
                    jobs.update_state(job_id, JobState::Terminated(signal as i32)).ok();
                }
            }
            Ok(WaitStatus::Stopped(pid, _)) => {
                let pid_raw = pid.as_raw() as u32;
                let job_ids: Vec<usize> = jobs.all()
                    .iter()
                    .filter(|job| job.pids.contains(&pid_raw))
                    .map(|job| job.id)
                    .collect();
                for job_id in job_ids {
                    jobs.update_state(job_id, JobState::Stopped).ok();
                }
            }
            Ok(WaitStatus::StillAlive) | Ok(WaitStatus::Continued(_)) => {
                break;
            }
            Err(nix::errno::Errno::ECHILD) => {
                break;
            }
            Err(_) => {
                break;
            }
        }
    }

    // Clean up completed jobs
    jobs.cleanup();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_executor_creation() {
        let executor = Executor::new();
        assert_eq!(executor.last_status(), 0);
    }
}
