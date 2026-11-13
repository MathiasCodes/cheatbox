//! Writing data files with `toml_edit`: updating, inserting and deleting entries
//! and creating environment files. Comments, formatting and the order of all
//! untouched content are preserved.
//!
//! Entries have no identifier. An entry is located by its file, list, index and
//! original values; every edit is applied to the file content at the time of
//! saving and fails if the entry has changed on disk in the meantime.

use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use super::files::file_name_for_environment;
use super::keys::normalise_keys;
use super::model::{Command, Environment, Os, Shortcut};

/// Field order of an entry, as written by the migration.
const FIELD_ORDER: [&str; 6] = ["name", "", "category", "description", "os", "keywords"];

/// Kind of an entry and the list it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    Shortcut,
    Command,
}

impl EntryKind {
    /// Key of the list in the data file.
    pub fn list_key(self) -> &'static str {
        match self {
            EntryKind::Shortcut => "shortcuts",
            EntryKind::Command => "commands",
        }
    }

    /// Key of the main value: `keys` or `command`.
    pub fn value_key(self) -> &'static str {
        match self {
            EntryKind::Shortcut => "keys",
            EntryKind::Command => "command",
        }
    }

    fn field_order(self) -> [&'static str; 6] {
        let mut order = FIELD_ORDER;
        order[1] = self.value_key();
        order
    }
}

/// Values of an entry of either kind; `value` holds the keys or the command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryValues {
    pub name: String,
    pub value: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub os: Option<Os>,
    pub keywords: Vec<String>,
}

impl From<&Shortcut> for EntryValues {
    fn from(shortcut: &Shortcut) -> Self {
        EntryValues {
            name: shortcut.name.clone(),
            value: shortcut.keys.clone(),
            description: shortcut.description.clone(),
            category: shortcut.category.clone(),
            os: shortcut.os,
            keywords: shortcut.keywords.clone(),
        }
    }
}

impl From<&Command> for EntryValues {
    fn from(command: &Command) -> Self {
        EntryValues {
            name: command.name.clone(),
            value: command.command.clone(),
            description: command.description.clone(),
            category: command.category.clone(),
            os: command.os,
            keywords: command.keywords.clone(),
        }
    }
}

impl EntryValues {
    /// The values of entry `index` of the `kind` list of `environment`.
    pub fn of(environment: &Environment, kind: EntryKind, index: usize) -> Option<EntryValues> {
        match kind {
            EntryKind::Shortcut => environment.shortcuts.get(index).map(EntryValues::from),
            EntryKind::Command => environment.commands.get(index).map(EntryValues::from),
        }
    }
}

/// An entry as it was loaded: file, list, index and original values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryLocation {
    pub path: PathBuf,
    pub kind: EntryKind,
    pub index: usize,
    pub original: EntryValues,
}

impl EntryLocation {
    /// Location of entry `index` of the `kind` list of a loaded `environment`.
    pub fn of(environment: &Environment, kind: EntryKind, index: usize) -> Option<EntryLocation> {
        Some(EntryLocation {
            path: environment.source.clone(),
            kind,
            index,
            original: EntryValues::of(environment, kind, index)?,
        })
    }
}

/// Where an entry is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// The data file of an existing environment.
    File(&'a Path),
    /// A new environment with a new data file in `dir`.
    NewEnvironment { dir: &'a Path, name: &'a str },
}

/// Error while writing a data file.
#[derive(Debug)]
pub enum WriteError {
    /// The entry to save is invalid.
    Invalid(String),
    /// The file cannot be read or written.
    Io { path: PathBuf, source: io::Error },
    /// The file is not valid TOML or not a valid data file.
    Parse { path: PathBuf, message: String },
    /// The entry no longer has its original values or no longer exists.
    ChangedOnDisk { path: PathBuf },
    /// The file of a new environment already exists.
    Exists { path: PathBuf },
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Invalid(message) => f.write_str(message),
            WriteError::Io { path, source } => write!(f, "{}: {source}", path.display()),
            WriteError::Parse { path, message } => write!(f, "{}: {message}", path.display()),
            WriteError::ChangedOnDisk { path } => write!(
                f,
                "{}: the entry has changed on disk; close the edit window and open the entry again",
                path.display()
            ),
            WriteError::Exists { path } => write!(f, "{}: the file already exists", path.display()),
        }
    }
}

