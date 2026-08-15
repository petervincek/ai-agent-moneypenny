use std::sync::Arc;

use rig_core::message::{AssistantContent, Message, ToolResultContent, UserContent};

use crate::model::ai::{
    context::{ChatMessage, ChatSession, Role},
    session_repo::{Result, SessionId, SessionRepository},
};

/// `RigChatSession` represents the actual memory context for the AI Agent,
/// the past conversation for the rig-core library
/// thread-safe conversation session
#[derive(Debug, Clone, Default)]
pub struct RigChatSession {
    pub history: Vec<Message>,
}

impl RigChatSession {
    pub fn new(history: Vec<Message>) -> Self {
        Self { history }
    }

    pub fn add_user_message(&mut self, text: impl Into<String>) {
        self.history.push(Message::user(text.into()));
    }

    pub fn add_assistant_message(&mut self, text: impl Into<String>) {
        self.history.push(Message::assistant(text.into()));
    }

    pub fn add_system_message(&mut self, text: impl Into<String>) {
        self.history.push(Message::system(text.into()));
    }
}

impl From<ChatSession> for RigChatSession {
    fn from(value: ChatSession) -> Self {
        let messages: Vec<Message> = value
            .history
            .iter()
            .map(|chat_message| match chat_message.role {
                Role::System => Message::system(chat_message.content.clone()),
                Role::Assistant => Message::assistant(chat_message.content.clone()),
                Role::User => Message::user(chat_message.content.clone()),
                // TODO: improve on the hardcoded 'tool-id'
                Role::Tool => Message::tool_result("tool-id", chat_message.content.clone()),
            })
            .collect();
        RigChatSession::new(messages)
    }
}

