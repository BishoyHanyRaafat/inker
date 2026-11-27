use apalis_core::backend::TaskResult;
use axum::{
    extract::{Query, State},
    response::sse::{Event, KeepAlive, Sse},
};
use futures_util::{StreamExt, stream::Stream};
use std::convert::Infallible;
use ulid::{DecodeError, Ulid};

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
    #[schema(value_type = String, example = "01ARZ3NDEKTSV4RRFFQ69G5FAV")]
    pub task_id: Ulid,
    pub attempt: usize,
    pub status: JobStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<AppJobResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl TryFrom<TaskResult<AppJobResult>> for JobTaskResult {
    type Error = DecodeError;

    fn try_from(task: TaskResult<AppJobResult>) -> Result<Self, DecodeError> {
        let (result, error) = match task.result {
            Ok(res) => (Some(res), None),
            Err(err) => (None, Some(err)),
        };
        Ok(Self {
            task_id: Ulid::from_string(&task.task_id.to_string())?,
            attempt: task.attempt,
            status: task.status.into(),
            result,
            error,
        })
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
    // _claims: Claims,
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
        "Job retrieved successfully",
        JobTaskResult::try_from(job)
            .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?,
    ))
}

/// SSE for the job
#[utoipa::path(
    get,
    path = "/api/v1/jobs",
    tag = "notes",
    security(
        ("bearer" = [])
    ),
    params(JobQuery),
    responses(
        (
            status = 200,
            description = "Server-Sent Events stream.

            Available events:

            - job: Emitted when the job completes successfully.
              Data: JobTaskResult (JSON).

            - error: Emitted when the job fails.
              Data: Error message (text).

            Example:

            event: job
            data: {\"status\":\"completed\"}

            event: error
            data: Job failed

            ",
            content_type = "text/event-stream",
            body = String
        )
    )
)]
#[axum::debug_handler]
pub async fn sse(
    _claims: Claims,
    State(state): State<AppState>,
    Query(query): Query<JobQuery>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut queue = state.queue_storage.lock().await;

    let stream = queue
        .wait_for_single(query)
        .map(|result| Ok(create_job_event(result)));

    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn create_job_event(result: Result<TaskResult<AppJobResult>, String>) -> Event {
    match result {
        Ok(job) => match JobTaskResult::try_from(job) {
            Ok(job_result) => match Event::default().json_data(job_result) {
                Ok(event) => event.event("job"),
                Err(error) => {
                    tracing::error!("Failed to serialize job event: {}", error);

                    Event::default().event("error").data("Something went wrong")
                }
            },
            Err(error) => {
                tracing::error!("Failed to convert job result: {}", error);

                Event::default().event("error").data("Something went wrong")
            }
        },
        Err(error) => Event::default().event("error").data(error),
    }
}
