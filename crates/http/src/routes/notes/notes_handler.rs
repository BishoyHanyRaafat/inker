use crate::{
    AppState,
    errors::{AppError, AppErrorTrait, BaseError, NotesError},
    responses::ApiResponse,
    routes::{
        auth::models::Claims,
        notes::models::{Note, PatchedNote, SeededNote},
    },
};
use axum::Json;
use axum::extract::{Path, State};
use sea_orm::{
    ActiveValue::{NotSet, Set},
    prelude::*,
};
use uuid::Uuid;

// Validation constants
const MAX_TITLE_LENGTH: usize = 500;
const MAX_NOTE_CONTENT_BYTES: usize = 1024 * 1024 * 20; // 20 MB max for note content

/// Validate note input
fn validate_note(note: &SeededNote) -> Result<(), AppError> {
    let title = note.title.trim();
    validate_title(title)?;
    validate_content(&note.content)?;
    if let Some(version) = note.version.clone() {
        validate_version(version)?;
    }

    Ok(())
}

fn validate_title(title: &str) -> Result<(), AppError> {
    if title.trim().is_empty() {
        return Err(NotesError::TitleRequired.get_response());
    }

    if title.len() > MAX_TITLE_LENGTH {
        return Err(NotesError::TitleTooLong(MAX_TITLE_LENGTH).get_response());
    }

    Ok(())
}

/// Validate content input
fn validate_content(content: &str) -> Result<(), AppError> {
    if content.len() > MAX_NOTE_CONTENT_BYTES {
        return Err(NotesError::NoteContentTooLarge(MAX_NOTE_CONTENT_BYTES).get_response());
    }

    Ok(())
}

fn validate_version(version: String) -> Result<(), AppError> {
    if version != "1" {
        return Err(NotesError::InvalidVersion(version).get_response());
    }
    Ok(())
}

/// Get all notes
///
/// Retrieves all notes for the authenticated user.
#[utoipa::path(
    get,
    path = "/api/v1/notes",
    tag = "notes",
    security(
        ("bearer" = [])
    ),
    responses(
        (status = 200, description = "Notes retrieved successfully", body = ApiResponse<Vec<Note>>),
        (status = 401, description = "Unauthorized", body = ApiResponse<String>),
        (status = 500, description = "Internal server error", body = ApiResponse<String>),
    )
)]
#[axum::debug_handler]
pub async fn get_notes(
    State(app_state): State<AppState>,
    claims: Claims,
) -> Result<ApiResponse<Vec<Note>>, AppError> {
    let entities = entities::note::Entity::find()
        .filter(entities::note::Column::UserId.eq(claims.user_id))
        .all(&app_state.db)
        .await
        .map_err(|e| BaseError::DatabaseError.get_response().with_debug(e))?;

    Ok(ApiResponse::success_response(
        axum::http::StatusCode::OK,
        "All notes retrieved successfully",
        entities
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<Note>, _>>()
            .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?,
    ))
}

/// Get note by ID
///
/// Retrieves a specific note by its ID for the authenticated user.
#[utoipa::path(
    get,
    path = "/api/v1/notes/{note_id}",
    tag = "notes",
    security(
        ("bearer" = [])
    ),
    params(
        ("note_id" = Uuid, Path, description = "Note ID")
    ),
    responses(
        (status = 200, description = "Note retrieved successfully", body = ApiResponse<Note>),
        (status = 401, description = "Unauthorized", body = ApiResponse<String>),
        (status = 404, description = "Note not found", body = ApiResponse<String>),
        (status = 500, description = "Internal server error", body = ApiResponse<String>),
    )
)]
#[axum::debug_handler]
pub async fn get_note_by_id(
    State(app_state): State<AppState>,
    claims: Claims,
    Path(id): Path<Uuid>,
) -> Result<ApiResponse<Note>, AppError> {
    let entity = entities::note::Entity::find()
        .filter(entities::note::Column::Id.eq(id))
        .filter(entities::note::Column::UserId.eq(claims.user_id))
        .one(&app_state.db)
        .await
        .map_err(|e| BaseError::DatabaseError.get_response().with_debug(e))?
        .ok_or_else(|| BaseError::NotFound.get_response())?;

    Ok(ApiResponse::success_response(
        axum::http::StatusCode::OK,
        "note retrieved successfully",
        entity
            .try_into()
            .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?,
    ))
}

/// Create a new note
#[utoipa::path(
    post,
    path = "/api/v1/notes",
    tag = "notes",
    security(
        ("bearer" = [])
    ),
    request_body = SeededNote,
    responses(
        (status = 201, description = "Note created successfully", body = ApiResponse<Note>),
        (status = 400, description = "Invalid input", body = ApiResponse<String>),
        (status = 401, description = "Unauthorized", body = ApiResponse<String>),
        (status = 500, description = "Internal server error", body = ApiResponse<String>),
    )
)]
#[axum::debug_handler]
pub async fn create_note(
    claims: Claims,
    State(app_state): State<AppState>,
    Json(note): Json<SeededNote>,
) -> Result<ApiResponse<Note>, AppError> {
    // Validate input
    validate_note(&note)?;

    let inserted_note = entities::note::ActiveModel {
        user_id: Set(claims.user_id),
        title: Set(note.title.trim().to_string()),
        archived: Set(note.archived.unwrap_or(false)),
        content: Set(note.content),
        pinned: Set(note.pinned.unwrap_or(false)),
        description: Set(note.description),
        subject: Set(note.subject),
        tags: Set(note.tags.map(Into::into)),
        coverage_notes: Set(note.coverage_notes.map(Into::into)),
        learning_objectives: Set(note.learning_objectives.map(Into::into)),
        ..Default::default()
    }
    .insert(&app_state.db)
    .await
    .map_err(|e| BaseError::DatabaseError.get_response().with_debug(e))?;

    Ok(ApiResponse::success_response(
        axum::http::StatusCode::CREATED,
        "Note created successfully",
        inserted_note
            .try_into()
            .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?,
    ))
}

