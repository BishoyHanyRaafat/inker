use agentic_pipeline::{AgenticPipeline, MaterialNote};
use sea_orm::ActiveValue::Set;
use shared_worker::{SummaryGenerationJob, YoutubeError};
use tracing::instrument;
use uuid::Uuid;

use crate::{app_state::State, jobs::question_generation::extract_video_id};

// TODO: Transform to a workflow introducing caches
// Caches to
// 1. youtube transcript
// 2. Extractor
// 3. Summarized
// 4. Questioned
// Also:
// Migrate to repo interface
// rewrite the frontend
#[instrument]
pub async fn generate_summary(
    job: SummaryGenerationJob,
    app_state: State,
) -> Result<Uuid, YoutubeError> {
    let video_id = extract_video_id(&job.url).map_err(YoutubeError::InvalidUrl)?;
    let transcript = app_state
        .youtube_captions
        .fetch_captions(&video_id)
        .await
        .map_err(|e| {
            tracing::error!("Caption fetching failed: {e:#}");
            YoutubeError::CaptionsUnavailable
        })?;
    let pipeline = AgenticPipeline::new(transcript).await.map_err(|e| {
        tracing::error!("Pipeline initialization failed: {e}");
        YoutubeError::PipelineInitFailed
    })?;
    let extracted = pipeline.extract().await.map_err(|e| {
        tracing::error!("Transcript extraction failed: {e}");
        YoutubeError::TranscriptExtractionFailed
    })?;
    let summary = extracted
        .generate_notes_plan()
        .await
        .map_err(|e| {
            tracing::error!("Summary plan generation failed: {e}");
            YoutubeError::PlanGenerationFailed
        })?
        .generate_notes()
        .await
        .map_err(|e| {
            tracing::error!("Summary generation failed: {e}");
            YoutubeError::SummaryGenerationFailed
        })?;
    let MaterialNote {
        title,
        sections,
        coverage_notes,
        tags,
        description,
        subject,
        learning_objectives,
    } = summary.into_summary();

    let note = entities::note::ActiveModel {
        user_id: Set(job.user_id),
        title: Set(title.trim().to_string()),
        content: Set(sections
            .into_iter()
            .map(|section| section.content)
            .collect::<Vec<_>>()
            .join("<br>")),
        description: Set(Some(description)),
        subject: Set(Some(subject)),
        tags: Set(Some(tags.into())),
        coverage_notes: Set(Some(coverage_notes.into())),
        learning_objectives: Set(Some(learning_objectives.into())),
        ..Default::default()
    };
    app_state
        .db
        .create_summary_note(note)
        .await
        .map_err(|_| YoutubeError::SummaryGenerationFailed)
        .map(|s| s.id)
}