impl From<RigChatSession> for ChatSession {
    fn from(val: RigChatSession) -> Self {
        let history: Vec<ChatMessage> = val
            .history
            .into_iter()
            .map(|message| match message {
                Message::Assistant { content, .. } => {
                    let text = content
                        .into_iter()
                        .filter_map(|assistant_content| match assistant_content {
                            AssistantContent::Text(text) => Some(text.text),
                            AssistantContent::Reasoning(reasoning) => {
                                Some(reasoning.display_text())
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    ChatMessage::new(Role::Assistant, text)
                }
                Message::System { content, .. } => ChatMessage::new(Role::System, content),
                Message::User { content, .. } => {
                    let text = content
                        .into_iter()
                        .filter_map(|user_content| match user_content {
                            UserContent::Text(text) => Some(text.text),
                            UserContent::ToolResult(tool_result) => Some(
                                tool_result
                                    .content
                                    .into_iter()
                                    .filter_map(|tool_content| match tool_content {
                                        ToolResultContent::Text(text) => Some(text.text),
                                        _ => None,
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            ),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    ChatMessage::new(Role::User, text)
                }
            })
            .collect();
        // TODO: improve on the hardcoded 'title'
        ChatSession::new(String::from("Title"), history)
    }
}

/// `SessionManager` represents the entity responsible for managing the sessions/context
/// conversation history with AI Agents, this implementation is using static dispatch - generics
/// (zero-cost abstraction, single backend at compile time), we can also consider using dynamic
/// dispatch -> repository: Arc<dyn SessionRepository> if we need dynamic selection/swapp at the
/// runtime
pub struct SessionManager<R: SessionRepository> {
    repository: Arc<R>,
}

impl<R: SessionRepository> SessionManager<R> {
    pub fn new(repository: Arc<R>) -> Self {
        Self { repository }
    }

    pub async fn get(&self, session_id: &SessionId) -> Result<Option<RigChatSession>> {
        let persisted_chat_session = self.repository.get(session_id).await?;
        if let Some(persisted_chat_session) = persisted_chat_session {
            Ok(Some(RigChatSession::from(persisted_chat_session)))
        } else {
            Ok(None)
        }
    }

    pub async fn save(
        &self,
        session_id: &SessionId,
        rig_chat_session: RigChatSession,
    ) -> Result<RigChatSession> {
        let chat_session = rig_chat_session.into();
        let persisted_chat_session = self.repository.save(session_id, chat_session).await?;
        Ok(RigChatSession::from(persisted_chat_session))
    }

    pub async fn delete(&self, session_id: &SessionId) -> Result<()> {
        self.repository.delete(session_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ai::connection::run_migrations;
    use crate::model::ai::context::{ChatMessage, ChatSession, Role};
    use crate::model::ai::in_memory_session_repo::InMemorySessionRepository;
    use crate::model::ai::session_repo::SessionRepoError;
    use crate::model::ai::sqlite_session_repo::SqliteSessionRepository;
    use anyhow::Result;
    use rig_core::OneOrMany;
    use rig_core::message::{Text, ToolResult};
    use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
    use sqlx::{Pool, Sqlite};
    use std::sync::Arc;
    use tempfile::{TempDir, tempdir};

    fn make_test_session(title: &str, content: &str) -> ChatSession {
        ChatSession::new(
            title.to_string(),
            vec![ChatMessage::new(Role::User, content.to_string())],
        )
    }

    #[test]
    fn rig_chat_session_into_chat_session_flattens_tool_result_text() {
        let rig_chat_session = RigChatSession::new(vec![
            Message::assistant("assistant text".to_string()),
            Message::tool_result("tool-id", "tool output".to_string()),
        ]);

        let chat_session: ChatSession = rig_chat_session.into();

        assert_eq!(chat_session.title, "Title");
        assert_eq!(chat_session.history.len(), 2);
        assert_eq!(chat_session.history[0].role, Role::Assistant);
        assert_eq!(chat_session.history[0].content, "assistant text");
        assert_eq!(chat_session.history[1].role, Role::User);
        assert_eq!(chat_session.history[1].content, "tool output");
    }

    #[test]
    fn chat_session_tool_role_converts_to_rig_tool_result_message() {
        let chat_session = ChatSession::new(
            "tool test".to_string(),
            vec![ChatMessage::new(Role::Tool, "tool output".to_string())],
        );

        let rig_chat_session = RigChatSession::from(chat_session);

        assert_eq!(rig_chat_session.history.len(), 1);
        match &rig_chat_session.history[0] {
            Message::User { content } => match content.first_ref() {
                UserContent::ToolResult(tool_result) => {
                    let text = tool_result
                        .content
                        .iter()
                        .filter_map(|tool_content| match tool_content {
                            ToolResultContent::Text(text) => Some(text.text.clone()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    assert_eq!(text, "tool output");
                }
                other => panic!("expected ToolResult, got {other:?}"),
            },
            other => panic!("expected User message, got {other:?}"),
        }
    }

    #[test]
    fn rig_chat_session_into_chat_session_flattens_assistant_reasoning_blocks() {
        let rig_chat_session = RigChatSession::new(vec![Message::Assistant {
            id: None,
            content: OneOrMany::one(AssistantContent::Reasoning(
                rig_core::message::Reasoning::new("thinking text"),
            )),
        }]);

        let chat_session: ChatSession = rig_chat_session.into();

        assert_eq!(chat_session.history.len(), 1);
        assert_eq!(chat_session.history[0].role, Role::Assistant);
        assert_eq!(chat_session.history[0].content, "thinking text");
    }

    #[test]
    fn rig_chat_session_into_chat_session_flattens_multi_block_assistant_text() {
        let rig_chat_session = RigChatSession::new(vec![Message::Assistant {
            id: None,
            content: OneOrMany::many(vec![
                AssistantContent::Text(Text::new("first")),
                AssistantContent::Text(Text::new("second")),
            ])
            .unwrap(),
        }]);

        let chat_session: ChatSession = rig_chat_session.into();

        assert_eq!(chat_session.history.len(), 1);
        assert_eq!(chat_session.history[0].role, Role::Assistant);
        assert_eq!(chat_session.history[0].content, "first\nsecond");
    }

    #[test]
    fn rig_chat_session_into_chat_session_flattens_multi_block_tool_result_text() {
        let rig_chat_session = RigChatSession::new(vec![Message::User {
            content: OneOrMany::one(UserContent::ToolResult(ToolResult {
                id: "tool-id".to_string(),
                call_id: None,
                content: OneOrMany::many(vec![
                    ToolResultContent::Text(Text::new("part one")),
                    ToolResultContent::Text(Text::new("part two")),
                ])
                .unwrap(),
            })),
        }]);

        let chat_session: ChatSession = rig_chat_session.into();

        assert_eq!(chat_session.history.len(), 1);
        assert_eq!(chat_session.history[0].role, Role::User);
        assert_eq!(chat_session.history[0].content, "part one\npart two");
    }

    async fn build_sqlite_repository()
    -> Result<(SqliteSessionRepository, Arc<Pool<Sqlite>>, TempDir)> {
        let temp_dir = tempdir()?;
        let db_file = temp_dir.path().join("session_manager_test.db");

        let options = SqliteConnectOptions::new()
            .filename(&db_file)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);

        let sqlite_pool = SqlitePoolOptions::new().connect_with(options).await?;
        let pool = Arc::new(sqlite_pool);
        run_migrations(&*pool).await?;

        Ok((SqliteSessionRepository::new(pool.clone()), pool, temp_dir))
    }

    #[tokio::test]
    async fn in_memory_session_manager_save_get_delete_cycle() -> Result<()> {
        let repo = Arc::new(InMemorySessionRepository::default());
        let manager = SessionManager::new(repo);

        let session_id = "manager-session-1".to_string();
        let session = make_test_session("Manager Test", "hello from manager");

        let saved = manager
            .save(&session_id, RigChatSession::from(session.clone()))
            .await?;
        let saved_chat_session: ChatSession = saved.clone().into();
        assert_eq!(saved_chat_session.history[0].content, "hello from manager");

        let fetched = manager.get(&session_id).await?.expect("session exists");
        let fetched_chat_session: ChatSession = fetched.into();
        assert_eq!(
            fetched_chat_session.history[0].content,
            "hello from manager"
        );

        manager.delete(&session_id).await?;
        let fetched_after_delete = manager.get(&session_id).await?;
        assert!(fetched_after_delete.is_none());

        Ok(())
    }

    #[tokio::test]
    async fn in_memory_session_manager_missing_session_returns_none() -> Result<()> {
        let repo = Arc::new(InMemorySessionRepository::default());
        let manager = SessionManager::new(repo);

        let fetched = manager.get(&"missing-manager-session".to_string()).await?;
        assert!(fetched.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_session_manager_delete_missing_returns_error() -> Result<()> {
        let (repo, _pool, _temp_dir) = build_sqlite_repository().await?;
        let manager = SessionManager::new(Arc::new(repo));

        let result = manager.delete(&"missing-sqlite-session".to_string()).await;
        match result {
            Err(SessionRepoError::DeleteFailed { session_id }) => {
                assert_eq!(session_id, "missing-sqlite-session");
            }
            other => panic!("expected DeleteFailed, got {other:?}"),
        }

        Ok(())
    }

    #[tokio::test]
    async fn sqlite_session_manager_save_get_delete_cycle() -> Result<()> {
        let (repo, _pool, _temp_dir) = build_sqlite_repository().await?;
        let manager = SessionManager::new(Arc::new(repo));

        let session_id = "sqlite-manager-session".to_string();
        let session = make_test_session("SQLite Manager", "persisted content");

        manager
            .save(&session_id, RigChatSession::from(session.clone()))
            .await?;
        let fetched = manager.get(&session_id).await?.expect("session exists");
        let fetched_chat_session: ChatSession = fetched.into();
        assert_eq!(fetched_chat_session.history[0].content, "persisted content");

        manager.delete(&session_id).await?;
        let fetched_after_delete = manager.get(&session_id).await?;
        assert!(fetched_after_delete.is_none());

        Ok(())
    }
}
