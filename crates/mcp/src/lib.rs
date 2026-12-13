//! The Model Context Protocol over standard input and output. Adapted from NoteCraft's server.

mod backend;
mod server;
mod tools;

pub use backend::{Backend, Headless, Remote, engine, key_file};
pub use server::{PROTOCOL_VERSION, handle_line, serve};
