//! Why a shared server cannot be prepared. No variant carries output of
//! Docker or SQL text: both can quote a password.

use thiserror::Error;

use crate::registry::RegistryError;

/// A failure of a shared service operation. These are tool failures.
#[derive(Debug, Error)]
pub enum SharedError {
    /// The docker program cannot be started.
    #[error("cannot run {program}: {reason}")]
    Unavailable {
        /// The program.
        program: String,
        /// Why.
        reason: String,
    },
    /// A docker call did not finish in time.
    #[error("docker {step} did not finish within {seconds} seconds")]
    TimedOut {
        /// The call.
        step: &'static str,
        /// The limit.
        seconds: u64,
    },
    /// A docker call failed.
    #[error("docker {step} failed")]
    Failed {
        /// The call.
        step: &'static str,
    },
    /// The server did not accept connections in time.
    #[error("the shared server {server} did not become ready")]
    NotReady {
        /// The container.
        server: String,
    },
    /// A rule of devslot refuses the operation.
    #[error("{0}")]
    Refused(String),
    /// Every port of slot 0 is taken.
    #[error("no port is left in slot 0 for a shared server")]
    NoServerPort,
    /// The password store cannot be used.
    #[error("cannot use the shared secrets folder {path}: {reason}")]
    Secrets {
        /// The folder or file.
        path: String,
        /// Why.
        reason: String,
    },
    /// The registry cannot be read or written.
    #[error(transparent)]
    Registry(#[from] RegistryError),
}
