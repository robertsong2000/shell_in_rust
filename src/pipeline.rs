//! Pipeline execution
//!
//! Handles execution of command pipelines (cmd1 | cmd2 | cmd3)

use crate::executor::execute_single_command;
use crate::parser::Command;
use crate::env::Environment;
use crate::jobs::{Job, JobTable};
use libc::_exit;
use nix::unistd::{fork, ForkResult, pipe, dup2, Pid};
use nix::sys::wait::{waitpid, WaitStatus};
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::ExitCode;

/// Error that can occur during pipeline execution
#[derive(Debug)]
pub enum PipelineError {
    /// Pipe creation failed
    PipeFailed(nix::Error),
    /// Fork failed
    ForkFailed(nix::Error),
    /// Command execution failed
    ExecutionFailed(String),
    /// Wait failed
    WaitFailed(nix::Error),
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PipelineError::PipeFailed(e) => write!(f, "pipe failed: {}", e),
            PipelineError::ForkFailed(e) => write!(f, "fork failed: {}", e),
            PipelineError::ExecutionFailed(s) => write!(f, "execution failed: {}", s),
            PipelineError::WaitFailed(e) => write!(f, "wait failed: {}", e),
        }
    }
}

impl std::error::Error for PipelineError {}

/// Execute a pipeline of commands
pub fn execute_pipeline(
    commands: Vec<Command>,
    env: &mut Environment,
    jobs: &mut JobTable,
) -> Result<ExitCode, PipelineError> {
    if commands.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }

    if commands.len() == 1 {
        // Single command - use standard execution
        execute_single_command(&commands[0], env, jobs)
            .map_err(|e| PipelineError::ExecutionFailed(e))?;
        return Ok(ExitCode::SUCCESS);
    }

    // Create pipes between commands
    let num_pipes = commands.len() - 1;
    let mut pipes: Vec<(OwnedFd, OwnedFd)> = Vec::with_capacity(num_pipes);

    for _ in 0..num_pipes {
        let pipe_result = pipe().map_err(PipelineError::PipeFailed)?;
        pipes.push(pipe_result);
    }

    // Create a job for this pipeline
    let command_str = commands
        .iter()
        .map(|c| format!("{} {}", c.name, c.args.join(" ")))
        .collect::<Vec<_>>()
        .join(" | ");
    let mut job = Job::new(0, command_str, false);

    // Fork for each command in the pipeline
    let mut pids = Vec::new();
    let mut pgid: Option<u32> = None;

    for (i, cmd) in commands.iter().enumerate() {
        match unsafe { fork() } {
            Ok(ForkResult::Parent { child }) => {
                let pid = child.as_raw() as u32;
                pids.push(pid);
                job.add_pid(pid);

                // Set process group for first command
                if i == 0 {
                    pgid = Some(pid);
                    job.set_pgid(pid);
                }

                // Close pipe ends that the parent doesn't need
                if i < num_pipes {
                    // pipes[i] will be dropped when the vector is dropped
                }
            }
            Ok(ForkResult::Child) => {
                // Set process group
                if let Some(pgid) = pgid {
                    nix::unistd::setpgid(Pid::from_raw(0), Pid::from_raw(pgid as i32)).ok();
                } else {
                    // First process - make itself the leader
                    let pid = nix::unistd::getpid();
                    nix::unistd::setpgid(pid, pid).ok();
                    pgid = Some(pid.as_raw() as u32);
                }

                // Set up pipe redirections
                if i > 0 {
                    // Not the first command - redirect stdin from previous pipe
                    let prev_read = pipes[i - 1].0.as_raw_fd();
                    if dup2(prev_read, 0).is_err() {
                        unsafe { _exit(1) };
                    }
                }

                if i < num_pipes {
                    // Not the last command - redirect stdout to next pipe
                    let next_write = pipes[i].1.as_raw_fd();
                    if dup2(next_write, 1).is_err() {
                        unsafe { _exit(1) };
                    }
                }

                // Close all pipe fds - they'll be dropped when pipes is dropped
                drop(&pipes);

                // Execute the command
                let result = execute_single_command(cmd, env, jobs);
                match result {
                    Ok(_) => unsafe { _exit(0) },
                    Err(_) => unsafe { _exit(1) },
                }
            }
            Err(e) => {
                // Fork failed - clean up and return error
                return Err(PipelineError::ForkFailed(e));
            }
        }
    }

    // Add job to job table
    jobs.add(job);

    // Wait for all processes in the pipeline
    let mut exit_code = 0;
    for pid in pids {
        match waitpid(Pid::from_raw(pid as i32), None) {
            Ok(WaitStatus::Exited(_, code)) => {
                exit_code = code;
            }
            Ok(WaitStatus::Signaled(_, signal, _)) => {
                exit_code = 128 + signal as i32;
            }
            Ok(_) => {}
            Err(e) => return Err(PipelineError::WaitFailed(e)),
        }
    }

    Ok(ExitCode::from(exit_code as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_error_display() {
        let err = PipelineError::ExecutionFailed("test error".to_string());
        assert_eq!(format!("{}", err), "execution failed: test error");
    }
}