impl std::error::Error for WriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WriteError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Saves an entry: updates it in place if `original` is in the target file;
/// otherwise inserts it into the target (creating a new environment file if
/// needed) and then deletes `original`, if given.
pub fn save_entry(
    original: Option<&EntryLocation>,
    target: Target<'_>,
    kind: EntryKind,
    values: &EntryValues,
) -> Result<(), WriteError> {
    if let Some(original) = original
        && original.kind != kind
    {
        return Err(WriteError::Invalid(
            "the type of an existing entry cannot be changed".to_string(),
        ));
    }
    match (original, target) {
        (Some(original), Target::File(path)) if original.path == path => {
            update_entry(original, values)
        }
        (original, target) => {
            // Checked before inserting, so a stale entry is not copied.
            if let Some(original) = original {
                check_unchanged(original)?;
            }
            match target {
                Target::File(path) => insert_entry(path, kind, values).map(|_| ()),
                Target::NewEnvironment { dir, name } => {
                    create_environment(dir, name, kind, values).map(|_| ())
                }
            }?;
            original.map_or(Ok(()), delete_entry)
        }
    }
}

/// Updates an entry in place: only changed fields are set or removed, comments
/// and formatting of everything else are kept.
pub fn update_entry(location: &EntryLocation, values: &EntryValues) -> Result<(), WriteError> {
    let values = prepare(location.kind, values)?;
    let (mut doc, line_ending) = open_checked(location)?;
    let table = entry_table(&mut doc, location)?;
    apply_values(table, location.kind, &values);
    write_document(&location.path, &doc, line_ending)
}

/// Inserts a new entry after the last entry of its list with the same category,
/// or at the end of the list; returns its index.
pub fn insert_entry(
    path: &Path,
    kind: EntryKind,
    values: &EntryValues,
) -> Result<usize, WriteError> {
    let values = prepare(kind, values)?;
    let (mut doc, line_ending) = open(path)?;
    let index = insert_into(&mut doc, path, kind, &values)?;
    write_document(path, &doc, line_ending)?;
    Ok(index)
}

/// Deletes an entry, including the comments directly above it.
pub fn delete_entry(location: &EntryLocation) -> Result<(), WriteError> {
    let (mut doc, line_ending) = open_checked(location)?;
    let list_key = location.kind.list_key();
    let list = doc
        .get_mut(list_key)
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| changed(&location.path))?;
    if location.index >= list.len() {
        return Err(changed(&location.path));
    }
    list.remove(location.index);
    if list.is_empty() {
        doc.remove(list_key);
    }
    write_document(&location.path, &doc, line_ending)
}

/// Creates the data file of a new environment named `name` in `dir`, containing
/// the entry; fails if the file exists. Returns the path of the new file.
pub fn create_environment(
    dir: &Path,
    name: &str,
    kind: EntryKind,
    values: &EntryValues,
) -> Result<PathBuf, WriteError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(WriteError::Invalid(
            "the environment name must not be empty".to_string(),
        ));
    }
    let values = prepare(kind, values)?;
    let path = dir.join(file_name_for_environment(name));
    if path.exists() {
        return Err(WriteError::Exists { path });
    }
    let mut doc = DocumentMut::new();
    doc.insert("name", Item::Value(string_value(name)));
    insert_into(&mut doc, &path, kind, &values)?;
    write_document(&path, &doc, LineEnding::Lf)?;
    Ok(path)
}

/// Line ending of a file; new content follows the existing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineEnding {
    Lf,
    CrLf,
}

