//! IntroDB skip markers: intro, recap and credits ranges for movies and episodes.
//! Data under the ODbL: "Contains data from IntroDB (introdb.app), available under the ODbL."

use serde::Deserialize;

use crate::http::Http;
use crate::ProtocolError;

pub const INTRODB_BASE: &str = "https://api.introdb.app";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Intro,
    Recap,
    Credits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub start_ms: i64,
    /// `None` runs to the end of the file.
    pub end_ms: Option<i64>,
}

#[derive(Default, Deserialize)]
struct RawTime {
    start_ms: Option<i64>,
    end_ms: Option<i64>,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
}

impl RawTime {
    fn times(&self) -> Option<(i64, i64)> {
        let start = self
            .start_ms
            .or_else(|| self.start_sec.map(|v| (v * 1000.0).round() as i64))?;
        let end = self
            .end_ms
            .or_else(|| self.end_sec.map(|v| (v * 1000.0).round() as i64))?;
        Some((start, end))
    }
}

#[derive(Default, Deserialize)]
struct Segments {
    #[serde(default)]
    intro: Option<RawTime>,
    #[serde(default)]
    recap: Option<RawTime>,
    #[serde(default)]
    outro: Option<RawTime>,
    #[serde(default)]
    post_credits: Option<RawTime>,
}

/// Fetch and map IntroDB markers. Invalid ids, network failures and bad answers all mean "no
/// segments" for the caller.
pub fn fetch_segments(
    http: &dyn Http,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
    is_movie: bool,
) -> Result<Vec<Segment>, ProtocolError> {
    let id = imdb_id.trim().split(':').next().unwrap_or("");
    let digits = id.strip_prefix("tt").unwrap_or("");
    if !id.starts_with("tt")
        || !(digits.len() == 7 || digits.len() == 8)
        || !digits.chars().all(|c| c.is_ascii_digit())
    {
        return Ok(Vec::new());
    }
    let url = if is_movie {
        format!("{INTRODB_BASE}/segments?imdb_id={id}&is_movie=true")
    } else {
        let (Some(season), Some(episode)) = (season, episode) else {
            return Ok(Vec::new());
        };
        if season == 0 || episode == 0 {
            return Ok(Vec::new());
        }
        format!("{INTRODB_BASE}/segments?imdb_id={id}&season={season}&episode={episode}")
    };
    let body = http.get(&url)?;
    let parsed: Segments =
        serde_json::from_str(&body).map_err(|error| ProtocolError::Parse(error.to_string()))?;
    Ok(map_segments(&parsed))
}

fn map_segments(data: &Segments) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut push = |kind: SegmentKind, time: Option<&RawTime>, is_episode_skip: bool| {
        let Some((start, end)) = time.and_then(RawTime::times) else {
            return;
        };
        if start < 0 || end < start {
            return;
        }
        if is_episode_skip {
            let length = end - start;
            if !(10_000..=300_000).contains(&length) {
                return;
            }
        }
        out.push(Segment {
            kind,
            start_ms: start,
            end_ms: Some(end),
        });
    };
    push(SegmentKind::Intro, data.intro.as_ref(), true);
    push(SegmentKind::Recap, data.recap.as_ref(), true);
    if let Some((start, mut end)) = data.outro.as_ref().and_then(RawTime::times) {
        if let Some((post_start, _)) = data.post_credits.as_ref().and_then(RawTime::times) {
            if post_start > start && post_start < end {
                end = post_start;
            }
        }
        if start >= 0 && end >= start {
            out.push(Segment {
                kind: SegmentKind::Credits,
                start_ms: start,
                end_ms: Some(end),
            });
        }
    }
    out.sort_by_key(|segment| segment.start_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Canned;

    const EPISODE: &str = r#"{
        "imdb_id":"tt0903747","media_type":"tv","is_movie":false,"season":1,"episode":2,
        "intro":{"start_ms":314500,"end_ms":331000,"confidence":1},
        "recap":null,
        "outro":{"start_ms":2843000,"end_ms":2901000},
        "post_credits":null
    }"#;

    #[test]
    fn maps_intro_and_credits() {
        let http = Canned::new(&[(
            "https://api.introdb.app/segments?imdb_id=tt0903747&season=1&episode=2",
            EPISODE,
        )]);
        let out = fetch_segments(&http, "tt0903747", Some(1), Some(2), false).expect("segments");
        assert_eq!(
            out,
            vec![
                Segment {
                    kind: SegmentKind::Intro,
                    start_ms: 314_500,
                    end_ms: Some(331_000)
                },
                Segment {
                    kind: SegmentKind::Credits,
                    start_ms: 2_843_000,
                    end_ms: Some(2_901_000)
                }
            ]
        );
    }

    #[test]
    fn post_credits_truncates_credits_and_short_intros_are_dropped() {
        let body = r#"{
            "intro":{"start_ms":1000,"end_ms":5000},
            "outro":{"start_ms":2400000,"end_ms":2600000},
            "post_credits":{"start_ms":2500000,"end_ms":2520000}
        }"#;
        let http = Canned::new(&[(
            "https://api.introdb.app/segments?imdb_id=tt1234567&season=1&episode=1",
            body,
        )]);
        let out = fetch_segments(&http, "tt1234567", Some(1), Some(1), false).expect("segments");
        assert_eq!(
            out,
            vec![Segment {
                kind: SegmentKind::Credits,
                start_ms: 2_400_000,
                end_ms: Some(2_500_000)
            }]
        );
    }

    #[test]
    fn rejects_invalid_ids_and_movies_need_no_season() {
        let http = Canned::new(&[(
            "https://api.introdb.app/segments?imdb_id=tt1234567&is_movie=true",
            "{}",
        )]);
        assert!(fetch_segments(&http, "bad", Some(1), Some(1), false)
            .expect("empty")
            .is_empty());
        assert!(fetch_segments(&http, "tt1234567", None, None, false)
            .expect("empty")
            .is_empty());
        assert!(fetch_segments(&http, "tt1234567", None, None, true)
            .expect("movie")
            .is_empty());
    }
}
