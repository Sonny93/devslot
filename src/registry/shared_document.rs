//! The shared servers and the shared uses of the registry document: read
//! leniently, written whole, so a hand edit never makes the registry unusable.

use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, value};

use super::RegistryError;
use crate::service_images::is_storable_image;
use crate::shared::model::{
    SharedAssignment, SharedFamily, SharedServerRecord, SharedUse, TestDatabase,
    has_valid_variables, is_valid_identifier, is_valid_server_name,
};

const SERVER_KEY: &str = "shared_server";
const SHARED_KEY: &str = "shared";

/// Reads the `[[shared_server]]` tables; an entry that is not readable is
/// skipped.
pub fn read_servers(document: &DocumentMut) -> Vec<SharedServerRecord> {
    let Some(tables) = document.get(SERVER_KEY).and_then(Item::as_array_of_tables) else {
        return Vec::new();
    };
    let mut servers: Vec<SharedServerRecord> = Vec::new();
    for table in tables {
        let Some(server) = read_server(table) else {
            continue;
        };
        if servers
            .iter()
            .all(|known| known.name != server.name && known.port != server.port)
        {
            servers.push(server);
        }
    }
    servers
}

fn read_server(table: &Table) -> Option<SharedServerRecord> {
    let name = table
        .get("name")?
        .as_str()
        .filter(|name| is_valid_server_name(name))?;
    let image = table
        .get("image")?
        .as_str()
        .filter(|image| is_storable_image(image))?;
    let family = SharedFamily::from_word(table.get("family")?.as_str()?)?;
    let volume = table
        .get("volume")?
        .as_str()
        .filter(|volume| is_valid_server_name(volume))?;
    Some(SharedServerRecord {
        name: name.to_owned(),
        image: image.to_owned(),
        family,
        port: read_port(table.get("port")?)?,
        target: read_port(table.get("target")?)?,
        volume: volume.to_owned(),
    })
}

fn read_port(item: &Item) -> Option<u16> {
    item.as_integer()
        .and_then(|number| u16::try_from(number).ok())
}

/// Reads the `shared` key of an instance entry.
pub fn read_uses(table: &Table) -> Vec<SharedUse> {
    let Some(uses) = table.get(SHARED_KEY).and_then(Item::as_table_like) else {
        return Vec::new();
    };
    let mut read: Vec<SharedUse> = uses
        .iter()
        .filter_map(|(service, item)| read_use(service, item.as_table_like()?))
        .collect();
    read.sort_by(|first, second| first.service.cmp(&second.service));
    read
}

fn read_use(service: &str, fields: &dyn TableLike) -> Option<SharedUse> {
    let text = |key: &str| fields.get(key).and_then(Item::as_str).map(str::to_owned);
    let shared = SharedUse {
        service: service.to_owned(),
        image: text("image").filter(|image| is_storable_image(image))?,
        family: SharedFamily::from_word(&text("family")?)?,
        port_variable: text("port_var")?,
        scale_variable: text("scale_var")?,
        user_variable: text("user_var")?,
        password_variable: text("password_var")?,
        database_variable: text("database_var")?,
        has_test_database: fields
            .get("has_test")
            .and_then(Item::as_bool)
            .unwrap_or(false),
        is_active: fields
            .get("active")
            .and_then(Item::as_bool)
            .unwrap_or(false),
        assignment: read_assignment(fields),
    };
    has_valid_variables(&shared).then_some(shared)
}

fn read_assignment(fields: &dyn TableLike) -> Option<SharedAssignment> {
    let text = |key: &str| fields.get(key).and_then(Item::as_str);
    let server = text("server").filter(|server| is_valid_server_name(server))?;
    let database = text("database").filter(|name| is_valid_identifier(name))?;
    let role = text("role").filter(|name| is_valid_identifier(name))?;
    Some(SharedAssignment {
        server: server.to_owned(),
        port: fields.get("server_port").and_then(read_port)?,
        database: database.to_owned(),
        role: role.to_owned(),
        is_created: fields
            .get("created")
            .and_then(Item::as_bool)
            .unwrap_or(false),
        test: read_test_database(fields),
    })
}

