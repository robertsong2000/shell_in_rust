//! Job control for shell
//!
//! Manages background and foreground jobs, process groups, and job state.

use std::collections::HashMap;

/// State of a job
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobState {
    /// Job is currently running
    Running,
    /// Job is stopped (e.g., via SIGTSTP)
    Stopped,
    /// Job completed successfully
    Done(i32),
    /// Job failed with an error
    Failed(String),
    /// Job was terminated by a signal
    Terminated(i32),
}

impl JobState {
    /// Check if job is still active (running or stopped)
    pub fn is_active(&self) -> bool {
        matches!(self, JobState::Running | JobState::Stopped)
    }

    /// Get exit code if job is done
    pub fn exit_code(&self) -> Option<i32> {
        match self {
            JobState::Done(code) => Some(*code),
            JobState::Terminated(signal) => Some(128 + signal),
            _ => None,
        }
    }
}

/// A job represents one or more commands in a pipeline
#[derive(Debug, Clone)]
pub struct Job {
    /// Job ID (assigned by shell)
    pub id: usize,
    /// Process group ID
    pub pgid: Option<u32>,
    /// The command string for display
    pub command: String,
    /// Current state of the job
    pub state: JobState,
    /// Whether this job runs in background
    pub background: bool,
    /// Process IDs in this job
    pub pids: Vec<u32>,
}

impl Job {
    /// Create a new job
    pub fn new(id: usize, command: String, background: bool) -> Self {
        Job {
            id,
            pgid: None,
            command,
            state: JobState::Running,
            background,
            pids: Vec::new(),
        }
    }

    /// Set the process group ID
    pub fn set_pgid(&mut self, pgid: u32) {
        self.pgid = Some(pgid);
    }

    /// Add a process ID to this job
    pub fn add_pid(&mut self, pid: u32) {
        self.pids.push(pid);
    }

    /// Update the job state
    pub fn set_state(&mut self, state: JobState) {
        self.state = state;
    }

    /// Check if job is active
    pub fn is_active(&self) -> bool {
        self.state.is_active()
    }

    /// Get a display string for the job state
    pub fn state_string(&self) -> &str {
        match self.state {
            JobState::Running => "Running",
            JobState::Stopped => "Stopped",
            JobState::Done(_) => "Done",
            JobState::Failed(_) => "Failed",
            JobState::Terminated(_) => "Terminated",
        }
    }

    /// Get job status string with exit code if applicable
    pub fn status_string(&self) -> String {
        match &self.state {
            JobState::Done(code) => format!("Done ({})", code),
            JobState::Terminated(signal) => format!("Terminated by signal {}", signal),
            JobState::Failed(msg) => format!("Failed: {}", msg),
            _ => self.state_string().to_string(),
        }
    }
}

/// Job table managing all jobs
#[derive(Debug, Default)]
pub struct JobTable {
    /// All jobs, indexed by job ID
    jobs: HashMap<usize, Job>,
    /// Next job ID to assign
    next_id: usize,
}

impl JobTable {
    /// Create a new empty job table
    pub fn new() -> Self {
        JobTable {
            jobs: HashMap::new(),
            next_id: 1,
        }
    }

    /// Add a new job and return its ID
    pub fn add(&mut self, mut job: Job) -> usize {
        job.id = self.next_id;
        self.jobs.insert(self.next_id, job);
        self.next_id += 1;
        self.next_id - 1
    }

    /// Remove a job from the table
    pub fn remove(&mut self, id: usize) -> Option<Job> {
        self.jobs.remove(&id)
    }

    /// Get a job by ID
    pub fn get(&self, id: usize) -> Option<&Job> {
        self.jobs.get(&id)
    }

    /// Get a mutable reference to a job by ID
    pub fn get_mut(&mut self, id: usize) -> Option<&mut Job> {
        self.jobs.get_mut(&id)
    }

    /// Get all jobs
    pub fn all(&self) -> Vec<&Job> {
        let mut jobs: Vec<&Job> = self.jobs.values().collect();
        jobs.sort_by_key(|j| j.id);
        jobs
    }

    /// Get all active jobs
    pub fn active(&self) -> Vec<&Job> {
        self.all().into_iter().filter(|j| j.is_active()).collect()
    }

    /// Get the most recent background job
    pub fn last_background(&self) -> Option<&Job> {
        self.all()
            .into_iter()
            .rev()
            .find(|j| j.background && j.is_active())
    }

    /// Get the most recent stopped job
    pub fn last_stopped(&self) -> Option<&Job> {
        self.all()
            .into_iter()
            .rev()
            .find(|j| matches!(j.state, JobState::Stopped))
    }

    /// Update job state and remove if no longer active
    pub fn update_state(&mut self, id: usize, state: JobState) -> Result<(), String> {
        if let Some(job) = self.get_mut(id) {
            job.set_state(state);
            Ok(())
        } else {
            Err(format!("job {} not found", id))
        }
    }

    /// Clean up completed jobs
    pub fn cleanup(&mut self) -> Vec<Job> {
        let mut completed = Vec::new();
        self.jobs.retain(|_, job| {
            if !job.is_active() {
                completed.push(job.clone());
                false
            } else {
                true
            }
        });
        completed
    }

    /// Get current working directory job was started in (not implemented yet)
    pub fn get_job_cwd(&self, _id: usize) -> Option<std::path::PathBuf> {
        // TODO: Track working directory for each job
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_job_creation() {
        let job = Job::new(1, "echo test".to_string(), false);
        assert_eq!(job.id, 1);
        assert_eq!(job.command, "echo test");
        assert!(!job.background);
        assert!(job.is_active());
    }

    #[test]
    fn test_job_table() {
        let mut table = JobTable::new();
        let job = Job::new(0, "sleep 10".to_string(), true);
        let id = table.add(job);
        assert_eq!(id, 1);
        assert!(table.get(id).is_some());
        assert!(table.get(999).is_none());
    }

    #[test]
    fn test_job_state() {
        let mut job = Job::new(1, "test".to_string(), false);
        job.set_state(JobState::Done(0));
        assert!(!job.is_active());
        assert_eq!(job.exit_code(), Some(0));
    }

    #[test]
    fn test_job_cleanup() {
        let mut table = JobTable::new();
        let mut job = Job::new(0, "done".to_string(), false);
        job.set_state(JobState::Done(0));
        table.add(job);
        assert_eq!(table.cleanup().len(), 1);
        assert_eq!(table.all().len(), 0);
    }
}
