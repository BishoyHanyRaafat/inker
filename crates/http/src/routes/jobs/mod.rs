use crate::AppState;
use axum::{Router, routing::get};
mod jobs_handler;

pub fn router(app_state: AppState) -> Router {
    Router::new()
        .route("/", get(jobs_handler::get_job))
        // .route("/sse", get(jobs_handler::sse))
        .with_state(app_state)
}
