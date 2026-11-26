use apalis_core::backend::TaskResult;
use axum::extract::{Query, State};

use crate::{
    AppState,
    apalis_config::{AppJobResult, JobQuery},
    errors::{AppError, AppErrorTrait, BaseError},
    responses::ApiResponse,
    routes::auth::models::Claims,
};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub enum JobStatus {
    Pending,
    Queued,
    Running,
    Done,
    Failed,
    Killed,
}

impl From<apalis_core::task::status::Status> for JobStatus {
    fn from(s: apalis_core::task::status::Status) -> Self {
        match s {
            apalis_core::task::status::Status::Pending => Self::Pending,
            apalis_core::task::status::Status::Queued => Self::Queued,
            apalis_core::task::status::Status::Running => Self::Running,
            apalis_core::task::status::Status::Done => Self::Done,
            apalis_core::task::status::Status::Failed => Self::Failed,
            apalis_core::task::status::Status::Killed => Self::Killed,
            _ => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JobTaskResult {
    #[schema(example = "01ARZ3NDEKTSV4RRFFQ69G5FAV")]
    pub task_id: String,
    pub attempt: usize,
    pub status: JobStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<AppJobResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl From<TaskResult<AppJobResult>> for JobTaskResult {
    fn from(task: TaskResult<AppJobResult>) -> Self {
        let (result, error) = match task.result {
            Ok(res) => (Some(res), None),
            Err(err) => (None, Some(err)),
        };
        Self {
            task_id: task.task_id.to_string(),
            attempt: task.attempt,
            status: task.status.into(),
            result,
            error,
        }
    }
}

/// Get a job
#[utoipa::path(
    get,
    path = "/api/v1/jobs",
    tag = "notes",
    security(
        ("bearer" = [])
    ),
    params(JobQuery),
    responses(
        (status = 200, body = ApiResponse<JobTaskResult>),
        (status = 404, description = "Resource not found", body = ApiResponse<String>),
        (status = 500, description = "Internal server error", body = ApiResponse<String>),
    )
)]
#[axum::debug_handler]
pub async fn get_job(
    _claims: Claims,
    State(state): State<AppState>,
    Query(query): Query<JobQuery>,
) -> Result<ApiResponse<JobTaskResult>, AppError> {
    let mut queue = state.queue_storage.lock().await;

    let job = queue
        .get_job(query)
        .await
        .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?
        .ok_or(BaseError::NotFound.get_response())?;

    Ok(ApiResponse::success_response(
        axum::http::StatusCode::OK,
        "Job Queue ",
        JobTaskResult::from(job),
    ))
}
