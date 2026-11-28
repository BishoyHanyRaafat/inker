use crate::apalis_config::AppJobResult;
use crate::config::VERSION;
use crate::responses::ApiResponse;
use crate::routes::auth::handler;
use crate::routes::auth::models::{
    Auth, LoginUser, ProviderPath, ProviderQuery, SeededUser, Token,
};
use crate::routes::auth::provider;
use crate::routes::jobs::jobs_handler::{self, JobStatus, JobTaskResult};
use crate::routes::notes::models::{PatchedNote, SeededNote};
use crate::routes::notes::notes_handler;
use crate::routes::yt_material::models::{
    TaskResponse, YouTubeQuestionsRequest, YouTubeQuestionsResponse,
};
use crate::routes::yt_material::routes;
use entities::sea_orm_active_enums::OauthProvider;
use inker_http::routes::jobs::jobs_handler::{JobSseError, JobSseErrorCode};
use inker_http::routes::notes::models::Note;
use shared_worker::ScheduledQuestion;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(
        handler::login,
        handler::signup,
        handler::refreshtoken,
        provider::provider_handler,
        notes_handler::get_notes,
        notes_handler::get_note_by_id,
        notes_handler::create_note,
        notes_handler::patch_note,
        routes::yt_question_handler,
        routes::yt_summary_handler,
        jobs_handler::sse,
        jobs_handler::get_job,
    ),
    components(schemas(
        ApiResponse<Auth>,
        ApiResponse<String>,
        ApiResponse<Vec<Note>>,
        ApiResponse<Note>,
        ApiResponse<TaskResponse>,
        ApiResponse<JobTaskResult>,
        TaskResponse,
        JobTaskResult,
        JobStatus,
        AppJobResult,
        PatchedNote,
        Auth,
        Token,
        SeededUser,
        LoginUser,
        ProviderPath,
        ProviderQuery,
        OauthProvider,
        SeededNote,
        YouTubeQuestionsRequest,
        YouTubeQuestionsResponse,
        ScheduledQuestion,
        JobSseError,
        JobSseErrorCode
    )),
    tags(
        (name = "auth", description = "Authentication endpoints"),
        (name = "notes", description = "Notes and blocks management endpoints"),
        (name = "interactive", description = "Interactive streaming endpoints"),
        (name = "ws", description = "WebSocket endpoints"),
        (name = "YouTube", description = "YouTube material processing endpoints"),
        (name = "jobs", description = "Background job status endpoints"),
    ),
    info(
        title = "Inker API",
        description = "API documentation for Inker service",
        version = VERSION,
    )
)]
pub struct ApiDoc;
