#![allow(dead_code)]
use std::collections::HashMap;

use apalis_core::{
    backend::TaskResult,
    task::{Task, builder::TaskBuilder, task_id::TaskId},
};
use async_trait::async_trait;
use futures_util::stream::BoxStream;
use inker_http::apalis_config::{AppJob, AppJobResult, JobQuery, JobQueue};
use tokio::sync::Mutex;
use ulid::Ulid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryJobStatus {
    Pending,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone)]
struct MemoryJob {
    task: Task<AppJob>,
    status: MemoryJobStatus,
    result: Option<Result<AppJobResult, String>>,
    attempts: usize,
}

pub struct MemoryJobQueue {
    jobs: Mutex<HashMap<String, MemoryJob>>,
}

impl Default for MemoryJobQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryJobQueue {
    pub fn new() -> Self {
        Self {
            jobs: Mutex::new(HashMap::new()),
        }
    }

    /// Returns all original tasks.
    pub async fn jobs(&self) -> Vec<Task<AppJob>> {
        self.jobs
            .lock()
            .await
            .values()
            .map(|job| job.task.clone())
            .collect()
    }

    // Returns the original task by ID.
    pub async fn get_task(&self, id: &TaskId) -> Option<Task<AppJob>> {
        self.jobs
            .lock()
            .await
            .get(&id.to_string())
            .map(|job| job.task.clone())
    }

    /// Returns the number of jobs.
    pub async fn len(&self) -> usize {
        self.jobs.lock().await.len()
    }

    pub async fn is_empty(&self) -> bool {
        self.jobs.lock().await.is_empty()
    }

    /// Clears all jobs.
    pub async fn clear(&self) {
        self.jobs.lock().await.clear();
    }

    /// Changes the simulated lifecycle state.
    pub async fn set_status(&self, id: &TaskId, status: MemoryJobStatus) -> bool {
        let mut jobs = self.jobs.lock().await;

        if let Some(job) = jobs.get_mut(&id.to_string()) {
            job.status = status;
            true
        } else {
            false
        }
    }

    /// Marks a job as running.
    pub async fn start(&self, id: &TaskId) -> bool {
        let mut jobs = self.jobs.lock().await;

        if let Some(job) = jobs.get_mut(&id.to_string()) {
            job.status = MemoryJobStatus::Running;
            job.attempts += 1;
            true
        } else {
            false
        }
    }

    /// Completes a job with a successful result.
    pub async fn complete(&self, id: &TaskId, output: AppJobResult) -> bool {
        let mut jobs = self.jobs.lock().await;

        if let Some(job) = jobs.get_mut(&id.to_string()) {
            job.status = MemoryJobStatus::Done;
            job.result = Some(Ok(output));
            true
        } else {
            false
        }
    }

    /// Marks a job as failed.
    pub async fn fail(&self, id: &TaskId, error: impl Into<String>) -> bool {
        let mut jobs = self.jobs.lock().await;

        if let Some(job) = jobs.get_mut(&id.to_string()) {
            job.status = MemoryJobStatus::Failed;
            job.result = Some(Err(error.into()));
            true
        } else {
            false
        }
    }

    /// Replaces the output without changing the task.
    pub async fn set_result(&self, id: &TaskId, result: Result<AppJobResult, String>) -> bool {
        let mut jobs = self.jobs.lock().await;

        if let Some(job) = jobs.get_mut(&id.to_string()) {
            job.result = Some(result);
            true
        } else {
            false
        }
    }

    /// Simulates another execution attempt.
    pub async fn increment_attempt(&self, id: &TaskId) -> bool {
        let mut jobs = self.jobs.lock().await;

        if let Some(job) = jobs.get_mut(&id.to_string()) {
            job.attempts += 1;
            true
        } else {
            false
        }
    }

    /// Removes a job.
    pub async fn remove(&self, id: &TaskId) -> Option<Task<AppJob>> {
        self.jobs
            .lock()
            .await
            .remove(&id.to_string())
            .map(|job| job.task)
    }
}

#[async_trait]
impl JobQueue for MemoryJobQueue {
    async fn enqueue(&mut self, job: AppJob) -> Result<TaskId, String> {
        let id = TaskId::from_ulid(Ulid::generate());

        let task = TaskBuilder::new(job).task_id(id.clone()).build();

        self.jobs.lock().await.insert(
            id.to_string(),
            MemoryJob {
                task,
                status: MemoryJobStatus::Pending,
                result: None,
                attempts: 0,
            },
        );

        Ok(id)
    }

    async fn get_job(
        &mut self,
        job_query: JobQuery,
    ) -> Result<Option<TaskResult<AppJobResult>>, String> {
        let id_str = job_query.job_id.to_string();
        let jobs = self.jobs.lock().await;

        if let Some(job) = jobs.get(&id_str) {
            let status = match job.status {
                MemoryJobStatus::Pending => apalis_core::task::status::Status::Pending,
                MemoryJobStatus::Running => apalis_core::task::status::Status::Running,
                MemoryJobStatus::Done => apalis_core::task::status::Status::Done,
                MemoryJobStatus::Failed => apalis_core::task::status::Status::Failed,
            };

            let result = job.result.clone().unwrap_or_else(|| match job.status {
                MemoryJobStatus::Done => Err("Job finished without output".to_string()),
                _ => Err("Job is still in progress".to_string()),
            });

            Ok(Some(TaskResult {
                task_id: TaskId::from_string(id_str),
                attempt: job.attempts,
                status,
                result,
            }))
        } else {
            Ok(None)
        }
    }

    fn wait_for_single(
        &mut self,
        _job_query: JobQuery,
    ) -> BoxStream<'static, Result<TaskResult<AppJobResult>, String>> {
        todo!()
    }
}