fn read_test_database(fields: &dyn TableLike) -> Option<TestDatabase> {
    let name = fields
        .get("test_database")
        .and_then(Item::as_str)
        .filter(|name| is_valid_identifier(name))?;
    Some(TestDatabase {
        name: name.to_owned(),
        is_created: fields
            .get("test_created")
            .and_then(Item::as_bool)
            .unwrap_or(false),
    })
}

/// The inline table of the `shared` key, `None` when there is no use.
pub fn uses_value(uses: &[SharedUse]) -> Option<InlineTable> {
    if uses.is_empty() {
        return None;
    }
    let mut table = InlineTable::new();
    for shared in uses {
        table.insert(&shared.service, use_fields(shared).into());
    }
    Some(table)
}

fn use_fields(shared: &SharedUse) -> InlineTable {
    let mut fields = InlineTable::new();
    fields.insert("image", shared.image.as_str().into());
    fields.insert("family", shared.family.word().into());
    fields.insert("port_var", shared.port_variable.as_str().into());
    fields.insert("scale_var", shared.scale_variable.as_str().into());
    fields.insert("user_var", shared.user_variable.as_str().into());
    fields.insert("password_var", shared.password_variable.as_str().into());
    fields.insert("database_var", shared.database_variable.as_str().into());
    fields.insert("active", shared.is_active.into());
    fields.insert("has_test", shared.has_test_database.into());
    if let Some(assignment) = &shared.assignment {
        fields.insert("server", assignment.server.as_str().into());
        fields.insert("server_port", i64::from(assignment.port).into());
        fields.insert("database", assignment.database.as_str().into());
        fields.insert("role", assignment.role.as_str().into());
        fields.insert("created", assignment.is_created.into());
        if let Some(test) = &assignment.test {
            fields.insert("test_database", test.name.as_str().into());
            fields.insert("test_created", test.is_created.into());
        }
    }
    fields
}

/// Writes the uses into an instance table, only when they differ.
pub fn set_uses(table: &mut Table, uses: &[SharedUse]) {
    if read_uses(table) == uses {
        return;
    }
    match uses_value(uses) {
        Some(inline) => {
            table.insert(SHARED_KEY, value(inline));
        }
        None => {
            table.remove(SHARED_KEY);
        }
    }
}

/// Adds or replaces the `[[shared_server]]` table called like `record`.
pub fn save_server(
    document: &mut DocumentMut,
    record: &SharedServerRecord,
    file: &std::path::Path,
) -> Result<(), RegistryError> {
    let tables = server_tables(document, file)?;
    let position = tables
        .iter()
        .position(|table| table.get("name").and_then(Item::as_str) == Some(record.name.as_str()));
    let table = server_table(record);
    match position {
        Some(index) => {
            if let Some(existing) = tables.get_mut(index) {
                *existing = table;
            }
        }
        None => tables.push(table),
    }
    Ok(())
}

/// Removes the table called `name`, when there is one.
pub fn remove_server(
    document: &mut DocumentMut,
    name: &str,
    file: &std::path::Path,
) -> Result<(), RegistryError> {
    if document.get(SERVER_KEY).is_none() {
        return Ok(());
    }
    let tables = server_tables(document, file)?;
    let position = tables
        .iter()
        .position(|table| table.get("name").and_then(Item::as_str) == Some(name));
    if let Some(index) = position {
        tables.remove(index);
    }
    if tables.is_empty() {
        document.remove(SERVER_KEY);
    }
    Ok(())
}

fn server_table(record: &SharedServerRecord) -> Table {
    let mut table = Table::new();
    table.insert("name", value(record.name.as_str()));
    table.insert("image", value(record.image.as_str()));
    table.insert("family", value(record.family.word()));
    table.insert("port", value(i64::from(record.port)));
    table.insert("target", value(i64::from(record.target)));
    table.insert("volume", value(record.volume.as_str()));
    table
}

fn server_tables<'a>(
    document: &'a mut DocumentMut,
    file: &std::path::Path,
) -> Result<&'a mut ArrayOfTables, RegistryError> {
    document
        .entry(SERVER_KEY)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or_else(|| RegistryError::Malformed {
            path: file.to_path_buf(),
            entry: SERVER_KEY.to_owned(),
            reason: "must be a list of [[shared_server]] tables".to_owned(),
        })
}
