use async_trait::async_trait;
use thiserror::Error;

use crate::model::ai::context::ChatSession;

pub type SessionId = String;

/// `SessionRepoError` represents the error enum related to error cases
/// that can happen at repository layer, we want specific error at repo level
/// due to easier option to handle error specific cases at higher service level
#[derive(Debug, Error)]
pub enum SessionRepoError {
    #[error("session with id {session_id} not found")]
    NotFound { session_id: SessionId },

    #[error("session with id {session_id} could not be deleted")]
    DeleteFailed { session_id: String },

    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// specific result type related to `SessionRepository`
pub type Result<T> = std::result::Result<T, SessionRepoError>;

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn get(&self, session_id: &SessionId) -> Result<Option<ChatSession>>;
    async fn save(&self, session_id: &SessionId, chat_session: ChatSession) -> Result<ChatSession>;
    async fn delete(&self, session_id: &SessionId) -> Result<()>;
}