/// Validates the values and brings them into the form they are written in:
/// trimmed, keys in canonical notation, blank optional fields removed.
fn prepare(kind: EntryKind, values: &EntryValues) -> Result<EntryValues, WriteError> {
    let name = values.name.trim();
    if name.is_empty() {
        return Err(WriteError::Invalid(
            "the name must not be empty".to_string(),
        ));
    }
    let value = match kind {
        EntryKind::Shortcut => normalise_keys(&values.value)
            .map_err(|error| WriteError::Invalid(format!("invalid keys: {error}")))?,
        EntryKind::Command => {
            let command = values.value.trim();
            if command.is_empty() {
                return Err(WriteError::Invalid(
                    "the command must not be empty".to_string(),
                ));
            }
            command.to_string()
        }
    };
    let optional = |text: &Option<String>| {
        text.as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    Ok(EntryValues {
        name: name.to_string(),
        value,
        description: optional(&values.description),
        category: optional(&values.category),
        os: values.os,
        keywords: values
            .keywords
            .iter()
            .map(|keyword| keyword.trim())
            .filter(|keyword| !keyword.is_empty())
            .map(str::to_string)
            .collect(),
    })
}

/// Reads and parses a data file.
fn open(path: &Path) -> Result<(DocumentMut, LineEnding), WriteError> {
    let content = fs::read_to_string(path).map_err(|source| WriteError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let doc = content
        .parse::<DocumentMut>()
        .map_err(|error| WriteError::Parse {
            path: path.to_path_buf(),
            message: error.message().to_string(),
        })?;
    let line_ending = if content.contains("\r\n") {
        LineEnding::CrLf
    } else {
        LineEnding::Lf
    };
    Ok((doc, line_ending))
}

/// Reads a data file and checks that the entry still has its original values.
fn open_checked(location: &EntryLocation) -> Result<(DocumentMut, LineEnding), WriteError> {
    let (doc, line_ending) = open(&location.path)?;
    verify(&doc, location)?;
    Ok((doc, line_ending))
}

/// Checks that the entry still has its original values on disk.
fn check_unchanged(location: &EntryLocation) -> Result<(), WriteError> {
    open_checked(location).map(|_| ())
}

fn verify(doc: &DocumentMut, location: &EntryLocation) -> Result<(), WriteError> {
    let environment: Environment =
        toml::from_str(&doc.to_string()).map_err(|error| WriteError::Parse {
            path: location.path.clone(),
            message: error.message().to_string(),
        })?;
    match EntryValues::of(&environment, location.kind, location.index) {
        Some(current) if current == location.original => Ok(()),
        _ => Err(changed(&location.path)),
    }
}

fn changed(path: &Path) -> WriteError {
    WriteError::ChangedOnDisk {
        path: path.to_path_buf(),
    }
}

/// The table of a located entry.
fn entry_table<'a>(
    doc: &'a mut DocumentMut,
    location: &EntryLocation,
) -> Result<&'a mut Table, WriteError> {
    doc.get_mut(location.kind.list_key())
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|list| list.get_mut(location.index))
        .ok_or_else(|| unsupported_list(&location.path, location.kind))
}

fn unsupported_list(path: &Path, kind: EntryKind) -> WriteError {
    WriteError::Parse {
        path: path.to_path_buf(),
        message: format!(
            "\"{}\" must be written as a list of tables ([[{}]])",
            kind.list_key(),
            kind.list_key()
        ),
    }
}

/// Inserts a new table for the entry into its list; returns its index.
fn insert_into(
    doc: &mut DocumentMut,
    path: &Path,
    kind: EntryKind,
    values: &EntryValues,
) -> Result<usize, WriteError> {
    let mut table = Table::new();
    table.decor_mut().set_prefix("\n");
    apply_values(&mut table, kind, values);

    let list_key = kind.list_key();
    if !doc.contains_key(list_key) {
        // The new list's table takes the position of the first table that follows
        // it in the file (a shortcuts list goes before the commands list); with
        // equal positions, tables are written in the order of their keys.
        let mut list = toml_edit::ArrayOfTables::new();
        let following = (kind == EntryKind::Shortcut)
            .then(|| doc.get("commands").and_then(Item::as_array_of_tables))
            .flatten()
            .and_then(|commands| commands.get(0))
            .and_then(Table::position);
        table.set_position(following);
        list.push(table);
        doc.insert(list_key, Item::ArrayOfTables(list));
        if following.is_some()
            && let Some((key, item)) = doc.as_table_mut().remove_entry("commands")
        {
            doc.as_table_mut().insert_formatted(&key, item);
        }
        return Ok(0);
    }

    let list = doc
        .get_mut(list_key)
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| unsupported_list(path, kind))?;
    let category = values.category.as_deref();
    let index = (0..list.len())
        .rev()
        .find(|&i| {
            list.get(i)
                .is_some_and(|existing| existing.get("category").and_then(Item::as_str) == category)
        })
        .map_or(list.len(), |last| last + 1);
    // Without a position, a table is written directly after the table before it.
    table.set_position(None);
    list.insert(index, table);
    Ok(index)
}

