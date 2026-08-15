use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Pool, Sqlite, prelude::FromRow, types::Json};

use crate::model::ai::{
    context::ChatSession,
    session_repo::{Result, SessionId, SessionRepoError, SessionRepository},
};

/// Represents a single row in the `chat_sessions` table
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct ChatSessionDbRow {
    pub session_id: String,

    // SQLx automatically handles JSON (de)serialization for types
    // implementing serde::Serialize and serde::Deserialize with sqlx::types::Json
    pub chat_session: sqlx::types::Json<ChatSession>,

    // SQLite stores CURRENT_TIMESTAMP as a UTC formatted string (ISO 8601).
    // SQLx converts it to chrono::DateTime<Utc> automatically.
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug)]
pub struct SqliteSessionRepository {
    pool: Arc<Pool<Sqlite>>, // reference to the DB connection pool
}

impl SqliteSessionRepository {
    pub fn new(pool: Arc<Pool<Sqlite>>) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SessionRepository for SqliteSessionRepository {
    async fn get(&self, session_id: &SessionId) -> Result<Option<ChatSession>> {
        let maybe_chat_session_db_row = sqlx::query_as::<_, ChatSessionDbRow>(
            r#"
            SELECT session_id, chat_session, created_at, updated_at
            FROM chat_sessions
            WHERE session_id = ?1
            "#,
        )
        .bind(session_id)
        .fetch_optional(&*self.pool)
        .await?;
        Ok(maybe_chat_session_db_row.map(|chat_session_db_row| chat_session_db_row.chat_session.0))
    }

    async fn save(&self, session_id: &SessionId, chat_session: ChatSession) -> Result<ChatSession> {
        let created_chat_session_db_row = sqlx::query_as::<_, ChatSessionDbRow>(
            r#"
            INSERT INTO chat_sessions (session_id, chat_session)
            VALUES (?1, ?2)
            ON CONFLICT(session_id) DO UPDATE SET
                chat_session = excluded.chat_session,
                updated_at = CURRENT_TIMESTAMP
            RETURNING session_id, chat_session, created_at, updated_at
            "#,
        )
        .bind(session_id)
        .bind(Json(chat_session))
        .fetch_one(&*self.pool)
        .await?;

        Ok(created_chat_session_db_row.chat_session.0)
    }

    async fn delete(&self, session_id: &SessionId) -> Result<()> {
        let result = sqlx::query(
            r#"
            DELETE FROM chat_sessions
            WHERE session_id = ?1
            "#,
        )
        .bind(session_id)
        .execute(&*self.pool)
        .await?;

        if result.rows_affected() == 0 {
            Err(SessionRepoError::DeleteFailed {
                session_id: String::from(session_id),
            })
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ai::connection::run_migrations;
    use crate::model::ai::context::{ChatMessage, ChatSession, Role};
    use anyhow::Result;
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

    async fn build_repository() -> Result<(SqliteSessionRepository, Arc<Pool<Sqlite>>, TempDir)> {
        let temp_dir = tempdir()?;
        let db_file = temp_dir.path().join("sqlite_session_repo_test.db");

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
    async fn save_then_get_returns_saved_session() -> Result<()> {
        let (repo, _pool, _temp_dir) = build_repository().await?;
        let session_id = "session-save-get".to_string();
        let session = make_test_session("Save and Get", "hello database");

        let saved = repo.save(&session_id, session.clone()).await?;
        assert_eq!(saved.title, session.title);
        assert_eq!(saved.history.len(), 1);
        assert_eq!(saved.history[0].content, "hello database");

        let fetched = repo.get(&session_id).await?;
        let fetched = fetched.expect("session should exist after save");
        assert_eq!(fetched.title, session.title);
        assert_eq!(fetched.history[0].content, "hello database");
        Ok(())
    }

    #[tokio::test]
    async fn get_missing_session_returns_none() -> Result<()> {
        let (repo, _pool, _temp_dir) = build_repository().await?;
        let fetched = repo.get(&"missing-session".to_string()).await?;
        assert!(fetched.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn save_overwrites_existing_session() -> Result<()> {
        let (repo, pool, _temp_dir) = build_repository().await?;
        let session_id = "session-upsert".to_string();
        let first_session = make_test_session("First", "first message");
        let second_session = make_test_session("Second", "second message");

        repo.save(&session_id, first_session).await?;
        repo.save(&session_id, second_session.clone()).await?;

        let fetched = repo.get(&session_id).await?;
        let fetched = fetched.expect("session should exist after upsert");
        assert_eq!(fetched.title, second_session.title);
        assert_eq!(fetched.history[0].content, "second message");

        let updated_at: String =
            sqlx::query_scalar("SELECT updated_at FROM chat_sessions WHERE session_id = ?1")
                .bind(&session_id)
                .fetch_one(&*pool)
                .await?;
        assert!(!updated_at.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn delete_missing_session_returns_delete_failed_error() -> Result<()> {
        let (repo, _pool, _temp_dir) = build_repository().await?;
        let result = repo.delete(&"missing-session".to_string()).await;

        match result {
            Err(SessionRepoError::DeleteFailed { session_id }) => {
                assert_eq!(session_id, "missing-session");
            }
            other => panic!("expected DeleteFailed error, got {other:?}"),
        }

        Ok(())
    }

    #[tokio::test]
    async fn delete_existing_session_succeeds() -> Result<()> {
        let (repo, _pool, _temp_dir) = build_repository().await?;
        let session_id = "session-delete-success".to_string();
        let session = make_test_session("Delete Success", "persistence test");

        repo.save(&session_id, session).await?;
        repo.delete(&session_id)
            .await
            .expect("delete should succeed");

        let fetched = repo.get(&session_id).await?;
        assert!(fetched.is_none(), "session should be removed after delete");
        Ok(())
    }
}
