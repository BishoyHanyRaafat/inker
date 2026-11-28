use agentic_pipeline::{AgenticPipeline, SectionQuestions, pipeline::ExtractedConcept};
use anyhow::Result;
use shared_worker::{QuestionGenerationJob, ScheduledQuestion, YoutubeError};
use tracing::instrument;

use crate::app_state::State;

#[instrument]
pub async fn generate_questions(
    job: QuestionGenerationJob,
    app_state: State,
) -> Result<Vec<ScheduledQuestion>, YoutubeError> {
    let video_id = extract_video_id(&job.url).map_err(YoutubeError::InvalidUrl)?;
    let transcript = app_state
        .youtube_captions
        .fetch_captions(&video_id)
        .await
        .map_err(|e| {
            tracing::error!("Caption fetching failed: {e}");
            YoutubeError::CaptionsUnavailable
        })?;
    let pipeline = AgenticPipeline::new(transcript).await.map_err(|e| {
        tracing::error!("Pipeline initialization failed: {e}");
        YoutubeError::PipelineInitFailed
    })?;
    let outline = pipeline.extract().await.map_err(|e| {
        tracing::error!("Transcript extraction failed: {e}");
        YoutubeError::TranscriptExtractionFailed
    })?;
    let questions = outline.generate_questions().await.map_err(|e| {
        tracing::error!("Question generation failed: {e}");
        YoutubeError::QuestionGenerationFailed
    })?;
    Ok(build_schedule(questions.questions(), questions.concepts()))
}

pub fn extract_video_id(input: &str) -> Result<String, String> {
    let url = url::Url::parse(input).map_err(|_| "Invalid YouTube URL".to_owned())?;

    let host = url.host_str().ok_or("Invalid YouTube URL")?;

    let id = match host {
        "youtu.be" => url.path_segments().and_then(|mut segments| segments.next()),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => {
            if url.path() == "/watch" {
                url.query_pairs()
                    .find(|(key, _)| key == "v")
                    .map(|(_, value)| value)
                    .map(|v| Box::leak(v.into_owned().into_boxed_str()) as &str)
            } else {
                url.path_segments().and_then(|mut segments| {
                    let first = segments.next()?;

                    match first {
                        "embed" | "shorts" | "live" => segments.next(),
                        _ => None,
                    }
                })
            }
        }
        _ => return Err("Unsupported YouTube URL".to_owned()),
    };

    id.map(str::to_owned)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "Could not extract YouTube video ID".to_owned())
}

pub fn build_schedule(
    questions: &[SectionQuestions],
    concepts: &[ExtractedConcept],
) -> Vec<ScheduledQuestion> {
    questions
        .iter()
        .zip(concepts.iter())
        .filter_map(|(questions, concept)| {
            let start = concept.meta.start_time;
            let end = concept.meta.end_time;

            let duration = end - start;
            let trigger_at = start + duration * 0.8;

            if !start.is_finite()
                || !end.is_finite()
                || !duration.is_finite()
                || duration <= 0.0
                || !trigger_at.is_finite()
                || trigger_at < 0.0
            {
                return None;
            }

            Some(ScheduledQuestion {
                trigger_at,
                questions: questions.clone(),
            })
        })
        .collect()
}