/// Sets the fields of an entry table to `values`, in canonical field order for
/// new fields. Unchanged fields are not touched; empty optional fields are removed.
fn apply_values(table: &mut Table, kind: EntryKind, values: &EntryValues) {
    let order = kind.field_order();
    let fields: [(&str, Option<Desired>); 6] = [
        ("name", Some(Desired::Text(&values.name))),
        (kind.value_key(), Some(Desired::Text(&values.value))),
        ("category", values.category.as_deref().map(Desired::Text)),
        (
            "description",
            values.description.as_deref().map(Desired::Text),
        ),
        ("os", values.os.map(|os| Desired::Text(os.name()))),
        (
            "keywords",
            (!values.keywords.is_empty()).then_some(Desired::List(&values.keywords)),
        ),
    ];
    for (key, desired) in fields {
        match desired {
            None => {
                table.remove(key);
            }
            Some(desired) => match table.get_mut(key) {
                Some(item) if desired.matches(item) => {}
                Some(item) => {
                    let mut value = desired.to_value();
                    if let Some(old) = item.as_value() {
                        *value.decor_mut() = old.decor().clone();
                    }
                    *item = Item::Value(value);
                }
                None => insert_in_order(table, key, desired.to_value(), &order),
            },
        }
    }
}

/// A desired field value.
#[derive(Clone, Copy)]
enum Desired<'a> {
    Text(&'a str),
    List(&'a [String]),
}

impl Desired<'_> {
    fn matches(self, item: &Item) -> bool {
        match self {
            Desired::Text(text) => item.as_str() == Some(text),
            Desired::List(list) => item.as_array().is_some_and(|array| {
                array.len() == list.len()
                    && array
                        .iter()
                        .zip(list)
                        .all(|(value, wanted)| value.as_str() == Some(wanted))
            }),
        }
    }

    fn to_value(self) -> Value {
        match self {
            Desired::Text(text) => string_value(text),
            Desired::List(list) => {
                let mut array = Array::new();
                for item in list {
                    array.push_formatted(string_value(item));
                }
                Value::Array(array)
            }
        }
    }
}

/// Inserts a field before all fields that follow it in `order`.
fn insert_in_order(table: &mut Table, key: &str, value: Value, order: &[&str]) {
    let rank = |name: &str| order.iter().position(|o| *o == name).unwrap_or(order.len());
    let own = rank(key);
    table.insert(key, Item::Value(value));
    let following: Vec<String> = table
        .iter()
        .map(|(name, _)| name.to_string())
        .filter(|name| name != key && rank(name) > own)
        .collect();
    for name in following {
        if let Some((name, item)) = table.remove_entry(&name) {
            table.insert_formatted(&name, item);
        }
    }
}

/// A string value with the representation chosen by [`string_repr`].
fn string_value(text: &str) -> Value {
    let mut value = string_repr(text)
        .parse::<Value>()
        .unwrap_or_else(|_| Value::from(text));
    value.decor_mut().clear();
    value
}

/// TOML representation of a string, as in the migration: a basic string, a
/// literal string if the value contains `\` or `"` but no `'` (so commands stay
/// readable), or a multi-line basic string if the value contains a newline.
fn string_repr(text: &str) -> String {
    if text.contains('\n') {
        return format!("\"\"\"\n{}\"\"\"", escape(text, true));
    }
    let needs_escapes = text.contains('\\') || text.contains('"');
    let literal_possible =
        !text.contains('\'') && !text.chars().any(|c| c.is_control() && c != '\t');
    if needs_escapes && literal_possible {
        format!("'{text}'")
    } else {
        format!("\"{}\"", escape(text, false))
    }
}

