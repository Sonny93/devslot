//! One pass over `/proc` for the whole machine, for `ds ls`: the Claude Code
//! processes of the user with their working directory, and who holds the
//! listening sockets on the ports of the instances. The file descriptors are
//! walked only when such a socket exists.

use std::collections::HashSet;

use super::proc_root::ProcRoot;
use super::{CLAUDE_COMM, ClaudeProcess, ListenerProcess, SessionProcess, Survey};

/// The `claude` processes of the user `own_uid` and the holders of the
/// listening sockets of the same user on `ports`.
pub fn survey(root: &ProcRoot, own_uid: u32, ports: &[u16]) -> Survey {
    let sockets = root.listening_sockets(ports, own_uid);
    let inodes: HashSet<u64> = sockets.iter().map(|socket| socket.inode).collect();
    let mut found = Survey::default();
    for pid in root.process_ids() {
        if let Some(claude) = claude_process(root, own_uid, pid) {
            found.claudes.push(claude);
        }
        if inodes.is_empty() {
            continue;
        }
        let held = root.held_sockets(pid, &inodes);
        for socket in sockets.iter().filter(|socket| held.contains(&socket.inode)) {
            found.listeners.push(ListenerProcess {
                port: socket.port,
                pid,
                comm: root.comm(pid),
                cgroup: root.cgroup(pid),
            });
        }
    }
    found.claudes.sort_by_key(|claude| claude.session.pid);
    found
        .listeners
        .sort_by_key(|listener| (listener.port, listener.pid));
    found
        .listeners
        .dedup_by_key(|listener| (listener.port, listener.pid));
    found
}

fn claude_process(root: &ProcRoot, own_uid: u32, pid: i32) -> Option<ClaudeProcess> {
    if root.comm(pid) != CLAUDE_COMM || root.real_uid(pid) != Some(own_uid) {
        return None;
    }
    let stat = root.stat(pid).filter(|stat| !stat.is_dead())?;
    Some(ClaudeProcess {
        session: SessionProcess {
            pid,
            start_time: stat.start_time,
        },
        cwd: root.working_directory_unresolved(pid)?,
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::instance_processes::testing::{DEFAULT_START_TIME, FakeProc};

    const OWN_UID: u32 = 1000;
    const APP_PORT: u16 = 20_050;

    #[test]
    fn should_find_the_claude_processes_of_the_user_with_their_folder() {
        let fake = FakeProc::new();
        let work = fake.directory("work/feat");
        fake.add_process(10, 1, 10, "claude", &work);
        fake.add_process(11, 1, 11, "zsh", &work);
        fake.add_process(12, 1, 12, "claude", &work);
        fake.set_uid(12, 1001);

        let found = survey(&fake.root(), OWN_UID, &[APP_PORT]);

        assert_eq!(
            found.claudes,
            vec![ClaudeProcess {
                session: SessionProcess {
                    pid: 10,
                    start_time: DEFAULT_START_TIME
                },
                cwd: work
            }]
        );
    }

    #[test]
    fn should_not_find_a_claude_process_that_is_a_zombie() {
        let fake = FakeProc::new();
        fake.add_process(10, 1, 10, "claude", &fake.directory("work"));
        fake.set_state(10, 'Z');

        assert_eq!(survey(&fake.root(), OWN_UID, &[]).claudes, Vec::new());
    }

    #[test]
    fn should_name_the_holder_of_a_listening_socket_on_a_wanted_port() {
        let fake = FakeProc::new();
        fake.add_process(20, 1, 20, "node", &fake.directory("work"));
        fake.add_socket(20, 555);
        fake.add_listener(APP_PORT, 555, "0A");
        fake.set_unit_cgroup(20, "devslot-app-x.service");

        let found = survey(&fake.root(), OWN_UID, &[APP_PORT]);

        assert_eq!(found.listeners.len(), 1);
        assert_eq!(found.listeners[0].pid, 20);
        assert_eq!(found.listeners[0].port, APP_PORT);
        assert_eq!(found.listeners[0].comm, "node");
        assert!(found.listeners[0].cgroup.contains("devslot-app-x.service"));
    }

    #[test]
    fn should_ignore_a_listener_on_a_port_nobody_asked_for() {
        let fake = FakeProc::new();
        fake.add_process(20, 1, 20, "node", &fake.directory("work"));
        fake.add_socket(20, 555);
        fake.add_listener(3000, 555, "0A");

        assert_eq!(
            survey(&fake.root(), OWN_UID, &[APP_PORT]).listeners,
            Vec::new()
        );
    }

    #[test]
    fn should_list_each_holder_of_a_shared_socket_once() {
        let fake = FakeProc::new();
        let work = fake.directory("work");
        fake.add_process(20, 1, 20, "node", &work);
        fake.add_process(21, 20, 20, "node", &work);
        fake.add_socket(20, 555);
        fake.add_socket(21, 555);
        fake.add_listener(APP_PORT, 555, "0A");

        let pids: Vec<i32> = survey(&fake.root(), OWN_UID, &[APP_PORT])
            .listeners
            .iter()
            .map(|listener| listener.pid)
            .collect();

        assert_eq!(pids, vec![20, 21]);
    }
}
