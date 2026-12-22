//! Why a hook did not do its job, and the exit code each reason gives.

use thiserror::Error;

use super::input::InputError;
use crate::checkout::CheckoutError;
use crate::cli::exit_code;
use crate::commands::worktree_creation::CreationFailure;
use crate::error::ToolError;
use crate::worktree_lock::WorktreeLockError;

/// A failure of `worktree-create`, `worktree-remove` or `session-start`.
#[derive(Debug, Error)]
pub enum HookFailure {
    /// The input on stdin is unusable.
    #[error(transparent)]
    Input(#[from] InputError),
    /// The worktree was not created.
    #[error(transparent)]
    Creation(#[from] CreationFailure),
    /// The lock file of the worktree cannot be used.
    #[error(transparent)]
    Lock(#[from] WorktreeLockError),
    /// The checkout cannot be examined.
    #[error(transparent)]
    Checkout(#[from] CheckoutError),
    /// A devslot file or Docker failed.
    #[error(transparent)]
    Tool(#[from] ToolError),
}

impl HookFailure {
    /// 1 when git or the state of the folder refused the operation, 2 when
    /// the tool itself failed or the input is invalid.
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Creation(failure) => failure.exit_code(),
            _ => exit_code::TOOL_FAILURE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_worktree::WorktreeGitError;

    #[test]
    fn should_exit_1_when_git_refuses() {
        let failure = HookFailure::from(CreationFailure::Git(WorktreeGitError::Rejected {
            command: "worktree add",
        }));

        assert_eq!(failure.exit_code(), 1);
    }

    #[test]
    fn should_exit_2_when_the_name_is_invalid() {
        let failure = HookFailure::from(CreationFailure::InvalidName {
            name: "..".to_owned(),
            reason: "x",
        });

        assert_eq!(failure.exit_code(), 2);
    }
}
