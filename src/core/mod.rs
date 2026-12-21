//! Data model, loading, writing and naming of data files, key notation, search and
//! configuration.
//! Free of GUI dependencies.

pub mod config;
pub mod files;
pub mod keys;
pub mod load;
pub mod model;
pub mod search;
pub mod write;

pub use config::Config;
pub use files::file_name_for_environment;
pub use keys::{Combination, KeyError, KeySpec, Modifier, Sequence, canonical_key, normalise_keys};
pub use load::{DataDirError, LoadError, LoadResult, load_dir};
pub use model::{Command, Detect, Environment, Foreground, Os, Shortcut, context_of};
pub use search::{Field, Query, Searcher, command_fields, rank, shortcut_fields};
pub use write::{
    EntryKind, EntryLocation, EntryValues, EnvironmentLocation, EnvironmentValues, Target,
    WriteError, create_environment, create_environment_from_settings, delete_entry,
    delete_environment, insert_entry, save_entry, update_entry, update_environment,
};
