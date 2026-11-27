use anyhow::Result;
use apalis::{
    layers::{WorkerBuilderExt, retry::RetryPolicy},
    prelude::{BackendFactory, ParallelizeExt, WorkerBuilder},
};
use apalis_postgres::factory::PostgresStorageFactory;
use sea_orm::Database;
use shared_worker::AvailableWorkers;
use sqlx::PgPool;
use std::sync::Arc;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use yt_processing::YouTubeCaptions;

use worker::{
    app_state::AppState,
    config,
    jobs::{generate_questions, generate_summary},
};
const CPUN: usize = 7;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "agentic_pipeline=info,rig=info".into()),
        )
        .init();

    let config = config::Config::from_env()?;
    let pool = PgPool::connect(&config.database_url)
        .await
        .expect("Couldn't connect to Apalis database");

    let mut factory = PostgresStorageFactory::new(pool);
    let question_storage = factory.create().unwrap();
    let summary_storage = factory.create().unwrap();

    let app_state = Arc::new(AppState {
        youtube_captions: YouTubeCaptions::new().unwrap(),
        db: Database::connect(config.database_url)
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
    Ok(())
}
