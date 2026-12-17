#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::time::Duration;

use krakel_local_index::{LibraryStore, LocalTrack};
use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};
use tokio::time::{sleep, Instant};

#[derive(Debug, Clone)]
pub struct TagSpec {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub artwork: bool,
    pub seed: u8,
}

impl TagSpec {
    pub fn new(title: &str, artist: &str) -> Self {
        Self {
            title: title.to_string(),
            artist: artist.to_string(),
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            year: None,
            artwork: false,
            seed: 0,
        }
    }

    pub fn album(mut self, album: &str) -> Self {
        self.album = Some(album.to_string());
        self
    }

    pub fn album_artist(mut self, album_artist: &str) -> Self {
        self.album_artist = Some(album_artist.to_string());
        self
    }

    pub fn track(mut self, track: u32) -> Self {
        self.track_no = Some(track);
        self
    }

    pub fn disc(mut self, disc: u32) -> Self {
        self.disc_no = Some(disc);
        self
    }

    pub fn year(mut self, year: u32) -> Self {
        self.year = Some(year);
        self
    }

    pub fn artwork(mut self) -> Self {
        self.artwork = true;
        self
    }

    pub fn seed(mut self, seed: u8) -> Self {
        self.seed = seed;
        self
    }
}

/// Write a minimal one-second PCM WAV file and attach an ID3v2 tag via lofty.
pub fn write_tagged_wav(path: &Path, spec: &TagSpec) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }

    let sample_rate = 8_000u32;
    let channels = 1u16;
    let bits = 16u16;
    let samples = sample_rate; // 1 second
    let block_align = channels * (bits / 8);
    let data_len = samples * u32::from(block_align);

    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * u32::from(block_align)).to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..data_len {
        buf.push(spec.seed.wrapping_add((i % 251) as u8));
    }
    fs::write(path, &buf).unwrap();

    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title(spec.title.clone());
    tag.set_artist(spec.artist.clone());
    if let Some(album) = &spec.album {
        tag.set_album(album.clone());
    }
    if let Some(album_artist) = &spec.album_artist {
        tag.insert_text(ItemKey::AlbumArtist, album_artist.clone());
    }
    if let Some(track) = spec.track_no {
        tag.set_track(track);
    }
    if let Some(disc) = spec.disc_no {
        tag.set_disk(disc);
    }
    if let Some(year) = spec.year {
        tag.set_year(year);
    }
    if spec.artwork {
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(MimeType::Png),
            Some("cover".to_string()),
            vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
        ));
    }
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

pub fn local_track(id: &str, rel_path: &str, title: &str, artist: &str) -> LocalTrack {
    LocalTrack {
        id: id.to_string(),
        rel_path: rel_path.to_string(),
        title: title.to_string(),
        artists: vec![artist.to_string()],
        content_sha256: format!("sha-{id}"),
        indexed_at: "2026-12-17T00:00:00Z".to_string(),
        ..Default::default()
    }
}

pub async fn wait_for_tracks(
    store: &LibraryStore,
    predicate: impl Fn(&[LocalTrack]) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Ok(tracks) = store.list_local_tracks().await {
            if predicate(&tracks) {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(50)).await;
    }
}
