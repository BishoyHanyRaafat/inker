use std::sync::Arc;

use apalis::prelude::Data;
use sea_orm::DatabaseConnection;

pub struct AppState {
    pub youtube_captions: yt_processing::YouTubeCaptions,
    pub db: DatabaseConnection,
}

pub type State = Data<Arc<AppState>>;
