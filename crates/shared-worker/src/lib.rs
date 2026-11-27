use agentic_pipeline::SectionQuestions;
use serde::{Deserialize, Serialize};
use strum::{Display, EnumString};
use thiserror::Error;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SummaryGenerationJob {
    pub url: String,
    pub user_id: uuid::Uuid,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct QuestionGenerationJob {
    pub url: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema, Clone)]
pub struct ScheduledQuestion {
    pub trigger_at: f64,
    pub questions: SectionQuestions,
}

#[derive(Debug, Error, Serialize, Deserialize, Clone)]
pub enum YoutubeError {
    #[error("Invalid YouTube URL: {0}")]
    InvalidUrl(String),

    #[error("Video not found")]
    VideoNotFound,

    #[error("Captions unavailable")]
    CaptionsUnavailable,

    #[error("Empty transcript")]
    EmptyTranscript,

    #[error("Transcript too large")]
    TranscriptTooLarge,

    #[error("Pipeline initialization failed")]
    PipelineInitFailed,

    #[error("Transcript extraction failed")]
    TranscriptExtractionFailed,

    #[error("Question generation failed")]
    QuestionGenerationFailed,

    #[error("Plan generation failed")]
    PlanGenerationFailed,

    #[error("Summary generation failed")]
    SummaryGenerationFailed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Display, EnumString, utoipa::ToSchema)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AvailableWorkers {
    SummaryGeneration,
    QuestionGeneration,
}
