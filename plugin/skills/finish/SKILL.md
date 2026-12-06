---
name: finish
description: Close the current worktree task. Lands the work on the base branch with ds worktree land (which pushes it), then removes the session's worktree, which also stops the app and deletes the instance's containers and volumes.
disable-model-invocation: true
---

# Finish the worktree task

1. Invoking this skill is the user's go-ahead to land and remove: do not ask again.
2. If the session is not in a linked worktree (no EnterWorktree, or the main checkout), there is nothing to land or remove. If the checkout has a registered devslot instance whose app or services run, offer `ds down`. Stop.
3. If there are uncommitted changes, stop and tell the user: they decide whether to commit with their commit flow or discard. Do not commit on your own unless the user said so in the same message.
4. Run `ds worktree land` with an explicit Bash timeout of 180000 ms. It fast-forwards the base, pushes it and deletes the branch of the worktree on the remote when that is safe. When it refuses because the base moved (exit 1): run `git rebase <base>` in the worktree, resolve the conflicts, rerun the project's checks (the project's CLAUDE.md says which), commit, and run `ds worktree land` again. When a conflict is not obvious to resolve, stop and ask. Never push the base yourself, never force.
5. Read the line of the output that starts with `land: ` and the exit code. No line, or an unreadable one: keep the worktree and say so.
6. Only when the exit code is 0 and the line says `base=pushed` or `base=no-remote`, leave with ExitWorktree, action `remove`, `discard_changes: true`, without asking anything. This stops the app and deletes the instance's containers and volumes: no `ds down` before.
   - `base=disabled` (`[land] push = false`): keep the worktree, push the branch (`git push origin <branch>`, never the base) and report "branch pushed, pull request to open".
   - Exit 3: the base was not pushed. Keep the worktree and report the reason from the line; for `ambiguous-remote`, give `git config remote.pushDefault <name>`.
7. If ExitWorktree says the worktree was kept, run `ds ls`, which says why, and tell the user.
8. Report so it reads alone: what moved on the base (the land output), how many commits of the base outside the branch were pushed too when the output says so, then either "worktree and branches deleted, you can close the conversation" or what remains and why.
