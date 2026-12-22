// SPDX-License-Identifier: AGPL-3.0-only
//! Beryl's document engine: the yrs document model, the ops engine, the sanitizer, history and
//! storage (ARCHITECTURE §2–3). The app crate owns windows and IPC; this crate owns the document.

pub mod appdb;
pub mod codegen;
pub mod components;
pub mod diagram;
pub mod material;
pub mod motion;
pub mod repo;
pub mod review;
pub mod taste;
pub mod css;
pub mod design;
pub mod drafts;
pub mod history;
pub mod html;
pub mod id;
pub mod memory;
pub mod model;
pub mod ops;
pub mod order;
pub mod page;
pub mod project;
pub mod sanitize;
pub mod scene;
pub mod store;
pub mod tailwind;
pub mod tasks;

/// The engine lives behind a Mutex in the app and moves between IPC threads.
#[cfg(test)]
#[test]
fn engine_types_are_send() {
    fn send<T: Send>() {}
    send::<project::Project>();
    send::<appdb::AppDb>();
}
