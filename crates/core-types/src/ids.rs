use std::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;

macro_rules! define_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Type)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            /// Creates a new strongly-typed identifier.
            #[must_use]
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            /// Returns the underlying string slice.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

define_id!(SourceId, "Stable identifier of a music library provider (local or remote).");
define_id!(TrackId, "Stable internal identifier of a track, decoupled from filesystem paths.");
define_id!(AlbumId, "Stable internal identifier of an album.");
define_id!(ArtistId, "Stable internal identifier of an artist.");
define_id!(PlaylistId, "Stable internal identifier of a playlist.");
