//! Shared services: one Postgres server per exact image for the whole machine,
//! one database and one role per instance. The registry holds who uses what,
//! Docker holds the containers, and a 0600 folder holds the passwords.

pub mod candidate;
pub mod docker;
pub mod environment;
pub mod error;
#[cfg(test)]
pub(crate) mod fake;
pub mod lifecycle;
pub mod merge;
pub mod model;
pub mod names;
pub mod secrets;
pub mod server;
pub mod test_database;
