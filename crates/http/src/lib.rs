#![allow(clippy::result_large_err)]

use entities::sea_orm_active_enums::OauthProvider;
use repository::Repository;
use std::fmt;
use std::sync::Arc;
use tokio::sync::Mutex;
use user_agent_parser::UserAgentParser;

pub mod apalis_config;
mod apalis_frontend;
pub mod config;
pub mod errors;
pub mod responses;
pub mod routes;

#[derive(Clone)]
pub struct AppState {
    pub db: Repository,
    pub ua_parser: Arc<UserAgentParser>,
    pub providers: Providers,
    pub http_client: reqwest::Client,
    pub queue_storage: Arc<Mutex<dyn apalis_config::JobQueue>>,
}

impl fmt::Debug for AppState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppState")
            .field("db", &self.db)
            .field("ua_parser", &"<UserAgentParser>")
            .field("providers", &self.providers)
            .field("http_client", &self.http_client)
            .field("queue_storage", &"<JobQueue>")
            .finish()
    }
}

impl AppState {
    pub fn new(
        db: impl Into<Repository>,
        ua_parser: Arc<UserAgentParser>,
        providers: Providers,
        http_client: reqwest::Client,
        queue_storage: Arc<Mutex<dyn apalis_config::JobQueue>>,
    ) -> Self {
        Self {
            db: db.into(),
            ua_parser,
            providers,
            http_client,
            queue_storage,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Providers {
    pub github: OAuthProviderInfo,
    pub google: OAuthProviderInfo,
}

#[derive(Clone, Debug)]
pub struct OAuthProviderInfo {
    pub auth_url: String,
    pub token_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub scopes: Vec<String>,
}

impl Default for Providers {
    fn default() -> Self {
        let github = OAuthProviderInfo {
            auth_url: "https://github.com/login/oauth/authorize".into(),
            token_url: "https://github.com/login/oauth/access_token".into(),
            client_id: std::env::var("GITHUB_CLIENT_ID").expect("GITHUB_CLIENT_ID must be set"),
            client_secret: std::env::var("GITHUB_CLIENT_SECRET")
                .expect("GITHUB_CLIENT_SECRET must be set"),
            scopes: vec!["read:user".into(), "user:email".into()],
        };

        let google = OAuthProviderInfo {
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: "https://oauth2.googleapis.com/token".into(),
            client_id: std::env::var("GOOGLE_CLIENT_ID").expect("GOOGLE_CLIENT_ID must be set"),
            client_secret: std::env::var("GOOGLE_CLIENT_SECRET")
                .expect("GOOGLE_CLIENT_SECRET must be set"),
            scopes: vec!["profile".into(), "email".into()],
        };
        Self { google, github }
    }
}

impl Providers {
    pub fn get_oauth_provider(&self, provider: &OauthProvider) -> &OAuthProviderInfo {
        match provider {
            OauthProvider::Google => &self.google,
            OauthProvider::Github => &self.github,
            OauthProvider::Facebook => unimplemented!(),
            OauthProvider::Twitter => unimplemented!(),
        }
    }
}

/// Create the application router with all routes configured.
///
/// This is primarily intended for tests and other internal callers; the main
/// binary can still compose middleware/layers as needed.
pub fn create_app(app_state: AppState) -> axum::Router {
    routes::get_route(app_state)
}
