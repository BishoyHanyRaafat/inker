use axum::{Json, extract::State};
use shared_worker::{AvailableWorkers, QuestionGenerationJob, SummaryGenerationJob};
use tracing::instrument;

use crate::{
    AppState,
    apalis_config::AppJob,
    errors::{AppError, AppErrorTrait, BaseError},
    responses::ApiResponse,
    routes::{
        auth::models::Claims,
        yt_material::models::{TaskResponse, YouTubeQuestionsRequest},
    },
};

#[utoipa::path(
    post,
    path = "/api/v1/yt/questions",
    tag = "YouTube",
    security(("bearer" = [])),
    request_body(
        content = YouTubeQuestionsRequest,
        description = "YouTube video URL",
        content_type = "application/json"
    ),
    responses(
        (
            status = 200,
            description = "Successfully queued question generation task",
            body = ApiResponse<TaskResponse>
        ),
        (
            status = 500,
            description = "Question generation task enqueue failed",
            body = ApiResponse<String>
        )
    )
)]
#[instrument]
#[axum::debug_handler]
pub async fn yt_question_handler(
    _claims: Claims,
    State(app_state): State<AppState>,
    Json(payload): Json<YouTubeQuestionsRequest>,
) -> Result<ApiResponse<TaskResponse>, AppError> {
    let mut queue = app_state.queue_storage.lock().await;

    let task_id = queue
        .enqueue(AppJob::QuestionGenerationJob(QuestionGenerationJob {
            url: payload.url,
        }))
        .await
        .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?;

    Ok(ApiResponse::success_response(
        axum::http::StatusCode::OK,
        "Question generation task queued successfully",
        TaskResponse::new(task_id, AvailableWorkers::QuestionGeneration),
    ))
}

// TODO: Add the user id to the metadata so we can make sure the user only access his jobs
#[utoipa::path(
    post,
    path = "/api/v1/yt/summary",
    tag = "YouTube",
    security(("bearer" = [])),
    request_body(
        content = YouTubeQuestionsRequest,
        description = "YouTube video URL",
        content_type = "application/json"
    ),
    responses(
        (
            status = 200,
            description = "Successfully queued summary generation task",
            body = ApiResponse<TaskResponse>
        ),
        (
            status = 500,
            description = "Summary generation task enqueue failed",
            body = ApiResponse<String>
        )
    )
)]
#[instrument]
#[axum::debug_handler]
pub async fn yt_summary_handler(
    claims: Claims,
    State(app_state): State<AppState>,
    Json(payload): Json<YouTubeQuestionsRequest>,
) -> Result<ApiResponse<TaskResponse>, AppError> {
    let mut queue = app_state.queue_storage.lock().await;

    let task_id = queue
        .enqueue(AppJob::SummaryGenerationJob(SummaryGenerationJob {
            url: payload.url,
            user_id: claims.user_id,
        }))
        .await
        .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?;

    Ok(ApiResponse::success_response(
        axum::http::StatusCode::OK,
        "Summary generation task queued successfully",
        TaskResponse::new(task_id, AvailableWorkers::SummaryGeneration),
    ))
}
