use super::models::{Auth, LoginUser, SeededUser};
use super::security::validate_user_payload;
use super::verify_user::{DatabaseInsertable, PasswordAuthenticatable, TokenGeneratable};
use crate::AppState;
use crate::errors::{AppError, AppErrorTrait, AuthError};
use crate::responses::ApiResponse;
use crate::routes::extractors::DeviceExtractor;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use chrono::Utc;
use entities::{password, refresh_tokens};
use time::Duration as CookieDuration;
use tracing::instrument;
use uuid::Uuid;

use crate::config::DEBUG;

fn with_access_token_cookie(jar: CookieJar, token: &str, expires_at: i64) -> CookieJar {
    // NOTE: `secure(true)` requires HTTPS. In local dev we run on plain HTTP.
    let secure = !*DEBUG;
    let max_age_secs = std::cmp::max(expires_at - Utc::now().timestamp(), 0);

    let mut cookie = Cookie::build(("access_token", token.to_string()))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(secure);

    if max_age_secs > 0 {
        cookie = cookie.max_age(CookieDuration::seconds(max_age_secs));
    }

    jar.add(cookie)
}
/// Login endpoint
///
/// Authenticates a user with email and password, returning access and refresh tokens.
#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    tag = "auth",
    request_body = LoginUser,
    responses(
        (status = 200, description = "Login successful", body = ApiResponse<Auth>),
        (status = 400, description = "Invalid credentials or missing fields", body = ApiResponse<String>),
        (status = 401, description = "Authentication failed", body = ApiResponse<String>),
    )
)]
#[instrument]
#[axum::debug_handler]
pub async fn login(
    State(state): State<AppState>,
    user_device_info: DeviceExtractor,
    jar: CookieJar,
    Json(payload): Json<LoginUser>,
) -> Result<impl IntoResponse, AppError> {
    if payload.password.is_empty() || payload.email.is_empty() {
        return Err(AuthError::MissingCredentials.get_response());
    }

    let user_email = payload.email.to_lowercase().clone();
    let (user, pass) = state
        .db
        .find_user_with_password(&user_email)
        .await?
        .ok_or_else(|| AuthError::WrongCredentials.get_response())?;

    pass.ok_or_else(|| AuthError::WrongCredentials.get_response())?
        .verify(&payload.password)?;

    let (access_token, ref_token) = user.generate_tokens(user_device_info)?;
    ref_token.insert_refresh_token(&state).await?;

    let jar = with_access_token_cookie(
        jar,
        &access_token.access_token.token,
        access_token.access_token.expires_at,
    );
    Ok((
        jar,
        ApiResponse::success_response(StatusCode::OK, "Logged in successfully", access_token),
    ))
}

/// Signup endpoint
///
/// Creates a new user account with username, email, and password.
#[utoipa::path(
    post,
    path = "/api/v1/auth/signup",
    tag = "auth",
    request_body = SeededUser,
    responses(
        (status = 200, description = "User created successfully", body = ApiResponse<Auth>),
        (status = 400, description = "Invalid input or user already exists", body = ApiResponse<String>),
    )
)]
#[instrument]
#[axum::debug_handler]
pub async fn signup(
    State(state): State<AppState>,
    user_device_info: DeviceExtractor,
    jar: CookieJar,
    Json(payload): Json<SeededUser>,
) -> Result<impl IntoResponse, AppError> {
    let email_to_check = payload.email.to_lowercase().clone();
    let username_to_check = payload.username.clone();

    let existing_user = state
        .db
        .find_user_by_email_or_username(&email_to_check, &username_to_check)
        .await?;

    if let Some(usr) = existing_user {
        return if usr.email == payload.email.to_lowercase() {
            Err(AuthError::EmailAlreadyExists.get_response())
        } else {
            Err(AuthError::UsernameAlreadyExists.get_response())
        };
    }

    validate_user_payload(&payload.email, &payload.username, &payload.password)?;

    let hashed = password::Model::hash(&payload.password)?;
    let inserted_user = state
        .db
        .create_password_user(payload.username, payload.email.to_lowercase(), hashed)
        .await?;

    let (access_token, ref_token) = inserted_user.generate_tokens(user_device_info)?;
    ref_token.insert_refresh_token(&state).await?;

    let jar = with_access_token_cookie(
        jar,
        &access_token.access_token.token,
        access_token.access_token.expires_at,
    );
    Ok((
        jar,
        ApiResponse::success_response(StatusCode::OK, "User created successfully", access_token),
    ))
}

/// Refresh token endpoint
///
/// Refreshes an access token using a valid refresh token.
/// The old refresh token is invalidated (deleted) and a new one is issued.
#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh-token",
    tag = "auth",
    request_body(content = String, description = "Refresh token UUID", example = "550e8400-e29b-41d4-a716-446655440000"),
    responses(
        (status = 200, description = "Token refreshed successfully", body = ApiResponse<Auth>),
        (status = 400, description = "Invalid or expired refresh token", body = ApiResponse<String>),
        (status = 401, description = "Authentication failed", body = ApiResponse<String>),
    )
)]
pub async fn refreshtoken(
    State(state): State<AppState>,
    user_device_info: DeviceExtractor,
    jar: CookieJar,
    Json(refresh_token_str): Json<String>,
) -> Result<impl IntoResponse, AppError> {
    let old_token_uuid = Uuid::parse_str(&refresh_token_str)
        .map_err(|e| AuthError::InvalidToken.get_response().with_debug(e))?;

    let old_ref_token: refresh_tokens::Model = state
        .db
        .get_refresh_token(old_token_uuid)
        .await?
        .ok_or_else(|| AuthError::InvalidToken.get_response())?;

    if old_ref_token.expires_at < Utc::now().naive_utc() {
        // Delete expired token for cleanup
        state.db.delete_refresh_token(old_token_uuid).await?;
        return Err(AuthError::ExpirationError.get_response());
    }

    if old_ref_token.device_type != user_device_info.device_type {
        return Err(AuthError::WrongCredentials
            .get_response()
            .with_debug("Device type is not the same in the refresh token".to_string()));
    }

    let existing_user = state
        .db
        .find_user(old_ref_token.user_id)
        .await?
        .ok_or_else(|| AuthError::WrongCredentials.get_response())?;

    let (new_auth_token, new_ref_token) = Auth::default(
        existing_user.user_type,
        existing_user.username,
        existing_user.id,
        user_device_info,
    )
    .map_err(|_| AuthError::TokenCreation.get_response())?;

    // Use a transaction to ensure atomicity: delete old token + insert new token
    state
        .db
        .rotate_refresh_token(old_token_uuid, new_ref_token)
        .await?;

    let jar = with_access_token_cookie(
        jar,
        &new_auth_token.access_token.token,
        new_auth_token.access_token.expires_at,
    );
    Ok((
        jar,
        ApiResponse::success_response(StatusCode::OK, "Refresh token updated", new_auth_token),
    ))
}
