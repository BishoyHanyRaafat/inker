use apalis::prelude::{TaskBuilder, TaskId, TaskSink};
use apalis_core::backend::{TaskResult, WaitForCompletion};
use apalis_postgres::{PgPool, PostgresStorage};
use async_trait::async_trait;
use serde::Deserialize;
use shared_worker::{QuestionGenerationJob, ScheduledQuestion, SummaryGenerationJob};
use ulid::Ulid;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresJobQueue {
    question_generation_job: PostgresStorage<QuestionGenerationJob>,
    summary_generation_job: PostgresStorage<SummaryGenerationJob>,
}
impl PostgresJobQueue {
    pub fn new(pool: &PgPool) -> Self {
        Self {
            question_generation_job: PostgresStorage::new(pool),
            summary_generation_job: PostgresStorage::new(pool),
        }
    }
    pub fn question_generation_job(self) -> PostgresStorage<QuestionGenerationJob> {
        self.question_generation_job
    }

    pub fn summary_generation_job(self) -> PostgresStorage<SummaryGenerationJob> {
        self.summary_generation_job
    }
}
#[allow(clippy::double_must_use)]
#[async_trait]
pub trait JobQueue: Send + Sync {
    async fn enqueue(&mut self, job: AppJob) -> Result<TaskId, String>;

    async fn get_job(
        &mut self,
        job_query: JobQuery,
    ) -> Result<Option<TaskResult<AppJobResult>>, String>;
}

#[derive(Clone, Debug)]
pub enum AppJob {
    SummaryGenerationJob(SummaryGenerationJob),
    QuestionGenerationJob(QuestionGenerationJob),
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize, ToSchema)]
pub enum AppJobResult {
    QuestionGeneration(Vec<ScheduledQuestion>),
    SummaryGeneration(Uuid),
}

#[derive(Deserialize, IntoParams)]
pub struct JobQuery {
    pub job_type: JobType,
    #[param(value_type = String, example = "01ARZ3NDEKTSV4RRFFQ69G5FAV")]
    pub job_id: ulid::Ulid,
}

#[derive(Deserialize, ToSchema)]
pub enum JobType {
    SummaryGenerationJob,
    QuestionGenerationJob,
}

#[async_trait]
impl JobQueue for PostgresJobQueue {
    async fn enqueue(&mut self, job: AppJob) -> Result<TaskId, String> {
        let id = TaskId::from_ulid(Ulid::generate());

        match job {
            AppJob::SummaryGenerationJob(job) => {
                let task = TaskBuilder::new(job).task_id(id.clone()).build();
                self.summary_generation_job
                    .push_task(task)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            AppJob::QuestionGenerationJob(job) => {
                let task = TaskBuilder::new(job).task_id(id.clone()).build();
                self.question_generation_job
                    .push_task(task)
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }

        Ok(id)
    }

    async fn get_job(
        &mut self,
        job_query: JobQuery,
    ) -> Result<Option<TaskResult<AppJobResult>>, String> {
        let id = TaskId::from_ulid(job_query.job_id);

        match job_query.job_type {
            JobType::QuestionGenerationJob => {
                let results: Vec<TaskResult<Vec<ScheduledQuestion>>> = self
                    .question_generation_job
                    .check_status(vec![id])
                    .await
                    .map_err(|e| e.to_string())?;

                Ok(results.into_iter().next().map(|s| TaskResult {
                    task_id: s.task_id,
                    attempt: s.attempt,
                    status: s.status,
                    result: s.result.map(AppJobResult::QuestionGeneration),
                }))
            }

            JobType::SummaryGenerationJob => {
                let results: Vec<TaskResult<Uuid>> = self
                    .summary_generation_job
                    .check_status(vec![id])
                    .await
                    .map_err(|e| e.to_string())?;

                Ok(results.into_iter().next().map(|s| TaskResult {
                    task_id: s.task_id,
                    attempt: s.attempt,
                    status: s.status,
                    result: s.result.map(AppJobResult::SummaryGeneration),
                }))
            }
        }
    }
}
