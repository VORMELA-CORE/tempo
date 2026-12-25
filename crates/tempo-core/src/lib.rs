//! Tempo's platform-independent logic: tracking, storage, timeline and export.

mod away;
pub mod export;
pub mod monitor;
pub mod store;
pub mod team;
pub mod timeline;
pub mod tracker;
mod undo;

pub use away::{Answer, Away};
pub use monitor::{Screenshot, Second, Shooter, Slot};
pub use store::{Entry, Exclusion, Observation, Project, Rule, Settings, Store};
pub use timeline::{timeline, Segment, Summary, Timeline};
pub use undo::Undo;
pub use tracker::{Activity, Sample, Tracker};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(std::io::Error),
    Invalid(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Db(e) => write!(f, "database error: {e}"),
            Error::Io(e) => write!(f, "file error: {e}"),
            Error::Invalid(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
