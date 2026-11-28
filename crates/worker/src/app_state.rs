use std::{fmt, sync::Arc};

use apalis::prelude::Data;
use repository::Repository;

pub struct AppState {
    pub youtube_captions: yt_processing::YouTubeCaptions,
    pub db: Repository,
}

impl fmt::Debug for AppState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppState").finish()
    }
}

pub type State = Data<Arc<AppState>>;
