use krakel_model::{AudioSource, Track};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Identity {
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoverImage {
    pub url: String,
    pub size: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualIdentity {
    pub cover: Vec<CoverImage>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParentEntity {
    pub entity: Option<Box<Entity>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Creator {
    pub entity: Option<Box<Entity>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EntityPlayback {
    pub duration_ms: u64,
    pub content_ratings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Decorations {
    pub identity: Identity,
    pub visual_identity: VisualIdentity,
    pub parent: Option<ParentEntity>,
    pub creators: Vec<Creator>,
    pub playback: Option<EntityPlayback>,
}

/// Common Soloist entity envelope for tracks, albums, artists, and contexts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entity {
    pub uri: String,
    pub entity_type: String,
    pub decorations: Decorations,
}

impl Entity {
    pub fn name(&self) -> &str {
        &self.decorations.identity.name
    }

    pub fn cover_url(&self) -> Option<String> {
        let covers = &self.decorations.visual_identity.cover;
        covers
            .iter()
            .find(|cover| cover.size.as_deref() == Some("large"))
            .or_else(|| covers.first())
            .map(|cover| cover.url.clone())
    }

    pub fn to_track(&self) -> Option<Track> {
        if self.uri.is_empty() && self.name().is_empty() {
            return None;
        }
        let title = if self.name().is_empty() {
            "Unknown Track".to_string()
        } else {
            self.name().to_string()
        };
        let artists: Vec<String> = self
            .decorations
            .creators
            .iter()
            .filter_map(|creator| creator.entity.as_ref())
            .map(|entity| entity.name().to_string())
            .filter(|name| !name.is_empty())
            .collect();
        let mut track = Track::new(self.uri.clone(), title, artists);
        if let Some(parent) = self
            .decorations
            .parent
            .as_ref()
            .and_then(|parent| parent.entity.as_ref())
        {
            if parent.entity_type == "album" || !parent.name().is_empty() {
                track.album = Some(parent.name().to_string());
                track.album_uri = (!parent.uri.is_empty()).then(|| parent.uri.clone());
            }
        }
        if let Some(playback) = &self.decorations.playback {
            track.duration_ms = playback.duration_ms;
            track.is_explicit = playback
                .content_ratings
                .iter()
                .any(|rating| rating == "explicit");
        }
        track.cover_url = self.cover_url();
        track.source = AudioSource::Spotify;
        Some(track)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_conversion_extracts_metadata() {
        let entity = Entity {
            uri: "spotify:track:1".into(),
            entity_type: "track".into(),
            decorations: Decorations {
                identity: Identity {
                    name: "Song".into(),
                },
                visual_identity: VisualIdentity {
                    cover: vec![CoverImage {
                        url: "https://img".into(),
                        size: Some("large".into()),
                    }],
                },
                parent: Some(ParentEntity {
                    entity: Some(Box::new(Entity {
                        uri: "spotify:album:1".into(),
                        entity_type: "album".into(),
                        decorations: Decorations {
                            identity: Identity {
                                name: "Album".into(),
                            },
                            ..Decorations::default()
                        },
                    })),
                }),
                creators: vec![Creator {
                    entity: Some(Box::new(Entity {
                        uri: "spotify:artist:1".into(),
                        entity_type: "artist".into(),
                        decorations: Decorations {
                            identity: Identity {
                                name: "Artist".into(),
                            },
                            ..Decorations::default()
                        },
                    })),
                }],
                playback: Some(EntityPlayback {
                    duration_ms: 2_000,
                    content_ratings: vec!["explicit".into()],
                }),
            },
        };
        let track = entity.to_track().unwrap();
        assert_eq!(track.title, "Song");
        assert_eq!(track.artist_line(), "Artist");
        assert_eq!(track.album.as_deref(), Some("Album"));
        assert_eq!(track.cover_url.as_deref(), Some("https://img"));
        assert_eq!(track.duration_ms, 2_000);
        assert!(track.is_explicit);
    }

    #[test]
    fn empty_entity_has_no_track() {
        assert!(Entity::default().to_track().is_none());
    }

    #[test]
    fn cover_prefers_large_image() {
        let entity = Entity {
            decorations: Decorations {
                visual_identity: VisualIdentity {
                    cover: vec![
                        CoverImage {
                            url: "small".into(),
                            size: Some("small".into()),
                        },
                        CoverImage {
                            url: "large".into(),
                            size: Some("large".into()),
                        },
                    ],
                },
                ..Decorations::default()
            },
            ..Entity::default()
        };
        assert_eq!(entity.cover_url().as_deref(), Some("large"));
    }
}
