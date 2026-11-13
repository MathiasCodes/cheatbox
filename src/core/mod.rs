//! Data model, loading of data files and key notation.

pub mod keys;
pub mod load;
pub mod model;

pub use keys::{normalise_keys, Combination, KeyError, KeySpec, Modifier, Sequence};
pub use load::{load_dir, DataDirError, LoadError, LoadResult};
pub use model::{Command, Detect, Environment, Os, Shortcut};
