use serde::{Deserialize, Serialize};
use shared_worker::{AvailableWorkers, ScheduledQuestion};

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct YouTubeQuestionsRequest {
    #[schema(example = "https://www.youtube.com/watch?v=dQw4w9WgXcQ")]
    pub url: String,
}

#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct YouTubeQuestionsResponse {
    pub questions: Vec<ScheduledQuestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TaskResponse {
    #[schema(example = "01ARZ3NDEKTSV4RRFFQ69G5FAV")]
    pub task_id: String,
    pub worker: AvailableWorkers,
}

impl TaskResponse {
    pub fn new(task_id: impl ToString, worker: AvailableWorkers) -> Self {
        Self {
            task_id: task_id.to_string(),
            worker,
        }
    }
}
