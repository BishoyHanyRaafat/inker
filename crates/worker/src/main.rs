use anyhow::Result;
use apalis::{
    layers::{WorkerBuilderExt, retry::RetryPolicy},
    prelude::{ParallelizeExt, WorkerBuilder},
};
use apalis_postgres::PostgresStorage;
use sea_orm::Database;
use shared_worker::Workers;
use sqlx::PgPool;
use std::sync::Arc;
use yt_processing::YouTubeCaptions;

use worker::{
    app_state::AppState,
    config,
    jobs::{generate_questions, generate_summary},
};
const CPUN: usize = 9;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    let config = config::Config::from_env()?;
    let pool = PgPool::connect(&config.database_url)
        .await
        .expect("Couldn't connect to Apalis database");

    let question_storage = PostgresStorage::new(&pool);
    let summary_storage = PostgresStorage::new(&pool);

    let app_state = Arc::new(AppState {
        youtube_captions: YouTubeCaptions::new().unwrap(),
        db: Database::connect(config.database_url)
            .await
            .expect("Couldn't connect to the database"),
    });
    tracing::info!("Worker starting...");

    let summary_worker = WorkerBuilder::new(Workers::SummaryGeneration.to_string())
        .backend(summary_storage)
        .parallelize(tokio::spawn)
        .concurrency(CPUN)
        .retry(RetryPolicy::retries(0))
        .enable_tracing()
        .data(app_state.clone())
        .build(generate_summary)
        .run();

    let question_worker = WorkerBuilder::new(Workers::QuestionGeneration.to_string())
        .backend(question_storage)
        .parallelize(tokio::spawn)
        .concurrency(CPUN)
        .retry(RetryPolicy::retries(0))
        .enable_tracing()
        .data(app_state.clone())
        .build(generate_questions)
        .run();

    tokio::try_join!(summary_worker, question_worker)?;
    Ok(())
}
