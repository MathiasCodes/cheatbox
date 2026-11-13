//! Data model, loading and naming of data files, key notation and configuration.
//! Free of GUI dependencies.

pub mod config;
pub mod files;
pub mod keys;
pub mod load;
pub mod model;

pub use config::Config;
pub use files::file_name_for_environment;
pub use keys::{Combination, KeyError, KeySpec, Modifier, Sequence, normalise_keys};
pub use load::{DataDirError, LoadError, LoadResult, load_dir};
pub use model::{Command, Detect, Environment, Os, Shortcut};
