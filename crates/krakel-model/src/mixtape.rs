use serde::{Deserialize, Serialize};

/// A single entry in a Krakel mixtape: either a Spotify URI or a local index id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MixtapeItem {
    SpotifyUri(String),
    LocalTrackId(String),
}

/// Ordered collection of Spotify and local tracks saved as a mixtape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mixtape {
    pub id: String,
    pub name: String,
    pub items: Vec<MixtapeItem>,
}

impl Mixtape {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            items: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn push(&mut self, item: MixtapeItem) {
        self.items.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixtape_tracks_items_and_len() {
        let mut mixtape = Mixtape::new("mix-1", "Late Night");
        assert!(mixtape.is_empty());
        mixtape.push(MixtapeItem::SpotifyUri("spotify:track:1".into()));
        mixtape.push(MixtapeItem::LocalTrackId("42".into()));
        assert_eq!(mixtape.len(), 2);
        assert!(!mixtape.is_empty());
    }

    #[test]
    fn mixtape_item_roundtrips_as_tagged_json() {
        let item = MixtapeItem::LocalTrackId("42".into());
        let json = serde_json::to_string(&item).unwrap();
        assert_eq!(json, r#"{"local_track_id":"42"}"#);
        let back: MixtapeItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back, item);
    }

    #[test]
    fn mixtape_deserializes_partial_json() {
        let mixtape: Mixtape = serde_json::from_str(r#"{"id":"m1","name":"Mix"}"#).unwrap();
        assert_eq!(mixtape.id, "m1");
        assert!(mixtape.items.is_empty());
    }
}
