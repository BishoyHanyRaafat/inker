use apalis_board::axum::{
    framework::{ApiBuilder, RegisterRoute},
    sse::TracingBroadcaster,
};
use axum::{
    Extension, Router,
    body::Body,
    http::Response,
    response::{IntoResponse, Redirect},
    routing::get,
};
use include_dir::{Dir, include_dir};
use reqwest::StatusCode;
use shared_worker::AvailableWorkers;

use crate::apalis_config::PostgresJobQueue;

static APALIS_DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/apalis-dist");

pub async fn serve_apalis_ui(uri: axum::http::Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches("/api/v1/apalis/ui/");
    let file = APALIS_DIST.get_file(path).or_else(|| {
        if path.is_empty() || !path.contains('.') {
            APALIS_DIST.get_file("index.html")
        } else {
            None
        }
    });

    match file {
        Some(file) => {
            let path_str = file.path().to_str().unwrap_or("");
            let content_type = if path_str.ends_with(".html") {
                "text/html; charset=utf-8"
            } else if path_str.ends_with(".js") {
                "application/javascript"
            } else if path_str.ends_with(".css") {
                "text/css"
            } else if path_str.ends_with(".wasm") {
                "application/wasm"
            } else {
                "application/octet-stream"
            };

            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header(axum::http::header::CONTENT_TYPE, content_type);

            if path_str.ends_with(".html") {
                builder = builder.header(axum::http::header::CACHE_CONTROL, "no-cache");
            } else if path_str.ends_with(".js")
                || path_str.ends_with(".css")
                || path_str.ends_with(".wasm")
            {
                builder = builder.header(
                    axum::http::header::CACHE_CONTROL,
                    "public, max-age=31536000, immutable",
                );
            }

            builder.body(Body::from(file.contents())).unwrap()
        }
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::empty())
            .unwrap(),
    }
}

#[allow(dead_code)]
pub fn router(backend: PostgresJobQueue) -> Router {
    let broadcaster = TracingBroadcaster::create();

    let apalis_api = ApiBuilder::new(Router::new())
        .register(
            &AvailableWorkers::QuestionGeneration.to_string(),
            backend.clone().question_generation_job(),
        )
        .register(
            &AvailableWorkers::SummaryGeneration.to_string(),
            backend.summary_generation_job(),
        )
        .build();
    Router::new()
        .route(
            "/apalis",
            axum::routing::get(|| async { Redirect::permanent("/api/v1/apalis/ui") }),
        )
        .route(
            "/api/v1/apalis/ui/",
            axum::routing::get(|| async { Redirect::permanent("/api/v1/apalis/ui") }),
        )
        .nest("/api/v1/apalis/backend", apalis_api)
        .route("/api/v1/apalis/ui", get(serve_apalis_ui))
        .route("/api/v1/apalis/ui/{*path}", get(serve_apalis_ui))
        .layer(Extension(broadcaster.clone()))
}
