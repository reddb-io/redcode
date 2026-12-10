//! 1:1 port of `packages/session-ui/src/pierre/worker.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineDiffType {
    None,
    #[default]
    WordLine,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerPoolConfig {
    pub pool_size: usize,
    pub theme: String,
    pub line_diff_type: LineDiffType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_line_diff_length: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokenize_max_line_length: Option<usize>,
    pub preferred_highlighter: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerPoolHandle {
    pub config: WorkerPoolConfig,
    pub initialized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerPools {
    pub unified: Option<WorkerPoolHandle>,
    pub split: Option<WorkerPoolHandle>,
}

pub fn worker_factory() -> &'static str {
    "shiki-wasm"
}

pub fn create_pool(line_diff_type: LineDiffType) -> WorkerPoolHandle {
    let is_none = line_diff_type == LineDiffType::None;
    WorkerPoolHandle {
        config: WorkerPoolConfig {
            pool_size: 2,
            theme: "OpenCode".to_owned(),
            line_diff_type,
            max_line_diff_length: is_none.then_some(0),
            tokenize_max_line_length: is_none.then_some(1),
            preferred_highlighter: "shiki-wasm".to_owned(),
        },
        initialized: true,
    }
}

pub fn get_worker_pool(line_diff_type: LineDiffType) -> WorkerPoolHandle {
    create_pool(line_diff_type)
}

pub fn get_worker_pools() -> WorkerPools {
    let pool = get_worker_pool(LineDiffType::WordLine);
    WorkerPools {
        unified: Some(pool.clone()),
        split: Some(pool),
    }
}
