//! Projects, undo, background work and the operations every client uses.
//!
//! Clients talk to the engine through a [`Client`], which finds the running engine or starts one. The engine itself is
//! an [`Engine`] behind [`serve`].

mod ai;
mod answer;
mod base;
mod cache;
mod changes;
mod client;
mod colours;
mod confirmed;
mod desk;
mod disk;
mod door;
mod drafts;
mod engine;
mod facts;
mod files;
mod finished;
mod helper;
mod history;
mod id;
mod interface;
mod limited;
mod network;
mod next;
mod now;
pub mod operations;
mod photo_colours;
mod pictures;
mod project;
mod refused;
mod repairs;
mod reports;
mod running;
mod screen;
mod secret;
mod server;
#[cfg(test)]
mod tests;
mod web;
mod what_if;
mod words;
mod work;
mod workshop;

pub use ai::{DINOV3_LICENCE, remove_ai_model};
pub use answer::{Answer, Caller, Picture};
pub use client::{Client, ClientError};
pub use engine::{Engine, usual_home};
pub use helper::help;
pub use interface::licences;
pub use network::Access;
pub use screen::show_page;
pub use server::serve;
