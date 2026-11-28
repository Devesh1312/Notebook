//! Strongly-typed identifiers. A `PageId` can never be passed where a
//! `SectionId` is expected — the compiler enforces it.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Time-ordered (UUIDv7) id. Generation lives here because it is
            /// pure from the caller's perspective; tests may use `from_uuid`.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            #[must_use]
            pub const fn from_uuid(id: Uuid) -> Self {
                Self(id)
            }

            #[must_use]
            pub const fn as_uuid(&self) -> &Uuid {
                &self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(s).map(Self)
            }
        }
    };
}

id_type!(NotebookId);
id_type!(SectionId);
id_type!(PageId);
id_type!(ContainerId);
id_type!(SectionGroupId);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom_id_roundtrip_through_string() {
        let id = PageId::new();
        let parsed: PageId = id.to_string().parse().unwrap();
        assert_eq!(id, parsed);
    }

    #[test]
    fn dom_id_rejects_garbage() {
        assert!("not-a-uuid".parse::<SectionId>().is_err());
    }

    #[test]
    fn dom_ids_are_time_ordered() {
        let a = PageId::new();
        let b = PageId::new();
        assert!(a < b);
    }
}