fn escape(text: &str, multiline: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' if multiline => out.push('\n'),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push('\t'),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// Writes the document with the file's line ending.
fn write_document(
    path: &Path,
    doc: &DocumentMut,
    line_ending: LineEnding,
) -> Result<(), WriteError> {
    let content = doc.to_string();
    let content = match line_ending {
        LineEnding::Lf => content,
        LineEnding::CrLf => content.replace("\r\n", "\n").replace('\n', "\r\n"),
    };
    write_atomic(path, content.as_bytes()).map_err(|source| WriteError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Writes to a temporary file in the same directory and renames it over `path`,
/// so a crash cannot leave a half-written file. `rename` replaces an existing
/// file on Windows as well.
fn write_atomic(path: &Path, content: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Not a `.toml` file, so the loader ignores it if it is left behind.
    let temp = dir.join(format!(".{file_name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::load::load_dir;
    use tempfile::TempDir;

    const FIREFOX: &str = r#"# Firefox shortcuts, maintained by hand.
name = "Firefox"
description = "Web browser"   # optional

[detect]                      # optional
windows = ["firefox.exe"]

# Add-ons
[[shortcuts]]
name = "Open add-ons"
keys = "Ctrl + Shift + A"     # trailing comment
category = "Miscellaneous"
description = "Opens the add-ons and themes manager."

[[shortcuts]]
name = "Close tab"
keys = "Ctrl+W"
category = "Tabs"
os = "windows"


[[shortcuts]]
name = "Reopen tab"
keys = "Ctrl + Shift + T"
category = "Tabs"

[[commands]]
name = "Show profile directory"
command = 'explorer.exe "%APPDATA%\Mozilla\Firefox\Profiles"'
os = "windows"
keywords = ["settings"]
"#;

    fn data_dir(files: &[(&str, &str)]) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in files {
            fs::write(dir.path().join(name), content).unwrap();
        }
        dir
    }

    fn read(dir: &TempDir, name: &str) -> String {
        fs::read_to_string(dir.path().join(name)).unwrap()
    }

    fn environment(dir: &TempDir, name: &str) -> Environment {
        let result = load_dir(dir.path()).unwrap();
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
        result
            .environments
            .into_iter()
            .find(|env| env.name == name)
            .unwrap()
    }

    fn location(dir: &TempDir, env: &str, kind: EntryKind, index: usize) -> EntryLocation {
        EntryLocation::of(&environment(dir, env), kind, index).unwrap()
    }

    fn shortcut(name: &str, keys: &str, category: Option<&str>) -> EntryValues {
        EntryValues {
            name: name.to_string(),
            value: keys.to_string(),
            category: category.map(str::to_string),
            ..EntryValues::default()
        }
    }

    #[test]
    fn update_changes_only_the_touched_entry() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 2);
        let mut values = location.original.clone();
        values.name = "Restore tab".to_string();
        update_entry(&location, &values).unwrap();

        let expected = FIREFOX.replace("name = \"Reopen tab\"", "name = \"Restore tab\"");
        assert_eq!(read(&dir, "firefox.toml"), expected);
    }

    #[test]
    fn update_keeps_value_decor_and_writes_canonical_keys() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 0);
        let mut values = location.original.clone();
        values.value = "shift+ctrl+b".to_string();
        update_entry(&location, &values).unwrap();

        let expected = FIREFOX.replace(
            "keys = \"Ctrl + Shift + A\"     # trailing comment",
            "keys = \"Ctrl + Shift + B\"     # trailing comment",
        );
        assert_eq!(read(&dir, "firefox.toml"), expected);
    }

    #[test]
    fn unchanged_save_rewrites_non_canonical_keys_only() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 1);
        let values = location.original.clone();
        update_entry(&location, &values).unwrap();
        let expected = FIREFOX.replace("keys = \"Ctrl+W\"", "keys = \"Ctrl + W\"");
        assert_eq!(read(&dir, "firefox.toml"), expected);
    }

    #[test]
    fn update_removes_empty_optional_fields_and_adds_new_ones_in_order() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 1);
        let mut values = location.original.clone();
        values.os = None;
        values.description = Some("Closes the current tab.".to_string());
        values.keywords = vec!["close".to_string(), " ".to_string()];
        values.category = Some("  ".to_string());
        update_entry(&location, &values).unwrap();

        let expected = FIREFOX.replace(
            "name = \"Close tab\"\nkeys = \"Ctrl+W\"\ncategory = \"Tabs\"\nos = \"windows\"\n",
            "name = \"Close tab\"\nkeys = \"Ctrl + W\"\ndescription = \"Closes the current tab.\"\nkeywords = [\"close\"]\n",
        );
        assert_eq!(read(&dir, "firefox.toml"), expected);
    }

    #[test]
    fn new_field_goes_before_following_fields() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Command, 0);
        let mut values = location.original.clone();
        values.category = Some("Files".to_string());
        update_entry(&location, &values).unwrap();
        let expected = FIREFOX.replace(
            "Profiles\"'\nos = \"windows\"",
            "Profiles\"'\ncategory = \"Files\"\nos = \"windows\"",
        );
        assert_eq!(read(&dir, "firefox.toml"), expected);
    }

    #[test]
    fn update_detects_change_on_disk() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 2);
        let changed_content = FIREFOX.replace("Reopen tab", "Reopen closed tab");
        fs::write(dir.path().join("firefox.toml"), &changed_content).unwrap();

        let error = update_entry(&location, &shortcut("X", "A", None)).unwrap_err();
        assert!(matches!(error, WriteError::ChangedOnDisk { .. }), "{error}");
        assert!(error.to_string().contains("changed on disk"));
        assert_eq!(read(&dir, "firefox.toml"), changed_content);
    }

    #[test]
    fn delete_detects_removed_entry() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 2);
        let first = self::location(&dir, "Firefox", EntryKind::Shortcut, 0);
        delete_entry(&first).unwrap();
        let error = delete_entry(&location).unwrap_err();
        assert!(matches!(error, WriteError::ChangedOnDisk { .. }), "{error}");
    }

    #[test]
    fn insert_after_last_entry_of_same_category() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let path = dir.path().join("firefox.toml");
        let index = insert_entry(
            &path,
            EntryKind::Shortcut,
            &shortcut("Next tab", "ctrl + tab", Some("Tabs")),
        )
        .unwrap();
        assert_eq!(index, 3);
        let expected = FIREFOX.replace(
            "keys = \"Ctrl + Shift + T\"\ncategory = \"Tabs\"\n",
            "keys = \"Ctrl + Shift + T\"\ncategory = \"Tabs\"\n\n[[shortcuts]]\nname = \"Next tab\"\nkeys = \"Ctrl + Tab\"\ncategory = \"Tabs\"\n",
        );
        assert_eq!(read(&dir, "firefox.toml"), expected);

        let index = insert_entry(
            &path,
            EntryKind::Shortcut,
            &shortcut("Find", "Ctrl + F", Some("Miscellaneous")),
        )
        .unwrap();
        assert_eq!(index, 1);
        let env = environment(&dir, "Firefox");
        let names: Vec<&str> = env.shortcuts.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Open add-ons",
                "Find",
                "Close tab",
                "Reopen tab",
                "Next tab"
            ]
        );
    }

    #[test]
    fn insert_with_new_category_goes_to_end_of_list() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let path = dir.path().join("firefox.toml");
        let values = EntryValues {
            name: "Print".to_string(),
            value: "Ctrl + P".to_string(),
            category: Some("Page".to_string()),
            description: Some("Line one\nLine \"two\"".to_string()),
            os: Some(Os::Linux),
            keywords: vec!["paper".to_string(), "pdf".to_string()],
        };
        assert_eq!(
            insert_entry(&path, EntryKind::Shortcut, &values).unwrap(),
            3
        );
        let expected = FIREFOX.replace(
            "\n[[commands]]",
            "\n[[shortcuts]]\nname = \"Print\"\nkeys = \"Ctrl + P\"\ncategory = \"Page\"\ndescription = \"\"\"\nLine one\nLine \\\"two\\\"\"\"\"\nos = \"linux\"\nkeywords = [\"paper\", \"pdf\"]\n\n[[commands]]",
        );
        assert_eq!(read(&dir, "firefox.toml"), expected);
        let env = environment(&dir, "Firefox");
        assert_eq!(EntryValues::from(&env.shortcuts[3]), values);
    }

    #[test]
    fn insert_command_uses_literal_string_for_backslashes() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let path = dir.path().join("firefox.toml");
        let values = EntryValues {
            name: "Open temp".to_string(),
            value: "  cd C:\\Temp\n".to_string(),
            ..EntryValues::default()
        };
        assert_eq!(insert_entry(&path, EntryKind::Command, &values).unwrap(), 1);
        let content = read(&dir, "firefox.toml");
        assert!(
            content.ends_with(
                "keywords = [\"settings\"]\n\n[[commands]]\nname = \"Open temp\"\ncommand = 'cd C:\\Temp'\n"
            ),
            "{content}"
        );
    }

    #[test]
    fn first_shortcut_goes_before_commands() {
        let content = "name = \"Shell\"\n\n[[commands]]\nname = \"List\"\ncommand = \"ls\"\n";
        let dir = data_dir(&[("shell.toml", content)]);
        let path = dir.path().join("shell.toml");
        insert_entry(
            &path,
            EntryKind::Shortcut,
            &shortcut("Clear", "Ctrl + L", None),
        )
        .unwrap();
        assert_eq!(
            read(&dir, "shell.toml"),
            "name = \"Shell\"\n\n[[shortcuts]]\nname = \"Clear\"\nkeys = \"Ctrl + L\"\n\n[[commands]]\nname = \"List\"\ncommand = \"ls\"\n"
        );
        let env = environment(&dir, "Shell");
        assert_eq!(env.shortcuts.len(), 1);
        assert_eq!(env.commands.len(), 1);
    }

    #[test]
    fn first_command_goes_to_the_end() {
        let content = "name = \"Shell\"\n\n[[shortcuts]]\nname = \"Clear\"\nkeys = \"Ctrl + L\"\n";
        let dir = data_dir(&[("shell.toml", content)]);
        let path = dir.path().join("shell.toml");
        let values = EntryValues {
            name: "List".to_string(),
            value: "ls".to_string(),
            ..EntryValues::default()
        };
        insert_entry(&path, EntryKind::Command, &values).unwrap();
        assert_eq!(
            read(&dir, "shell.toml"),
            format!("{content}\n[[commands]]\nname = \"List\"\ncommand = \"ls\"\n")
        );
    }

    #[test]
    fn delete_removes_entry_with_its_comments() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        delete_entry(&location(&dir, "Firefox", EntryKind::Shortcut, 0)).unwrap();
        let start = FIREFOX.find("# Add-ons").unwrap();
        let end = FIREFOX.find("[[shortcuts]]\nname = \"Close tab\"").unwrap();
        let expected = format!("{}{}", &FIREFOX[..start], &FIREFOX[end..]);
        assert_eq!(read(&dir, "firefox.toml"), expected);
    }

    #[test]
    fn delete_last_entry_removes_the_list() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        delete_entry(&location(&dir, "Firefox", EntryKind::Command, 0)).unwrap();
        let end = FIREFOX.find("\n[[commands]]").unwrap();
        assert_eq!(read(&dir, "firefox.toml"), &FIREFOX[..end]);
        assert!(environment(&dir, "Firefox").commands.is_empty());
    }

    #[test]
    fn crlf_files_keep_their_line_endings() {
        let crlf = FIREFOX.replace('\n', "\r\n");
        let dir = data_dir(&[("firefox.toml", &crlf)]);
        let path = dir.path().join("firefox.toml");
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 2);
        let mut values = location.original.clone();
        values.name = "Restore tab".to_string();
        update_entry(&location, &values).unwrap();
        assert_eq!(
            read(&dir, "firefox.toml"),
            crlf.replace("Reopen tab", "Restore tab")
        );

        insert_entry(
            &path,
            EntryKind::Shortcut,
            &shortcut("New", "Ctrl + N", None),
        )
        .unwrap();
        let content = read(&dir, "firefox.toml");
        assert_eq!(
            content.matches('\n').count(),
            content.matches("\r\n").count()
        );
    }

    #[test]
    fn creates_new_environment_file() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let path = create_environment(
            dir.path(),
            " Visual Studio Code ",
            EntryKind::Shortcut,
            &shortcut("Format", "Shift+Alt+F", Some("Editing")),
        )
        .unwrap();
        assert_eq!(path, dir.path().join("visual-studio-code.toml"));
        assert_eq!(
            read(&dir, "visual-studio-code.toml"),
            "name = \"Visual Studio Code\"\n\n[[shortcuts]]\nname = \"Format\"\nkeys = \"Alt + Shift + F\"\ncategory = \"Editing\"\n"
        );
        let env = environment(&dir, "Visual Studio Code");
        assert_eq!(env.shortcuts[0].keys, "Alt + Shift + F");
    }

    #[test]
    fn new_environment_fails_if_file_exists() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let error = create_environment(
            dir.path(),
            "firefox",
            EntryKind::Shortcut,
            &shortcut("A", "A", None),
        )
        .unwrap_err();
        assert!(matches!(error, WriteError::Exists { .. }), "{error}");
        assert_eq!(read(&dir, "firefox.toml"), FIREFOX);
    }

    #[test]
    fn invalid_values_are_rejected() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let path = dir.path().join("firefox.toml");
        for values in [
            shortcut(" ", "A", None),
            shortcut("A", "Ctrl + ", None),
            shortcut("A", "", None),
        ] {
            let error = insert_entry(&path, EntryKind::Shortcut, &values).unwrap_err();
            assert!(matches!(error, WriteError::Invalid(_)), "{error}");
        }
        let error =
            insert_entry(&path, EntryKind::Command, &shortcut("A", " \n", None)).unwrap_err();
        assert!(matches!(error, WriteError::Invalid(_)), "{error}");
        assert_eq!(read(&dir, "firefox.toml"), FIREFOX);
    }

    #[test]
    fn save_moves_entry_to_other_environment() {
        let shell = "name = \"Shell\"\n";
        let dir = data_dir(&[("firefox.toml", FIREFOX), ("shell.toml", shell)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 1);
        let target = dir.path().join("shell.toml");
        save_entry(
            Some(&location),
            Target::File(&target),
            EntryKind::Shortcut,
            &location.original,
        )
        .unwrap();
        assert_eq!(
            read(&dir, "shell.toml"),
            "name = \"Shell\"\n\n[[shortcuts]]\nname = \"Close tab\"\nkeys = \"Ctrl + W\"\ncategory = \"Tabs\"\nos = \"windows\"\n"
        );
        let names: Vec<String> = environment(&dir, "Firefox")
            .shortcuts
            .iter()
            .map(|s| s.name.clone())
            .collect();
        assert_eq!(names, ["Open add-ons", "Reopen tab"]);
    }

    #[test]
    fn save_moves_entry_to_new_environment() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let location = location(&dir, "Firefox", EntryKind::Command, 0);
        save_entry(
            Some(&location),
            Target::NewEnvironment {
                dir: dir.path(),
                name: "Explorer",
            },
            EntryKind::Command,
            &location.original,
        )
        .unwrap();
        assert_eq!(environment(&dir, "Explorer").commands.len(), 1);
        assert!(environment(&dir, "Firefox").commands.is_empty());
    }

    #[test]
    fn save_does_not_move_entry_changed_on_disk() {
        let shell = "name = \"Shell\"\n";
        let dir = data_dir(&[("firefox.toml", FIREFOX), ("shell.toml", shell)]);
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 1);
        fs::write(
            dir.path().join("firefox.toml"),
            FIREFOX.replace("Close tab", "Close the tab"),
        )
        .unwrap();
        let target = dir.path().join("shell.toml");
        let error = save_entry(
            Some(&location),
            Target::File(&target),
            EntryKind::Shortcut,
            &location.original,
        )
        .unwrap_err();
        assert!(matches!(error, WriteError::ChangedOnDisk { .. }), "{error}");
        assert_eq!(read(&dir, "shell.toml"), shell);
    }

    #[test]
    fn save_new_entry_and_update_in_place() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let path = dir.path().join("firefox.toml");
        save_entry(
            None,
            Target::File(&path),
            EntryKind::Shortcut,
            &shortcut("Find", "Ctrl + F", None),
        )
        .unwrap();
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 3);
        assert_eq!(location.original.name, "Find");
        let mut values = location.original.clone();
        values.value = "F3".to_string();
        save_entry(
            Some(&location),
            Target::File(&path),
            EntryKind::Shortcut,
            &values,
        )
        .unwrap();
        assert_eq!(environment(&dir, "Firefox").shortcuts[3].keys, "F3");
        let error = save_entry(
            Some(&location),
            Target::File(&path),
            EntryKind::Command,
            &values,
        )
        .unwrap_err();
        assert!(matches!(error, WriteError::Invalid(_)), "{error}");
    }

    #[test]
    fn no_temporary_files_are_left_behind() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let path = dir.path().join("firefox.toml");
        insert_entry(&path, EntryKind::Shortcut, &shortcut("A", "A", None)).unwrap();
        let files: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, ["firefox.toml"]);
    }

    #[test]
    fn round_trip_through_loader() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let before = environment(&dir, "Firefox");
        let location = location(&dir, "Firefox", EntryKind::Shortcut, 0);
        let mut values = location.original.clone();
        values.keywords = vec!["extensions".to_string()];
        update_entry(&location, &values).unwrap();
        let after = environment(&dir, "Firefox");
        assert_eq!(after.shortcuts[0].keywords, ["extensions"]);
        assert_eq!(after.shortcuts[1..], before.shortcuts[1..]);
        assert_eq!(after.commands, before.commands);
        assert_eq!(after.detect, before.detect);
    }

    #[test]
    fn string_repr_matches_migration() {
        assert_eq!(string_repr("git status"), r#""git status""#);
        assert_eq!(string_repr("it's"), r#""it's""#);
        assert_eq!(
            string_repr(r#"git commit -m "Message""#),
            r#"'git commit -m "Message"'"#
        );
        assert_eq!(string_repr("a\nb"), "\"\"\"\na\nb\"\"\"");
    }
}
