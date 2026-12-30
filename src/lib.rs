//! Boardlings: a living board for your coding agents. See `docs/architecture.md`.
// They panic when whoever reads leaves early. `out!` and `err!`, in src/util.rs, do not.
#![deny(clippy::print_stdout, clippy::print_stderr)]
pub mod access;
pub mod client;
pub mod demo;
pub mod door;
pub mod http;
pub mod mcp;
pub mod net;
pub mod paths;
pub mod rules;
pub mod said;
pub mod scrub;
pub mod shell;
pub mod spaces;
pub mod store;
pub mod t3;
pub mod util;
