use apalis::prelude::{TaskBuilder, TaskId, TaskSink};
use apalis_core::backend::{TaskResult, WaitForCompletion};
use apalis_postgres::{PgPool, PostgresStorage};
use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use serde::Deserialize;
use shared_worker::{
    AvailableWorkers, QuestionGenerationJob, ScheduledQuestion, SummaryGenerationJob,
};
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

    fn wait_for_single(
        &mut self,
        job_query: JobQuery,
    ) -> BoxStream<'static, Result<TaskResult<AppJobResult>, String>>;
}

#[derive(Clone, Debug)]
pub enum AppJob {
    SummaryGenerationJob(SummaryGenerationJob),
    QuestionGenerationJob(QuestionGenerationJob),
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize, ToSchema)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum AppJobResult {
    QuestionGeneration(Vec<ScheduledQuestion>),
    SummaryGeneration(Uuid),
}

#[derive(Deserialize, IntoParams, Debug)]
pub struct JobQuery {
    pub job_type: AvailableWorkers,
    #[param(value_type = String, example = "01ARZ3NDEKTSV4RRFFQ69G5FAV")]
    pub job_id: ulid::Ulid,
}

#[async_trait]
impl JobQueue for PostgresJobQueue {
    async fn enqueue(&mut self, job: AppJob) -> Result<TaskId, String> {
        let id = TaskId::from_ulid(Ulid::generate());

        match job {
            AppJob::SummaryGenerationJob(job) => {
                let task = TaskBuilder::new(job)
                    .task_id(id.clone())
                    .max_attempts(1)
                    .build();
                self.summary_generation_job
                    .push_task(task)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            AppJob::QuestionGenerationJob(job) => {
                let task = TaskBuilder::new(job)
                    .task_id(id.clone())
                    .max_attempts(1)
                    .build();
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
            AvailableWorkers::QuestionGeneration => {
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

            AvailableWorkers::SummaryGeneration => {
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
    fn wait_for_single(
        &mut self,
        job_query: JobQuery,
    ) -> BoxStream<'static, Result<TaskResult<AppJobResult>, String>> {
        let id = TaskId::from_ulid(job_query.job_id);

        match job_query.job_type {
            AvailableWorkers::QuestionGeneration => self
                .question_generation_job
                .wait_for_single(id)
                .map(|result| {
                    result
                        .map(|s| TaskResult {
                            task_id: s.task_id,
                            attempt: s.attempt,
                            status: s.status,
                            result: s.result.map(AppJobResult::QuestionGeneration),
                        })
                        .map_err(|e| e.to_string())
                })
                .boxed(),

            AvailableWorkers::SummaryGeneration => self
                .summary_generation_job
                .wait_for_single(id)
                .map(|result| {
                    result
                        .map(|s| TaskResult {
                            task_id: s.task_id,
                            attempt: s.attempt,
                            status: s.status,
                            result: s.result.map(AppJobResult::SummaryGeneration),
                        })
                        .map_err(|e| e.to_string())
                })
                .boxed(),
        }
    }
}
