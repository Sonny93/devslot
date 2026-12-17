//! Who is on the other end of a connection: the user id of the process that
//! owns the client socket, read from `/proc/net/tcp`. Anything that cannot be
//! determined counts as another user.

use std::net::{SocketAddr, SocketAddrV4};

const TCP_TABLE: &str = "/proc/net/tcp";
const LOCAL_COLUMN: usize = 1;
const REMOTE_COLUMN: usize = 2;
const UID_COLUMN: usize = 7;

/// Whether the peer of a connection from `client` to `server` runs as `own_uid`.
pub fn is_same_user(client: SocketAddr, server: SocketAddr, own_uid: u32) -> bool {
    let (SocketAddr::V4(client), SocketAddr::V4(server)) = (client, server) else {
        return false;
    };
    let Ok(table) = std::fs::read_to_string(TCP_TABLE) else {
        return false;
    };
    uid_of_connection(&table, client, server) == Some(own_uid)
}

/// The owner of the client end of the connection in `table`: the row whose
/// local address is the client and whose remote address is the server.
pub fn uid_of_connection(table: &str, client: SocketAddrV4, server: SocketAddrV4) -> Option<u32> {
    let local = encode(client);
    let remote = encode(server);
    table.lines().skip(1).find_map(|line| {
        let columns: Vec<&str> = line.split_whitespace().collect();
        let is_client_end = columns.get(LOCAL_COLUMN) == Some(&local.as_str())
            && columns.get(REMOTE_COLUMN) == Some(&remote.as_str());
        if !is_client_end {
            return None;
        }
        columns.get(UID_COLUMN)?.parse().ok()
    })
}

fn encode(address: SocketAddrV4) -> String {
    let host = u32::from_le_bytes(address.ip().octets());
    format!("{host:08X}:{:04X}", address.port())
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use pretty_assertions::assert_eq;

    use super::*;

    const TABLE: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:4E1F 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 11111 1 0000000000000000 100 0 0 10 0\n   1: 0100007F:D431 0100007F:4E1F 01 00000000:00000000 00:00000000 00000000  1000        0 22222 1 0000000000000000 20 4 30 10 -1\n   2: 0100007F:4E1F 0100007F:D431 01 00000000:00000000 00:00000000 00000000  1000        0 33333 1 0000000000000000 20 4 30 10 -1\n   3: 0100007F:D432 0100007F:4E1F 01 00000000:00000000 00:00000000 00000000  1234        0 44444 1 0000000000000000 20 4 30 10 -1\n";

    fn address(port: u16) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
    }

    #[test]
    fn should_give_the_uid_of_the_row_that_holds_the_client_end() {
        assert_eq!(
            uid_of_connection(TABLE, address(0xD431), address(0x4E1F)),
            Some(1000)
        );
        assert_eq!(
            uid_of_connection(TABLE, address(0xD432), address(0x4E1F)),
            Some(1234)
        );
    }

    #[test]
    fn should_give_nothing_when_the_connection_is_not_in_the_table() {
        assert_eq!(
            uid_of_connection(TABLE, address(0xD433), address(0x4E1F)),
            None
        );
        assert_eq!(uid_of_connection("", address(1), address(2)), None);
    }

    #[test]
    fn should_not_take_the_server_end_for_the_client_end() {
        assert_eq!(
            uid_of_connection(TABLE, address(0x4E1F), address(0xD431)),
            Some(1000)
        );
        assert_eq!(
            uid_of_connection(TABLE, address(0x4E1F), address(0xD432)),
            None
        );
    }

    #[test]
    fn should_refuse_an_ipv6_peer() {
        let client: SocketAddr = "[::1]:5000".parse().unwrap();
        let server: SocketAddr = "[::1]:6000".parse().unwrap();

        assert!(!is_same_user(client, server, 1000));
    }
}
