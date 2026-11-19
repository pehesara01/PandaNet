//! PandaNet core engine.
//!
//! Everything here is UI-free and Tauri-free so it can be reused and tested
//! on any platform. The Tauri layer (`src-tauri/src`) only adapts these
//! building blocks into commands and events.

pub mod certpin;
pub mod dl;
pub mod ipinfo;
pub mod latency;
pub mod link;
pub mod process;
pub mod stats;
pub mod store;
pub mod sub;
pub mod sysproxy;
pub mod tunmode;
pub mod urltest;
pub mod xrayconf;

pub use link::{parse_link, Protocol, ProxyMeta, ServerConfig};
pub use store::{AppStore, Settings, Subscription, Usage};

/// Where a tunnel should send traffic.
#[derive(Debug, Clone)]
pub enum ProxyTarget {
    /// Route through a parsed server config.
    Server(ServerConfig),
    /// Route everything direct (used by tests / "no proxy" mode).
    Direct,
}
