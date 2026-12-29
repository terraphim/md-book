pub mod book;
pub mod config;
pub mod core;
pub mod llms_md;
pub mod pagefind_service;
pub mod paths;
pub mod pipeline;
pub mod render;
pub mod watch;

// Optional server module for native builds only
#[cfg(feature = "server")]
pub mod server;

pub use config::BookConfig;
pub use core::{build, Args, PageInfo};
pub use pagefind_service::{PagefindBuilder, PagefindError};
pub use pipeline::BuildReport;
pub use watch::SelfWriteFilter;

// Re-export server functionality when available
#[cfg(feature = "server")]
pub use server::{book_routes, resolve_bind_addr, serve_book, serve_book_on};

// WASM-specific exports
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn wasm_process_markdown(content: &str) -> String {
    // Basic markdown processing for WASM
    markdown::to_html(content)
}
