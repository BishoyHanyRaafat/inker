use std::sync::Arc;

use agentic_pipeline::{
    SectionQuestions,
    pipeline::{Concepts, ExtractedConcept, ExtractedConceptMetaData},
};
use apalis::prelude::Data;
use sea_orm::{DatabaseBackend, MockDatabase};
use shared_worker::{AvailableWorkers, QuestionGenerationJob, SummaryGenerationJob, YoutubeError};
use uuid::Uuid;
use worker::{
    app_state::AppState,
    config::Config,
    jobs::{build_schedule, extract_video_id, generate_questions, generate_summary},
};
use yt_processing::YouTubeCaptions;

#[test]
fn test_extract_video_id_standard_urls() {
    let urls = [
        ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
        ("https://youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
        ("https://m.youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
        (
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s&feature=shared",
            "dQw4w9WgXcQ",
        ),
    ];

    for (url, expected) in urls {
        assert_eq!(
            extract_video_id(url).unwrap(),
            expected,
            "Failed for URL: {url}"
        );
    }
}

#[test]
fn test_extract_video_id_short_urls() {
    let urls = [
        ("https://youtu.be/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
        ("https://youtu.be/dQw4w9WgXcQ?t=10", "dQw4w9WgXcQ"),
    ];

    for (url, expected) in urls {
        assert_eq!(
            extract_video_id(url).unwrap(),
            expected,
            "Failed for URL: {url}"
        );
    }
}

#[test]
fn test_extract_video_id_embed_shorts_live() {
    let urls = [
        ("https://www.youtube.com/embed/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
        ("https://www.youtube.com/shorts/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
        ("https://www.youtube.com/live/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
    ];

    for (url, expected) in urls {
        assert_eq!(
            extract_video_id(url).unwrap(),
            expected,
            "Failed for URL: {url}"
        );
    }
}

#[test]
fn test_extract_video_id_invalid_urls() {
    let invalid_urls = [
        "",
        "not-a-valid-url",
        "https://vimeo.com/12345678",
        "https://www.youtube.com/watch", // no ?v= param
        "https://www.youtube.com/about",
        "https://example.com/watch?v=dQw4w9WgXcQ",
    ];

    for url in invalid_urls {
        assert!(
            extract_video_id(url).is_err(),
            "Expected error for URL: {url}"
        );
    }
}

#[test]
fn test_build_schedule_valid() {
    let questions = vec![
        SectionQuestions {
            cloze: vec![],
            flashcards: vec![],
            open_ended: vec![],
        },
        SectionQuestions {
            cloze: vec![],
            flashcards: vec![],
            open_ended: vec![],
        },
    ];

    let concepts = vec![
        ExtractedConcept {
            id: 1,
            concepts: Concepts { concepts: vec![] },
            meta: ExtractedConceptMetaData {
                transcript_content: "First concept".into(),
                start_time: 10.0,
                end_time: 20.0, // duration = 10, trigger = 10 + 10 * 0.8 = 18.0
            },
        },
        ExtractedConcept {
            id: 2,
            concepts: Concepts { concepts: vec![] },
            meta: ExtractedConceptMetaData {
                transcript_content: "Second concept".into(),
                start_time: 50.0,
                end_time: 100.0, // duration = 50, trigger = 50 + 50 * 0.8 = 90.0
            },
        },
    ];

    let scheduled = build_schedule(&questions, &concepts);
    assert_eq!(scheduled.len(), 2);
    assert!((scheduled[0].trigger_at - 18.0).abs() < 1e-6);
    assert!((scheduled[1].trigger_at - 90.0).abs() < 1e-6);
}

#[test]
fn test_build_schedule_filters_invalid_durations() {
    let questions = vec![
        SectionQuestions {
            cloze: vec![],
            flashcards: vec![],
            open_ended: vec![],
        },
        SectionQuestions {
            cloze: vec![],
            flashcards: vec![],
            open_ended: vec![],
        },
        SectionQuestions {
            cloze: vec![],
            flashcards: vec![],
            open_ended: vec![],
        },
    ];

    let concepts = vec![
        ExtractedConcept {
            id: 1,
            concepts: Concepts { concepts: vec![] },
            meta: ExtractedConceptMetaData {
                transcript_content: "Zero duration".into(),
                start_time: 10.0,
                end_time: 10.0, // duration <= 0
            },
        },
        ExtractedConcept {
            id: 2,
            concepts: Concepts { concepts: vec![] },
            meta: ExtractedConceptMetaData {
                transcript_content: "Negative duration".into(),
                start_time: 20.0,
                end_time: 10.0, // duration <= 0
            },
        },
        ExtractedConcept {
            id: 3,
            concepts: Concepts { concepts: vec![] },
            meta: ExtractedConceptMetaData {
                transcript_content: "NaN start".into(),
                start_time: f64::NAN,
                end_time: 30.0,
            },
        },
    ];

    let scheduled = build_schedule(&questions, &concepts);
    assert!(
        scheduled.is_empty(),
        "Invalid durations must be filtered out"
    );
}

#[tokio::test]
async fn test_generate_questions_rejects_invalid_url() {
    let db = MockDatabase::new(DatabaseBackend::Postgres).into_connection();
    let app_state = Data::new(Arc::new(AppState {
        youtube_captions: YouTubeCaptions::new().unwrap(),
        db: db.into(),
    }));

    let job = QuestionGenerationJob {
        url: "https://invalid-domain.com/video".into(),
    };

    let result = generate_questions(job, app_state).await;
    match result {
        Err(YoutubeError::InvalidUrl(_)) => {}
        other => panic!("Expected Err(YoutubeError::InvalidUrl), got: {:?}", other),
    }
}

#[tokio::test]
async fn test_generate_summary_rejects_invalid_url() {
    let db = MockDatabase::new(DatabaseBackend::Postgres).into_connection();
    let app_state = Data::new(Arc::new(AppState {
        youtube_captions: YouTubeCaptions::new().unwrap(),
        db: db.into(),
    }));

    let job = SummaryGenerationJob {
        url: "https://invalid-domain.com/video".into(),
        user_id: Uuid::new_v4(),
    };

    let result = generate_summary(job, app_state).await;
    match result {
        Err(YoutubeError::InvalidUrl(_)) => {}
        other => panic!("Expected Err(YoutubeError::InvalidUrl), got: {:?}", other),
    }
}

#[test]
fn test_config_from_env() {
    unsafe {
        std::env::set_var(
            "DATABASE_URL",
            "postgres://user:pass@localhost:5432/test_db",
        );
    }
    let config = Config::from_env().expect("Config should parse valid DATABASE_URL");
    assert_eq!(
        config.database_url,
        "postgres://user:pass@localhost:5432/test_db"
    );

    unsafe {
        std::env::remove_var("DATABASE_URL");
    }
    assert!(Config::from_env().is_err());
}

#[test]
fn test_workers_enum_display() {
    assert_eq!(
        AvailableWorkers::SummaryGeneration.to_string(),
        "summary_generation"
    );
    assert_eq!(
        AvailableWorkers::QuestionGeneration.to_string(),
        "question_generation"
    );
}
