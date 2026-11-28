use super::models::{Auth, OauthProfile};
use super::security::{hash_password, verify_password};
use crate::errors::AppErrorTrait;
use crate::routes::extractors::DeviceExtractor;
use crate::{
    AppState,
    errors::{AppError, AuthError},
};
use async_trait::async_trait;
use chrono::Utc;
use entities::sea_orm_active_enums::{OauthProvider, TokenType};
use entities::{password, user};
use oauth2::basic::BasicTokenType;
use oauth2::{EmptyExtraTokenFields, StandardTokenResponse, TokenResponse};
use sea_orm::ActiveValue::Set;

use entities::refresh_tokens;

pub trait PasswordAuthenticatable {
    fn verify(&self, raw: &str) -> Result<(), AppError>;
    fn hash(raw: &str) -> Result<String, AppError>;
}

impl PasswordAuthenticatable for password::Model {
    fn verify(&self, raw: &str) -> Result<(), AppError> {
        verify_password(self.content.as_ref(), raw)
    }

    fn hash(raw: &str) -> Result<String, AppError> {
        hash_password(raw)
    }
}

pub trait TokenGeneratable {
    fn generate_tokens(
        &self,
        device: DeviceExtractor,
    ) -> Result<(Auth, refresh_tokens::ActiveModel), AppError>;
}

#[allow(clippy::double_must_use)]
#[async_trait]
pub trait DatabaseInsertable: Sized + Send + 'static {
    async fn insert_refresh_token(
        self,
        state: &AppState,
    ) -> Result<refresh_tokens::Model, AppError>;
}

#[async_trait]
impl DatabaseInsertable for refresh_tokens::ActiveModel {
    async fn insert_refresh_token(
        self,
        state: &AppState,
    ) -> Result<refresh_tokens::Model, AppError> {
        state
            .db
            .insert_refresh_token(self)
            .await
            .map_err(|e| AuthError::TokenCreation.get_response().with_debug(e))
    }
}

impl TokenGeneratable for user::Model {
    fn generate_tokens(
        &self,
        device: DeviceExtractor,
    ) -> Result<(Auth, refresh_tokens::ActiveModel), AppError> {
        Auth::default(
            self.user_type.clone(),
            self.username.clone(),
            self.id,
            device,
        )
        .map_err(|_| AuthError::TokenCreation.get_response())
    }
}

pub async fn find_or_create_user(
    state: &AppState,
    profile: &OauthProfile,
    provider: OauthProvider,
    scopes: Vec<String>,
    token_result: StandardTokenResponse<EmptyExtraTokenFields, BasicTokenType>,
) -> Result<user::Model, AppError> {
    let access_token = token_result.access_token().secret();
    let refresh_token = token_result.refresh_token();
    let expires_in = token_result.expires_in();
    let token_type = match token_result.token_type() {
        BasicTokenType::Bearer => TokenType::Bearer,
        BasicTokenType::Mac => TokenType::Mac,
        BasicTokenType::Extension(_) => TokenType::Extension,
    };

    let email_to_lookup = profile.email.clone();

    let optional_usr = state
        .db
        .find_oauth_user(&email_to_lookup)
        .await
        .map_err(AppError::from)?;

    match optional_usr {
        Some((usr, Some(acc))) => {
            if acc.oauth_provider != provider {
                // User exists with a different OAuth provider - tell them to use the correct one
                Err(
                    AuthError::InvalidProvider(format!(
                        "This email is already registered with {:?}. Please sign in using {:?} instead.",
                        acc.oauth_provider, acc.oauth_provider
                    ))
                    .get_response(),
                )
            } else {
                Ok(usr)
            }
        }
        Some((_, None)) => {
            // User exists but signed up with email/password (no OAuth record)
            Err(AuthError::InvalidProvider(
                "This email is registered with password login. Please use email and password to sign in.".into()
            ).get_response())
        }
        None => {
            let usr = user::ActiveModel {
                username: Set(profile.username.clone()),
                email: Set(profile.email.clone()),
                ..Default::default()
            };
            let oauth = entities::oauth2::ActiveModel {
                oauth_provider: Set(provider),
                provider_user_id: Set(profile.id.clone()),
                access_token: Set(access_token.to_owned()),
                refresh_token: Set(refresh_token.map(|r| r.secret().to_owned())),
                expires_at: Set(expires_in.map(|d| (Utc::now() + d).naive_utc())),
                scopes: Set(scopes.into()),
                oauth_type: Set(token_type),
                ..Default::default()
            };
            let inserted_user = state
                .db
                .create_oauth_user(usr, oauth)
                .await
                .map_err(AppError::from)?;
            Ok(inserted_user)
        }
    }
}
