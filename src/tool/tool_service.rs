use anyhow::Result;

pub trait ToolService: Send + Sync {
    fn execute(&self, args: &serde_json::Value) -> Result<String>;
}
