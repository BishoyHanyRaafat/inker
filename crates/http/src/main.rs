#![allow(clippy::result_large_err)]
use apalis_postgres::{PgPool, PostgresStorage};
use axum::Router;
use axum::http::{HeaderValue, StatusCode};
use axum_otel::{AxumOtelOnFailure, AxumOtelSpanCreator, Level};
use dotenvy::dotenv;
use inker_http::apalis_config::PostgresJobQueue;
use repository::Repository;
use reqwest::Method;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use std::fs;
use std::{env, sync::Arc};
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use user_agent_parser::UserAgentParser;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::config::DEBUG;
use crate::logger::OnResponseLogger;
use crate::otel::init_tracing;
use crate::responses::ApiResponse;
pub use inker_http::OAuthProviderInfo;
use inker_http::{AppState, Providers, apalis_config};

mod apalis_frontend;
mod config;
mod errors;
mod logger;
mod openapi;
mod otel;
mod responses;
mod routes;

#[tokio::main]
async fn main() {
    if std::env::args().any(|arg| arg == "--openapi") {
        let openapi = openapi::ApiDoc::openapi();
        println!("{}", openapi.to_pretty_json().unwrap());
        return;
    }
    dotenv().ok();

    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let tracer_provider = init_tracing();
    let yaml_content = fs::read_to_string("resources/user_agent_regexes.yaml")
        .expect("Failed to read user agent regexes file");
    let ua_parser = Arc::new(UserAgentParser::from_str(yaml_content).unwrap());
    let db = Repository::connect(&database_url)
        .await
        .expect("Couldn't connect to the database");
    let pool = PgPool::connect(database_url.as_str())
        .await
        .expect("Couldn't connect to Apalis database");

    PostgresStorage::setup(&pool).await.unwrap();
    let backend = PostgresJobQueue::new(&pool);
    // Create the application state
    let app_state = AppState::new(
        db,
        ua_parser,
        Providers::default(),
        reqwest::Client::new(),
        Arc::new(Mutex::new(backend.clone())),
    );
    let default_route = Router::new();

    let http_router = crate::routes::get_route(app_state.clone());

    // Swagger UI configuration
    let app = {
        let base = default_route.merge(http_router).fallback(|| async {
            ApiResponse::<()>::error_response(
                StatusCode::NOT_FOUND,
                "The requested resource was not found".to_string(),
            )
        });

        if *DEBUG {
            base.merge(
                SwaggerUi::new("/swagger-ui")
                    .url("/api/v1/openapi.json", openapi::ApiDoc::openapi()),
            )
            .merge(apalis_frontend::router(backend))
        } else {
            base
        }
    };
    let cors = CorsLayer::new()
        .allow_origin([config::FRONTEND_URL
            .parse::<HeaderValue>()
            .expect("Invalid FRONTEND_URL")])
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::PATCH,
        ])
        .allow_headers([CONTENT_TYPE, AUTHORIZATION])
        .allow_credentials(true);

    let app_layer = app.layer(cors).layer(
        TraceLayer::new_for_http()
            .make_span_with(AxumOtelSpanCreator::new().level(Level::INFO))
            .on_response(OnResponseLogger)
            .on_failure(AxumOtelOnFailure::new()),
    );

    logger::print_routes(&app_layer);
    // run our app with hyper, listening globally on port 3000
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    // Use into_make_service_with_connect_info to enable IP-based rate limiting
    axum::serve(
        listener,
        app_layer.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .unwrap();

    let _ = tracer_provider.shutdown();
}
