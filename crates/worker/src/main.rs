use anyhow::Result;
use apalis::{
    layers::{WorkerBuilderExt, retry::RetryPolicy},
    prelude::{BackendFactory, ParallelizeExt, WorkerBuilder},
};
use apalis_postgres::factory::PostgresStorageFactory;
use shared_worker::AvailableWorkers;
use sqlx::PgPool;
use std::sync::Arc;
use yt_processing::YouTubeCaptions;

use worker::{
    app_state::AppState,
    config,
    jobs::{generate_questions, generate_summary},
    otel::init_tracing,
};
const CPUN: usize = 7;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let tracing_sub = init_tracing();

    let config = config::Config::from_env()?;
    let pool = PgPool::connect(&config.database_url)
        .await
        .expect("Couldn't connect to Apalis database");

    let mut factory = PostgresStorageFactory::new(pool);
    let question_storage = factory.create().unwrap();
    let summary_storage = factory.create().unwrap();

    let app_state = Arc::new(AppState {
        youtube_captions: YouTubeCaptions::new().unwrap(),
        db: repository::Repository::connect(&config.database_url)
            .await
            .expect("Couldn't connect to the database"),
    });
    tracing::info!("Worker starting...");

    let summary_worker = WorkerBuilder::new(AvailableWorkers::SummaryGeneration.to_string())
        .backend(summary_storage)
        .parallelize(tokio::spawn)
        .concurrency(CPUN)
        .retry(RetryPolicy::retries(0))
        .enable_tracing()
        .data(app_state.clone())
        .build(generate_summary);

    let question_worker = WorkerBuilder::new(AvailableWorkers::QuestionGeneration.to_string())
        .backend(question_storage)
        .parallelize(tokio::spawn)
        .concurrency(CPUN)
        .retry(RetryPolicy::retries(0))
        .enable_tracing()
        .data(app_state.clone())
        .build(generate_questions);

    tokio::try_join!(summary_worker.run(), question_worker.run()).unwrap();
    tracing_sub.shutdown().unwrap();
    Ok(())
}
