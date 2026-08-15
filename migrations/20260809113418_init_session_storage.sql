-- Add migration script here

-- Create the CHAT_SESSIONS table, a table that will contain the communication
-- history with the AI Agent
CREATE TABLE chat_sessions (
    session_id TEXT PRIMARY KEY,
    chat_session JSON NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TRIGGER chat_sessions_updated_at
AFTER UPDATE ON chat_sessions
WHEN NEW.updated_at = OLD.updated_at
BEGIN
    UPDATE chat_sessions
    SET updated_at = CURRENT_TIMESTAMP
    WHERE session_id = OLD.session_id;
END;
