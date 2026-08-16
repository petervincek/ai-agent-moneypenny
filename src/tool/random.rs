use anyhow::anyhow;
use rand::RngExt;
use tracing::debug;

use crate::tool::tool_service::ToolService;

#[derive(Debug, Clone)]
pub struct Random {}

impl Default for Random {
    fn default() -> Self {
        Self::new()
    }
}

impl Random {
    pub fn new() -> Self {
        Self {}
    }

    pub fn generate_random_integer(&self, upper_bound: u32) -> u32 {
        debug!(
            "Request to generate random integer number with upper bound (inclusive): {upper_bound}"
        );
        // just as a example, this can be later on improved
        let mut rng = rand::rng();
        rng.random_range(0..=upper_bound)
    }
}

impl ToolService for Random {
    fn execute(&self, args: &serde_json::Value) -> anyhow::Result<String> {
        let upper_bound = args
            .get("upper_bound")
            .and_then(|value| value.as_u64())
            .ok_or_else(|| anyhow!("missing upper bound"))?;
        // let upper_bound = upper_bound.parse::<u32>()?;
        let result = self.generate_random_integer(upper_bound as u32);
        Ok(result.to_string())
    }
}
