use shared_worker::AvailableWorkers;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::common::{
    assert_status_json, create_default_test_server, create_test_server_with_queue,
    valid_access_token,
};
use crate::memory_job_mock::MemoryJobQueue;
use axum::http::StatusCode;
use inker_http::apalis_config::{AppJob, AppJobResult};
use serde_json::json;
use ulid::Ulid;

#[tokio::test]
async fn test_yt_questions_enqueue_success() {
    let queue = Arc::new(Mutex::new(MemoryJobQueue::new()));
    let server = create_test_server_with_queue(queue.clone());
    let user_id = Uuid::new_v4();
    let token = valid_access_token(user_id);

    let payload = json!({
        "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    });

    let response = server
        .post("/api/v1/yt/questions")
        .authorization_bearer(token)
        .json(&payload)
        .await;

    let body = assert_status_json(response, StatusCode::OK);
    let task_id_str = body["data"]["task_id"]
        .as_str()
        .expect("task_id must be a string");
    assert!(!task_id_str.is_empty());
    assert!(Ulid::from_string(task_id_str).is_ok());

    // Verify the job was recorded in the queue
    let jobs = queue.lock().await.jobs().await;
    assert_eq!(jobs.len(), 1);
    match &jobs[0].args {
        AppJob::QuestionGenerationJob(job) => {
            assert_eq!(job.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        }
        _ => panic!("Expected QuestionGenerationJob"),
    }
}

#[tokio::test]
async fn test_yt_questions_requires_auth() {
    let server = create_default_test_server();
    let payload = json!({
        "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    });

    let response = server.post("/api/v1/yt/questions").json(&payload).await;

    assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_yt_summary_enqueue_success() {
    let queue = Arc::new(Mutex::new(MemoryJobQueue::new()));
    let server = create_test_server_with_queue(queue.clone());
    let user_id = Uuid::new_v4();
    let token = valid_access_token(user_id);

    let payload = json!({
        "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    });

    let response = server
        .post("/api/v1/yt/summary")
        .authorization_bearer(token)
        .json(&payload)
        .await;

    let body = assert_status_json(response, StatusCode::OK);
    let task_id_str = body["data"]["task_id"]
        .as_str()
        .expect("task_id must be a string");
    assert!(!task_id_str.is_empty());
    assert!(Ulid::from_string(task_id_str).is_ok());

    // Verify the job was recorded with the claims user_id
    let jobs = queue.lock().await.jobs().await;
    assert_eq!(jobs.len(), 1);
    match &jobs[0].args {
        AppJob::SummaryGenerationJob(job) => {
            assert_eq!(job.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
            assert_eq!(job.user_id, user_id);
        }
        _ => panic!("Expected SummaryGenerationJob"),
    }
}

#[tokio::test]
async fn test_yt_summary_requires_auth() {
    let server = create_default_test_server();
    let payload = json!({
        "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    });

    let response = server.post("/api/v1/yt/summary").json(&payload).await;

    assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_get_job_lifecycle_e2e() {
    let queue = Arc::new(Mutex::new(MemoryJobQueue::new()));
    let server = create_test_server_with_queue(queue.clone());
    let user_id = Uuid::new_v4();
    let token = valid_access_token(user_id);

    // 1. Enqueue job
    let payload = json!({
        "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    });

    let enqueue_response = server
        .post("/api/v1/yt/questions")
        .authorization_bearer(&token)
        .json(&payload)
        .await;

    let enqueue_body = assert_status_json(enqueue_response, StatusCode::OK);
    let task_id = enqueue_body["data"]["task_id"].as_str().unwrap();

    // 2. Query initial status (Pending)
    let query_response = server
        .get(&format!(
            "/api/v1/jobs?job_type={}&job_id={task_id}",
            AvailableWorkers::SummaryGeneration
        ))
        .authorization_bearer(&token)
        .await;

    let query_body = assert_status_json(query_response, StatusCode::OK);
    assert_eq!(query_body["data"]["task_id"], task_id);
    assert_eq!(query_body["data"]["status"], "Pending");
    assert!(query_body["data"]["result"].is_null());

    // 3. Complete the job in queue
    let apalis_task_id = apalis::prelude::TaskId::from_string(task_id);
    queue
        .lock()
        .await
        .complete(&apalis_task_id, AppJobResult::QuestionGeneration(vec![]))
        .await;

    // 4. Query status after completion (Done)
    let done_response = server
        .get(&format!(
            "/api/v1/jobs?job_type={}&job_id={task_id}",
            AvailableWorkers::QuestionGeneration
        ))
        .authorization_bearer(&token)
        .await;

    let done_body = assert_status_json(done_response, StatusCode::OK);
    assert_eq!(done_body["data"]["task_id"], task_id);
    assert_eq!(done_body["data"]["status"], "Done");
    assert_eq!(
        done_body["data"]["result"]["type"].as_str().unwrap(),
        "question_generation"
    );
    assert!(done_body["data"]["result"]["data"].is_array());
}

#[tokio::test]
async fn test_get_job_failed_lifecycle() {
    let queue = Arc::new(Mutex::new(MemoryJobQueue::new()));
    let server = create_test_server_with_queue(queue.clone());
    let user_id = Uuid::new_v4();
    let token = valid_access_token(user_id);

    // 1. Enqueue job
    let payload = json!({
        "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    });

    let enqueue_response = server
        .post("/api/v1/yt/summary")
        .authorization_bearer(&token)
        .json(&payload)
        .await;

    let enqueue_body = assert_status_json(enqueue_response, StatusCode::OK);
    let task_id = enqueue_body["data"]["task_id"].as_str().unwrap();

    // 2. Mark job as failed
    let apalis_task_id = apalis::prelude::TaskId::from_string(task_id);
    queue
        .lock()
        .await
        .fail(&apalis_task_id, "Transcript unavailable")
        .await;

    // 3. Query status
    let response = server
        .get(&format!(
            "/api/v1/jobs?job_type={}&job_id={task_id}",
            AvailableWorkers::SummaryGeneration
        ))
        .authorization_bearer(&token)
        .await;

    let body = assert_status_json(response, StatusCode::OK);
    assert_eq!(body["data"]["task_id"], task_id);
    assert_eq!(body["data"]["status"], "Failed");
    assert_eq!(body["data"]["error"], "Transcript unavailable");
}

#[tokio::test]
async fn test_get_job_not_found_returns_404() {
    let server = create_default_test_server();
    let user_id = Uuid::new_v4();
    let token = valid_access_token(user_id);
    let missing_ulid = Ulid::generate();

    let response = server
        .get(&format!(
            "/api/v1/jobs?job_type={}&job_id={missing_ulid}",
            AvailableWorkers::QuestionGeneration
        ))
        .authorization_bearer(token)
        .await;

    assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_get_job_requires_auth() {
    let server = create_default_test_server();
    let missing_ulid = Ulid::generate();

    let response = server
        .get(&format!(
            "/api/v1/jobs?job_type=QuestionGenerationJob&job_id={missing_ulid}"
        ))
        .await;

    assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_get_job_invalid_query() {
    let server = create_default_test_server();
    let user_id = Uuid::new_v4();
    let token = valid_access_token(user_id);

    let response = server
        .get("/api/v1/jobs?job_type=NonExistentJobType&job_id=invalid-ulid")
        .authorization_bearer(token)
        .await;

    // Axum Query extractor rejects invalid enum variant / ULID format
    assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
}