/// Update the note
#[utoipa::path(
    patch,
    path = "/api/v1/notes/{note_id}",
    tag = "notes",
    security(
        ("bearer" = [])
    ),
    params(
        ("note_id" = Uuid, Path, description = "Note ID")
    ),
    request_body = PatchedNote,
    responses(
        (status = 201, description = "Note content created successfully", body = ApiResponse<Note>),
        (status = 400, description = "Invalid input", body = ApiResponse<String>),
        (status = 401, description = "Unauthorized", body = ApiResponse<String>),
        (status = 404, description = "Note not found", body = ApiResponse<String>),
        (status = 500, description = "Internal server error", body = ApiResponse<String>),
    )
)]
#[axum::debug_handler]
pub async fn patch_note(
    claims: Claims,
    State(app_state): State<AppState>,
    Path(note_id): Path<Uuid>,
    Json(note): Json<PatchedNote>,
) -> Result<ApiResponse<Note>, AppError> {
    if let Some(note_content) = &note.content {
        validate_content(note_content)?;
    }
    if let Some(version) = note.version.clone() {
        validate_version(version)?;
    }
    if let Some(title) = &note.title {
        validate_title(title)?;
    }

    // Fetch note content and its associated note
    let fetched_note = entities::note::Entity::find()
        .filter(entities::note::Column::Id.eq(note_id))
        .one(&app_state.db)
        .await
        .map_err(|e| BaseError::DatabaseError.get_response().with_debug(e))?
        .ok_or_else(|| BaseError::NotFound.get_response())?;

    if fetched_note.user_id != claims.user_id {
        return Err(BaseError::NotFound.get_response());
    }

    // Update content
    let updated = entities::note::ActiveModel {
        id: Set(note_id),
        title: note.title.map_or(NotSet, Set),
        content: note.content.map_or(NotSet, Set),
        version: note.version.map_or(NotSet, Set),
        pinned: note.pinned.map_or(NotSet, Set),
        archived: note.archived.map_or(NotSet, Set),
        ..Default::default()
    }
    .update(&app_state.db)
    .await
    .map_err(|e| BaseError::DatabaseError.get_response().with_debug(e))?;

    Ok(ApiResponse::success_response(
        axum::http::StatusCode::OK,
        "Updated the content successfully",
        updated
            .try_into()
            .map_err(|e| BaseError::InternalServer.get_response().with_debug(e))?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // validate_title
    #[test]
    fn test_validate_title_success() {
        assert!(validate_title("My Note").is_ok());
    }

    #[test]
    fn test_validate_title_empty() {
        assert!(validate_title("").is_err());
    }

    #[test]
    fn test_validate_title_whitespace() {
        assert!(validate_title("   ").is_err());
    }

    #[test]
    fn test_validate_title_max_length() {
        let title = "a".repeat(MAX_TITLE_LENGTH);
        assert!(validate_title(&title).is_ok());
    }

    #[test]
    fn test_validate_title_exceeds_max_length() {
        let title = "a".repeat(MAX_TITLE_LENGTH + 1);
        assert!(validate_title(&title).is_err());
    }

    // validate_content

    #[test]
    fn test_validate_content_success() {
        assert!(validate_content("Some note content").is_ok());
    }

    #[test]
    fn test_validate_content_empty() {
        assert!(validate_content("").is_ok());
    }

    #[test]
    fn test_validate_content_max_size() {
        let content = "a".repeat(MAX_NOTE_CONTENT_BYTES);
        assert!(validate_content(&content).is_ok());
    }

    #[test]
    fn test_validate_content_exceeds_max_size() {
        let content = "a".repeat(MAX_NOTE_CONTENT_BYTES + 1);
        assert!(validate_content(&content).is_err());
    }

    // validate_version

    #[test]
    fn test_validate_version_success() {
        assert!(validate_version("1".to_string()).is_ok());
    }

    #[test]
    fn test_validate_version_invalid() {
        assert!(validate_version("2".to_string()).is_err());
    }

    #[test]
    fn test_validate_version_empty() {
        assert!(validate_version(String::new()).is_err());
    }

    // validate_note

    #[test]
    fn test_validate_note_success() {
        let note = SeededNote {
            title: "My Note".to_string(),
            content: "Some content".to_string(),
            version: Some("1".to_string()),
            ..Default::default()
        };

        assert!(validate_note(&note).is_ok());
    }

    #[test]
    fn test_validate_note_without_version() {
        let note = SeededNote {
            title: "My Note".to_string(),
            content: "Some content".to_string(),
            version: None,
            ..Default::default()
        };

        assert!(validate_note(&note).is_ok());
    }

    #[test]
    fn test_validate_note_invalid_title() {
        let note = SeededNote {
            title: "   ".to_string(),
            content: "Some content".to_string(),
            ..Default::default()
        };

        assert!(validate_note(&note).is_err());
    }

    #[test]
    fn test_validate_note_invalid_version() {
        let note = SeededNote {
            title: "My Note".to_string(),
            content: "Some content".to_string(),
            version: Some("2".to_string()),
            ..Default::default()
        };

        assert!(validate_note(&note).is_err());
    }
}

// TODO:
// add caches for the content and extracted stuff
// Fix OAuth2
// Use sse for long lived requests and queues for tasks like ai stuff
