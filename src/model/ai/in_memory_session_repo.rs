use std::collections::HashMap;

use async_trait::async_trait;
use tokio::sync::RwLock;

use crate::model::ai::{
    context::ChatSession,
    session_repo::{Result, SessionId, SessionRepository},
};

/// `InMemorySessionRepo` represents the in-memory implementation of SessionReposity
#[derive(Debug, Default)]
pub struct InMemorySessionRepository {
    pub session_storage: RwLock<HashMap<SessionId, ChatSession>>,
}

#[async_trait]
impl SessionRepository for InMemorySessionRepository {
    async fn get(&self, session_id: &SessionId) -> Result<Option<ChatSession>> {
        let session_storage = self.session_storage.read().await;
        let maybe_session = session_storage.get(session_id);
        Ok(maybe_session.map(|session| session.clone()))
    }

    async fn save(&self, session_id: &SessionId, chat_session: ChatSession) -> Result<ChatSession> {
        let mut session_storage = self.session_storage.write().await;
        session_storage.insert(session_id.clone(), chat_session.clone());
        Ok(chat_session)
    }

    async fn delete(&self, session_id: &SessionId) -> Result<()> {
        let mut session_storage = self.session_storage.write().await;
        session_storage.remove(session_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ai::context::{ChatMessage, ChatSession, Role};
    use crate::model::ai::session_repo::SessionRepository;

    fn make_test_session(title: &str, message_content: &str) -> ChatSession {
        ChatSession::new(
            title.to_string(),
            vec![ChatMessage::new(Role::User, message_content.to_string())],
        )
    }

    #[tokio::test]
    async fn save_then_get_returns_saved_session() {
        let repo = InMemorySessionRepository::default();
        let session_id = "session-1".to_string();
        let session = make_test_session("Test Session", "hello world");

        let saved = repo
            .save(&session_id, session.clone())
            .await
            .expect("save should succeed");
        assert_eq!(saved.title, "Test Session");
        assert_eq!(saved.history.len(), 1);
        assert_eq!(saved.history[0].content, "hello world");

        let fetched = repo.get(&session_id).await.expect("get should succeed");
        let fetched = fetched.expect("session should exist");
        assert_eq!(fetched.title, "Test Session");
        assert_eq!(fetched.history.len(), 1);
        assert_eq!(fetched.history[0].content, "hello world");
        assert!(matches!(fetched.history[0].role, Role::User));
    }

    #[tokio::test]
    async fn get_nonexistent_session_returns_none() {
        let repo = InMemorySessionRepository::default();
        let session_id = "missing-session".to_string();

        let fetched = repo.get(&session_id).await.expect("get should succeed");
        assert!(fetched.is_none());
    }

    #[tokio::test]
    async fn delete_existing_session_removes_it() {
        let repo = InMemorySessionRepository::default();
        let session_id = "session-2".to_string();
        let session = make_test_session("Delete Session", "to be deleted");

        repo.save(&session_id, session)
            .await
            .expect("save should succeed");
        repo.delete(&session_id)
            .await
            .expect("delete should succeed");

        let fetched = repo.get(&session_id).await.expect("get should succeed");
        assert!(fetched.is_none());
    }

    #[tokio::test]
    async fn delete_missing_session_returns_ok() {
        let repo = InMemorySessionRepository::default();
        let session_id = "nonexistent-session".to_string();

        repo.delete(&session_id)
            .await
            .expect("delete should succeed for missing session");
        let fetched = repo.get(&session_id).await.expect("get should succeed");
        assert!(fetched.is_none());
    }

    #[tokio::test]
    async fn save_overwrites_existing_session() {
        let repo = InMemorySessionRepository::default();
        let session_id = "session-3".to_string();
        let first_session = make_test_session("First Title", "first message");
        let second_session = make_test_session("Second Title", "second message");

        repo.save(&session_id, first_session)
            .await
            .expect("first save should succeed");
        repo.save(&session_id, second_session.clone())
            .await
            .expect("second save should succeed");

        let fetched = repo.get(&session_id).await.expect("get should succeed");
        let fetched = fetched.expect("session should exist");
        assert_eq!(fetched.title, "Second Title");
        assert_eq!(fetched.history.len(), 1);
        assert_eq!(fetched.history[0].content, "second message");
    }
}
