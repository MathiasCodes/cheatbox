//! Data model, loading and naming of data files and key notation.

pub mod files;
pub mod keys;
pub mod load;
pub mod model;

pub use files::file_name_for_environment;
pub use keys::{normalise_keys, Combination, KeyError, KeySpec, Modifier, Sequence};
pub use load::{load_dir, DataDirError, LoadError, LoadResult};
pub use model::{Command, Detect, Environment, Os, Shortcut};
