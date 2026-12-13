//! Reader for Clickteam Fusion 2.5 standalone executables.
//!
//! The format knowledge here is written from public documentation of the
//! runtime file layout (chunk ids, cipher, event encoding). It is validated
//! against Five Nights at Candy's 3 v1.0.3 (Fusion build 287): every frame,
//! object and event must end exactly on its declared size, and every
//! encrypted chunk must inflate to its declared length.

pub mod assets;
pub mod bc;
pub mod crypto;
pub mod image;
pub mod parse;
pub mod png;
pub mod reader;
pub mod soundbank;

pub use parse::{decompile, DecompileOptions, DecompileReport, GameBuilder};

mod error {
    #[derive(Debug)]
    pub struct Error(pub String);

    impl core::fmt::Display for Error {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            self.0.fmt(f)
        }
    }

    impl std::error::Error for Error {}

    impl From<&str> for Error {
        fn from(value: &str) -> Self {
            Error(value.to_string())
        }
    }

    impl From<std::io::Error> for Error {
        fn from(value: std::io::Error) -> Self {
            Error(value.to_string())
        }
    }

    impl From<String> for Error {
        fn from(value: String) -> Self {
            Error(value)
        }
    }

    pub type Result<T> = core::result::Result<T, Error>;
}

pub use error::{Error, Result};
