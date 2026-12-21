//! Images from NASA's Image and Video Library. The library's search records
//! carry no license field, so every item is judged on what they do say: a
//! known NASA center, a creator that is NASA itself, and no text or keyword
//! that points at a logo, an insignia or somebody else's material. Anything
//! else is left out, and what passes is still labeled with NASA's media
//! guidelines rather than as public domain. Videos pass the same check and
//! are offered as stock footage, smallest MP4 first; the records carry no
//! duration, so a clip too long for stock is dropped when it is downloaded.

use std::sync::LazyLock;
use std::time::Duration;

use clipcut_core::{Candidate, VisualKind};
use regex::Regex;
use serde_json::Value;

use crate::Sources;
use crate::util::{
    REQUEST_TIMEOUT, content_words, endpoint, http_url, json_response, mock_base, read_fresh,
    similarity, slug,
};

const SEARCH: &str = "https://images-api.nasa.gov/search";
const ASSETS: &str = "https://images-assets.nasa.gov";
const ASSET_HOST: &str = "images-assets.nasa.gov";
const DETAILS: &str = "https://images.nasa.gov/details/";
/// NASA's media use guidance; the page ClipCut points at for every item.
pub(crate) const GUIDELINES: &str = "https://www.nasa.gov/nasa-brand-center/images-and-media/";
const CACHE_MAX_AGE: Duration = Duration::from_secs(24 * 3600);
/// Originals larger than this are skipped; a sized derivative is used.
const MAX_ORIGINAL_SIDE: u32 = 6000;
const PAGE_SIZE: &str = "24";

/// NASA field centers, as the search records spell them.
const CENTERS: &[&str] = &[
    "HQ", "JSC", "KSC", "GSFC", "JPL", "MSFC", "ARC", "AFRC", "DFRC", "LARC", "GRC", "SSC", "WFF",
    "MAF",
];

/// Words that make a query about space, science or aviation. The library is
/// only asked for these, so "rocket launch of the new phone" never pulls a
/// NASA photo into an unrelated video. Every result must still be about the
/// query (see `rank`), which is what keeps a "mars bar" off Mars.
const SPACE_WORDS: &[&str] = &[
    "nasa",
    "space",
    "mars",
    "moon",
    "lunar",
    "rocket",
    "saturn",
    "jupiter",
    "earth",
    "galaxy",
    "galactic",
    "milky",
    "sun",
    "solar",
    "astronaut",
    "astronauts",
    "telescope",
    "nebula",
    "orbit",
    "orbital",
    "shuttle",
    "apollo",
    "artemis",
    "planet",
    "planets",
    "comet",
    "asteroid",
    "universe",
    "cosmos",
    "cosmic",
    "satellite",
    "iss",
    "spacecraft",
    "venus",
    "mercury",
    "neptune",
    "uranus",
    "pluto",
    "spacex",
    "esa",
    "rover",
    "meteor",
    "titan",
    "europa",
    "orion",
    "webb",
    "hubble",
    "eclipse",
    "aurora",
    "interstellar",
    "spaceflight",
];

static THIRD_PARTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)copyright|©|\(c\)\s|all rights reserved|courtesy|licen[sc]ed|permission|third[- ]party|getty|reuters|associated press|spacex|\besa\b|european space|canadian space|\bcsa\b|\bjaxa\b|\bcnsa\b|\bisro\b|university|institute|foundation|\bllc\b|\binc\b|\bcorp\b",
    )
    .unwrap()
});

static MARKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(logos?|insignia|insignias|emblems?|patches|patch|badges?|meatball|worm)\b")
        .unwrap()
});
static NOT_A_CREATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(n/?a|none|unknown|not applicable|-)?\s*$").unwrap());

/// One search record.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Item {
    pub nasa_id: String,
    pub title: String,
    pub description: String,
    pub date_created: String,
    pub center: String,
    /// `photographer` or `secondary_creator`: who made it, when the record
    /// says.
    pub creator: String,
    pub keywords: Vec<String>,
    /// Derivatives the record gives dimensions for.
    pub links: Vec<(String, u32, u32)>,
    /// A video record rather than a photo. Missing in caches from before
    /// videos were offered, so it defaults to false.
    #[serde(default)]
    pub is_video: bool,
}

impl Item {
    /// Where the library keeps this item's files, under its own host.
    fn folder(&self) -> &'static str {
        if self.is_video { "video" } else { "image" }
    }
}

impl Item {
    fn searchable(&self) -> String {
        format!("{} {}", self.title, self.keywords.join(" "))
    }

    fn all_text(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.title,
            self.description,
            self.creator,
            self.center,
            self.keywords.join(" ")
        )
    }
}

fn clean(s: &str, max: usize) -> String {
    let mut out: String = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    if out.len() > max {
        let mut end = max;
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
    }
    out
}

/// Images and videos with an ID, a title and sized derivatives. `videos`
/// picks which kind: photos are offered as stills, footage as stock.
pub(crate) fn parse_search(v: &Value, limit: usize, videos: bool) -> Vec<Item> {
    let media_type = if videos { "video" } else { "image" };
    v["collection"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let d = &i["data"][0];
            if d["media_type"].as_str() != Some(media_type) {
                return None;
            }
            let id = d["nasa_id"].as_str()?.trim();
            // The ID becomes part of a request path, so nothing exotic.
            if id.is_empty()
                || id.len() > 200
                || id.starts_with('.')
                || id.contains(['/', '\\', '?', '#', '%'])
                || id.contains("..")
                || id.chars().any(char::is_control)
            {
                return None;
            }
            let title = clean(d["title"].as_str().unwrap_or_default(), 300);
            if title.is_empty() {
                return None;
            }
            let links = i["links"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|l| l["render"].as_str() == Some("image"))
                .filter_map(|l| {
                    let href = l["href"].as_str()?;
                    let w = l["width"].as_u64()?.try_into().ok()?;
                    let h = l["height"].as_u64()?.try_into().ok()?;
                    Some((href.to_string(), w, h))
                })
                .collect();
            Some(Item {
                nasa_id: id.to_string(),
                title,
                description: clean(d["description"].as_str().unwrap_or_default(), 2000),
                date_created: clean(d["date_created"].as_str().unwrap_or_default(), 40),
                center: clean(d["center"].as_str().unwrap_or_default(), 20),
                creator: clean(
                    d["photographer"]
                        .as_str()
                        .or_else(|| d["secondary_creator"].as_str())
                        .unwrap_or_default(),
                    200,
                ),
                keywords: d["keywords"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|k| k.as_str())
                    .map(|k| clean(k, 60))
                    .filter(|k| !k.is_empty())
                    .take(40)
                    .collect(),
                links,
                is_video: videos,
            })
        })
        .take(limit * 4)
        .collect()
}

/// Whether the query is about space, science or aviation at all.
pub(crate) fn space_query(query: &str) -> bool {
    let words = content_words(query);
    words.iter().any(|w| SPACE_WORDS.contains(&w.as_str()))
        || (words.contains(&"black".to_string()) && words.contains(&"hole".to_string()))
}

/// Keep and rank the results that are about the query: at least one query
/// word in the title or keywords, best match first.
pub(crate) fn rank(query: &str, items: Vec<Item>, limit: usize) -> Vec<Item> {
    let q = content_words(query);
    let mut scored: Vec<(f32, Item)> = items
        .into_iter()
        .filter_map(|it| {
            let hay = content_words(&it.searchable());
            if q.iter().all(|w| !hay.contains(w)) {
                return None;
            }
            Some((similarity(query, &it.searchable()), it))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.nasa_id.cmp(&b.1.nasa_id))
    });
    scored.into_iter().take(limit).map(|(_, it)| it).collect()
}

/// What the record shows about who owns an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Rights {
    /// NASA says it made the item at one of its centers.
    Nasa,
    /// Left out, with the reason for the log.
    Rejected(&'static str),
}

/// NASA hosting is not proof. An item is offered only when its record names a
/// NASA center, its creator is NASA or unstated, and no text, creator or
/// keyword hints at a third party, a license or an emblem.
pub(crate) fn rights(it: &Item) -> Rights {
    let center = it.center.trim();
    if center.is_empty() || !CENTERS.iter().any(|c| c.eq_ignore_ascii_case(center)) {
        return Rights::Rejected("not from a known NASA center");
    }
    if THIRD_PARTY.is_match(&it.all_text()) {
        return Rights::Rejected("record mentions another party or a license");
    }
    if MARKS.is_match(&it.searchable()) {
        return Rights::Rejected("logo, insignia or patch");
    }
    let creator = it.creator.trim();
    if !NOT_A_CREATOR.is_match(creator) && !creator.to_lowercase().contains("nasa") {
        return Rights::Rejected("creator is not NASA");
    }
    Rights::Nasa
}

/// Where a sized derivative ranks: larger is better, but never a raw
/// original over `MAX_ORIGINAL_SIDE`.
fn size_score(name: &str, dims: Option<(u32, u32)>) -> Option<u8> {
    let (_, sized) = name.rsplit_once('~')?;
    let sized = sized.rsplit_once('.').map_or(sized, |(s, _)| s);
    let within = |cap: u32| dims.is_none_or(|(w, h)| w.max(h) <= cap);
    Some(
        match sized
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .trim_end_matches('_')
        {
            "large" if within(MAX_ORIGINAL_SIDE) => 4,
            "medium" => 3,
            "orig" | "" => {
                // Only an original: fine when it is not enormous.
                if !within(MAX_ORIGINAL_SIDE) {
                    return None;
                }
                2
            }
            "small" => 1,
            "thumb" => 0,
            _ => return None,
        },
    )
}

/// Where a video file ranks: the smallest one first, since a beat shows only
/// a second or two of it and the download is capped at 40 MB.
fn video_size_score(name: &str) -> Option<u8> {
    let (_, sized) = name.rsplit_once('~')?;
    let sized = sized.rsplit_once('.').map_or(sized, |(s, _)| s);
    Some(match sized {
        "mobile" => 0,
        "small" => 1,
        "medium" => 2,
        "preview" => 3,
        "large" => 4,
        "orig" => 5,
        _ => return None,
    })
}

/// A URL from a manifest that is served from NASA's own host under
/// `/<folder>/<nasa_id>/`, over HTTPS (the manifest lists `http://`), or
/// from the mock base when offline. Anything else is left alone, so a
/// download never leaves NASA (or the mock) for a file the record names.
fn asset_on_nasa(raw: &str, folder: &str, nasa_id: &str) -> Option<String> {
    if let Some(base) = mock_base()
        && raw.starts_with(&format!("{base}/"))
        && http_url(raw)
    {
        return Some(raw.to_string());
    }
    let rest = raw
        .strip_prefix(&format!("http://{ASSET_HOST}/"))
        .or_else(|| raw.strip_prefix(&format!("https://{ASSET_HOST}/")))?;
    let url = format!("https://{ASSET_HOST}/{rest}");
    let u = url::Url::parse(&url).ok()?;
    let (dir, name) = u.path().rsplit_once('/')?;
    (dir == format!("/{folder}/{nasa_id}") && !name.starts_with('.')).then_some(url)
}

/// The MP4 to download from a video manifest: the smallest one, never a
/// caption track, a metadata file or a file from another host or folder.
pub(crate) fn pick_video_asset(manifest: &Value, nasa_id: &str) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for raw in manifest.as_array()?.iter().filter_map(|u| u.as_str()) {
        let Some(url) = asset_on_nasa(raw, "video", nasa_id) else {
            continue;
        };
        let lower = url.rsplit('/').next().unwrap_or("").to_lowercase();
        if !lower.ends_with(".mp4") || lower.contains("metadata") {
            continue;
        }
        if let Some(score) = video_size_score(&lower)
            && best.as_ref().is_none_or(|(s, _)| score < *s)
        {
            best = Some((score, url));
        }
    }
    best.map(|(_, u)| u)
}

/// The derivative to download from an image manifest: the largest sized JPEG
/// or PNG under `MAX_ORIGINAL_SIDE`, never a caption track, a metadata file
/// or a file from another host or folder.
pub(crate) fn pick_asset(
    manifest: &Value,
    nasa_id: &str,
    links: &[(String, u32, u32)],
) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for raw in manifest.as_array()?.iter().filter_map(|u| u.as_str()) {
        let Some(url) = asset_on_nasa(raw, "image", nasa_id) else {
            continue;
        };
        let name = url.rsplit('/').next().unwrap_or("");
        let lower = name.to_lowercase();
        if !(lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png"))
            || lower.contains("metadata")
        {
            continue;
        }
        let dims = links
            .iter()
            .find(|(href, _, _)| href.rsplit('/').next() == Some(name))
            .map(|(_, w, h)| (*w, *h));
        if let Some(score) = size_score(name, dims)
            && best.as_ref().is_none_or(|(s, _)| score > *s)
        {
            best = Some((score, url));
        }
    }
    best.map(|(_, u)| u)
}

fn dimensions(links: &[(String, u32, u32)], url: &str) -> (Option<u32>, Option<u32>) {
    let name = url.rsplit('/').next().unwrap_or("");
    links
        .iter()
        .find(|(href, _, _)| href.rsplit('/').next() == Some(name))
        .map(|(_, w, h)| (Some(*w), Some(*h)))
        .unwrap_or((None, None))
}

/// Turn an accepted item into a candidate: a photo as an image, footage as
/// stock. The download itself must stay on NASA (or, offline, on the mock
/// base), in the item's own folder.
pub(crate) fn candidate(it: &Item, media_url: String) -> Option<Candidate> {
    if rights(it) != Rights::Nasa {
        return None;
    }
    let details = format!("{DETAILS}{}", it.nasa_id.replace(' ', "%20"));
    if !http_url(&details) || !http_url(&media_url) {
        return None;
    }
    let encoded = it.nasa_id.replace(' ', "%20");
    let on_nasa = asset_on_nasa(&media_url, it.folder(), &encoded).is_some();
    let on_mock = mock_base().is_some_and(|b| media_url.starts_with(&format!("{b}/")));
    if !on_nasa && !on_mock {
        return None;
    }
    let (width, height) = dimensions(&it.links, &media_url);
    let mut c = Candidate {
        kind: if it.is_video {
            VisualKind::Stock
        } else {
            VisualKind::Image
        },
        provider: "nasa".into(),
        title: format!("{} (NASA Image and Video Library)", it.title),
        page_url: details,
        media_url: Some(media_url),
        thumbnail_url: it
            .links
            .iter()
            .find(|(href, _, _)| href.contains("~thumb."))
            .map(|(h, _, _)| h.replace("http://", "https://")),
        duration_s: None,
        width,
        height,
        start_s: None,
        extra: serde_json::json!({
            "nasa_id": it.nasa_id,
            "center": it.center,
            "date_created": it.date_created,
            "creator": it.creator,
            "description": it.description,
            "license": "NASA media: not copyrighted where NASA produced it; NASA media use guidelines apply",
            "license_url": GUIDELINES,
            "cleared": false,
            "media_type": if it.is_video { "video" } else { "image" },
        }),
    };
    c.extra["rights_note"] = serde_json::json!(
        "Chosen because the record names a NASA center and a NASA or unstated creator. NASA's media use guidelines apply: no implied endorsement, no logos or insignias, and third-party or identifiable-person rules may still apply."
    );
    Some(c)
}

/// The path of an item's `collection.json`: photos live under `/image`,
/// videos under `/video`.
fn asset_folder(it: &Item) -> String {
    format!("{}/{}", it.folder(), it.nasa_id.replace(' ', "%20"))
}

fn cache_path(paths: &clipcut_core::Paths, query: &str, videos: bool) -> std::path::PathBuf {
    paths.cache().join("nasa").join(format!(
        "{}{}.json",
        slug(query),
        if videos { ".video" } else { "" }
    ))
}

impl Sources {
    async fn nasa_json(&self, url: &str) -> Option<Value> {
        let r = self
            .http
            .get(endpoint("nasa", url))
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await;
        match r {
            Ok(r) => match json_response("nasa", r).await {
                Ok(v) => Some(v),
                Err(e) => {
                    tracing::debug!("nasa: {e:#}");
                    None
                }
            },
            Err(e) => {
                tracing::debug!("nasa: {e:#}");
                None
            }
        }
    }

    /// `GET /search` for images or videos. The query goes through `.query()`
    /// because the offline mock's endpoint helper keeps only the path.
    async fn nasa_search(&self, query: &str, videos: bool) -> Option<Value> {
        let r = self
            .http
            .get(endpoint("nasa", SEARCH))
            .query(&[
                ("q", query),
                ("media_type", if videos { "video" } else { "image" }),
                ("page_size", PAGE_SIZE),
            ])
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await;
        match r {
            Ok(r) => match json_response("nasa", r).await {
                Ok(v) => Some(v),
                Err(e) => {
                    tracing::debug!("nasa: {e:#}");
                    None
                }
            },
            Err(e) => {
                tracing::debug!("nasa: {e:#}");
                None
            }
        }
    }

    /// Images from NASA's library for a space, science or aviation query, as
    /// up to `limit` candidates. Any other query, an outage or a run of
    /// rejected records gives an empty list, and the other image sources
    /// carry the beat.
    pub(crate) async fn nasa_images(
        &self,
        query: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<Candidate>> {
        self.nasa(query, limit, false).await
    }

    /// Footage from NASA's library for a space, science or aviation query, as
    /// up to `limit` stock candidates under the same rights check as the
    /// photos. A clip longer than stock allows is dropped when it is
    /// downloaded, like any other stock video.
    pub(crate) async fn nasa_videos(
        &self,
        query: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<Candidate>> {
        self.nasa(query, limit, true).await
    }

    async fn nasa(
        &self,
        query: &str,
        limit: usize,
        videos: bool,
    ) -> anyhow::Result<Vec<Candidate>> {
        let query = query.trim();
        if limit == 0 || query.is_empty() || query.len() > 300 || !space_query(query) {
            return Ok(Vec::new());
        }
        let cache = cache_path(&self.paths, query, videos);
        let items = match read_fresh(&cache, CACHE_MAX_AGE)
            .and_then(|t| serde_json::from_str::<Vec<Item>>(&t).ok())
        {
            Some(items) => items,
            None => {
                let v = self.nasa_search(query, videos).await;
                let items = rank(
                    query,
                    v.as_ref()
                        .map(|v| parse_search(v, limit, videos))
                        .unwrap_or_default(),
                    limit,
                );
                // Only a real, useful answer is cached; a failure, a rejected
                // run or a manifest that would not load is retried on the
                // next beat.
                if v.is_some()
                    && !items.is_empty()
                    && let Ok(bytes) = serde_json::to_vec(&items)
                    && let Err(e) = clipcut_core::model::write_atomic(&cache, &bytes)
                {
                    tracing::debug!("nasa search cache: {e:#}");
                }
                items
            }
        };
        let mut out = Vec::new();
        for it in items {
            if let Rights::Rejected(why) = rights(&it) {
                tracing::debug!(nasa_id = %it.nasa_id, "nasa item skipped: {why}");
                continue;
            }
            let manifest = self
                .nasa_json(&format!("{ASSETS}/{}/collection.json", asset_folder(&it)))
                .await;
            let url = manifest.as_ref().and_then(|m| {
                if it.is_video {
                    pick_video_asset(m, &it.nasa_id)
                } else {
                    pick_asset(m, &it.nasa_id, &it.links)
                }
            });
            if let Some(url) = url
                && let Some(c) = candidate(&it, url)
            {
                out.push(c);
            }
            if out.len() >= limit {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: &str, center: &str, creator: &str, title: &str, keywords: &[&str]) -> Item {
        Item {
            nasa_id: id.into(),
            title: title.into(),
            description: "The Curiosity rover on Mars.".into(),
            date_created: "2015-06-01T00:00:00Z".into(),
            center: center.into(),
            creator: creator.into(),
            keywords: keywords.iter().map(|k| k.to_string()).collect(),
            is_video: false,
            links: vec![(
                format!("https://{ASSET_HOST}/image/{id}/{id}~thumb.jpg"),
                640,
                426,
            )],
        }
    }

    fn record(id: &str, media_type: &str, creator: Option<&str>) -> Value {
        let mut d = json!({
            "nasa_id": id, "title": format!("Mars rover {id}"), "media_type": media_type,
            "center": "JPL", "date_created": "2015-06-01T00:00:00Z",
            "description": "A rover.", "keywords": ["Mars", "Rover"],
        });
        if let Some(c) = creator {
            d["secondary_creator"] = json!(c);
        }
        json!({"collection": {"items": [{
            "href": format!("https://{ASSET_HOST}/image/{id}/collection.json"),
            "data": [d],
            "links": [
                {"href": format!("https://{ASSET_HOST}/image/{id}/{id}~thumb.jpg"),
                 "rel": "preview", "render": "image", "width": 640, "height": 426},
                {"href": format!("https://{ASSET_HOST}/image/{id}/{id}~orig.jpg"),
                 "rel": "canonical", "render": "image", "width": 9000, "height": 7000},
            ],
        }]}})
    }

    fn rejected(r: Rights) -> bool {
        matches!(r, Rights::Rejected(_))
    }

    #[test]
    fn search_keeps_images_with_a_safe_id() {
        let mut v = record("PIA19808", "image", Some("NASA/JPL-Caltech/MSSS"));
        for (id, ty) in [
            ("GSFC_2012", "video"),
            ("../evil", "image"),
            ("A%2FB", "image"),
        ] {
            v["collection"]["items"]
                .as_array_mut()
                .unwrap()
                .push(record(id, ty, None)["collection"]["items"][0].clone());
        }
        let items = parse_search(&v, 5, false);
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].creator, "NASA/JPL-Caltech/MSSS");
        assert_eq!(items[0].links.len(), 2);
        assert!(parse_search(&json!({}), 5, false).is_empty());

        // The same records asked for videos keep only the footage.
        let videos = parse_search(&v, 5, true);
        assert_eq!(videos.len(), 1, "{videos:?}");
        assert!(videos[0].is_video);
        assert_eq!(videos[0].nasa_id, "GSFC_2012");
    }

    #[test]
    fn footage_is_the_smallest_mp4_in_the_items_own_folder() {
        let b = format!("http://{ASSET_HOST}/video/GSFC_2012/GSFC_2012");
        let m = json!([
            format!("{b}~orig.mp4"),
            format!("{b}~large.mp4"),
            format!("{b}~mobile.mp4"),
            format!("{b}~small.srt"),
            format!("{b}.srt"),
            format!("{b}.vtt"),
            "https://evil.example/GSFC_2012~mobile.mp4",
            format!("http://{ASSET_HOST}/image/GSFC_2012/GSFC_2012~mobile.mp4"),
            format!("http://{ASSET_HOST}/video/OTHER/GSFC_2012~mobile.mp4"),
        ]);
        assert_eq!(
            pick_video_asset(&m, "GSFC_2012").as_deref(),
            Some(format!("https://{ASSET_HOST}/video/GSFC_2012/GSFC_2012~mobile.mp4").as_str())
        );
        // Without the mobile file, the next size up is taken.
        let m = json!([format!("{b}~orig.mp4"), format!("{b}~large.mp4")]);
        assert!(
            pick_video_asset(&m, "GSFC_2012")
                .unwrap()
                .ends_with("~large.mp4")
        );
        assert!(pick_video_asset(&json!([format!("{b}~small.srt")]), "GSFC_2012").is_none());
        assert!(pick_video_asset(&json!({}), "GSFC_2012").is_none());
    }

    #[test]
    fn video_candidate_is_stock_with_the_same_credit_and_rights_check() {
        let mut it = item(
            "GSFC_2012",
            "GSFC",
            "NASA/Goddard",
            "Solar Flare Loop",
            &["Sun"],
        );
        it.is_video = true;
        let url = format!("https://{ASSET_HOST}/video/GSFC_2012/GSFC_2012~mobile.mp4");
        let c = candidate(&it, url.clone()).unwrap();
        assert_eq!(c.kind, VisualKind::Stock);
        assert_eq!(c.provider, "nasa");
        assert_eq!(c.duration_s, None);
        assert_eq!(c.extra["license_url"], GUIDELINES);
        assert!(crate::media::credit_for(&c).contains("NASA Image and Video Library"));
        // Under another folder, or another host, it is not offered.
        assert!(
            candidate(
                &it,
                format!("https://{ASSET_HOST}/image/GSFC_2012/GSFC_2012~mobile.mp4")
            )
            .is_none()
        );
        assert!(candidate(&it, "https://evil.example/x.mp4".into()).is_none());
        // The rights check is the same as for photos.
        it.creator = "Walt Feimer".into();
        assert!(candidate(&it, url).is_none());
    }

    #[test]
    fn only_space_queries_and_results_about_the_query() {
        for q in [
            "mars rover selfie",
            "how big is a black hole",
            "Apollo 11 mission",
            "James Webb Space Telescope mirrors",
            "the sun corona",
            "NASA/ESA Hubble view",
        ] {
            assert!(space_query(q), "{q}");
        }
        for q in [
            "best coffee in town",
            "espresso machine for the kitchen",
            "",
            "spaceless",
        ] {
            assert!(!space_query(q), "{q}");
        }

        let items = vec![
            item(
                "a",
                "JPL",
                "NASA/JPL-Caltech",
                "Curiosity Selfie",
                &["Rover"],
            ),
            item("b", "JPL", "", "Hubble Sees a Nebula", &["Hubble"]),
            item("c", "HQ", "", "Rover Finds Ancient Lake", &["Mars", "Lake"]),
        ];
        let ranked = rank("mars rover curiosity", items, 5);
        assert_eq!(
            ranked
                .iter()
                .map(|i| i.nasa_id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "c"]
        );
        assert!(
            rank(
                "mars bar recipe",
                vec![item("b", "JPL", "", "Hubble Sees a Nebula", &["Hubble"])],
                5
            )
            .is_empty()
        );
        assert!(
            rank(
                "mars bar recipe",
                vec![item(
                    "b",
                    "JPL",
                    "",
                    "Chocolate Treats in Orbit",
                    &["Chocolate"]
                )],
                5
            )
            .is_empty()
        );
        assert_eq!(
            rank("mars", vec![item("b", "JPL", "", "Mars Chocolate", &[])], 1).len(),
            1
        );
    }

    #[test]
    fn rights_need_a_nasa_center_and_creator_and_no_third_party_signs() {
        assert_eq!(
            rights(&item("a", "JPL", "NASA/JPL-Caltech", "Selfie", &["Rover"])),
            Rights::Nasa
        );
        assert_eq!(
            rights(&item("a", "jpl", "", "Selfie", &["Rover"])),
            Rights::Nasa
        );
        assert_eq!(
            rights(&item("a", "MAF", "n/a", "Selfie", &["Rover"])),
            Rights::Nasa
        );
        assert_eq!(
            rights(&item(
                "a",
                "MSFC",
                "NASA/Michael DeMocker",
                "Selfie",
                &["Rover"]
            )),
            Rights::Nasa
        );
        // Unknown or missing center.
        assert!(rejected(rights(&item("a", "", "", "Selfie", &[]))));
        assert!(rejected(rights(&item("a", "Acme", "NASA", "Selfie", &[]))));
        // A creator who is not NASA, even at a NASA center.
        assert!(rejected(rights(&item(
            "a",
            "GSFC",
            "Ryan Fitzgibbons, Walt Feimer",
            "Animation",
            &[]
        ))));
        // Third-party or licensing text anywhere in the record, without the
        // word copyright.
        for creator in [
            "ESA/S. Corvaja",
            "SpaceX",
            "Getty Images",
            "Courtesy of A University",
        ] {
            assert!(
                rejected(rights(&item("a", "HQ", creator, "Selfie", &[]))),
                "{creator}"
            );
        }
        assert!(rejected(rights(&item(
            "a",
            "HQ",
            "",
            "Rocket on the pad",
            &["SpaceX", "Falcon 9"]
        ))));
        assert!(rejected(rights(&Item {
            description: "© 2014 Someone. All rights reserved.".into(),
            ..item("a", "HQ", "", "Selfie", &[])
        })));
        // Emblems and logos are restricted by NASA's own rules.
        for title in [
            "Artemis Logo White RGB",
            "Mission Patch Collection",
            "NASA Insignia",
        ] {
            assert!(
                rejected(rights(&item("a", "HQ", "", title, &[]))),
                "{title}"
            );
        }
        assert!(rejected(rights(&item(
            "a",
            "GRC",
            "",
            "Hangar",
            &["logo", "insignia"]
        ))));
    }

    fn manifest(id: &str) -> Vec<String> {
        let b = format!("http://{ASSET_HOST}/image/{id}/{id}");
        vec![
            format!("{b}~orig.jpg"),
            format!("{b}.vtt"),
            format!("{b}~large.jpg"),
            format!("{b}~thumb.jpg"),
            format!("{b}~medium.jpg"),
            format!("{b}~small.jpg"),
            format!("http://{ASSET_HOST}/image/PIA19808/metadata.json"),
            "https://evil.example/steal.jpg".into(),
        ]
    }

    #[test]
    fn asset_is_a_sized_derivative_on_nasa_itself() {
        let links = vec![
            (
                format!("https://{ASSET_HOST}/image/PIA19808/PIA19808~large.jpg"),
                1920,
                1279,
            ),
            (
                format!("https://{ASSET_HOST}/image/PIA19808/PIA19808~thumb.jpg"),
                640,
                426,
            ),
        ];
        let large = format!("https://{ASSET_HOST}/image/PIA19808/PIA19808~large.jpg");
        assert_eq!(
            pick_asset(&json!(manifest("PIA19808")), "PIA19808", &links).as_deref(),
            Some(large.as_str())
        );
        // The same files under another item's folder, or another host.
        assert!(pick_asset(&json!(manifest("PIA19808")), "OTHER", &links).is_none());
        assert!(
            pick_asset(
                &json!(["https://evil.example/PIA19808~large.jpg"]),
                "PIA19808",
                &links
            )
            .is_none()
        );
        // Captions, metadata and anything that is not a JPEG or PNG.
        assert!(
            pick_asset(
                &json!([format!("http://{ASSET_HOST}/image/PIA19808/PIA19808.vtt")]),
                "PIA19808",
                &links
            )
            .is_none()
        );
        assert!(
            pick_asset(
                &json!([format!("http://{ASSET_HOST}/image/PIA19808/metadata.json")]),
                "PIA19808",
                &links
            )
            .is_none()
        );
        // Only an oversized original left: skipped rather than downloaded.
        let big = vec![(
            format!("https://{ASSET_HOST}/image/PIA19808/PIA19808~orig.jpg"),
            9000,
            7000,
        )];
        assert!(
            pick_asset(
                &json!([format!(
                    "http://{ASSET_HOST}/image/PIA19808/PIA19808~orig.jpg"
                )]),
                "PIA19808",
                &big
            )
            .is_none()
        );
        // A small original is fine, and so is the next size down.
        let m = json!([format!(
            "http://{ASSET_HOST}/image/PIA19808/PIA19808~orig.jpg"
        )]);
        assert_eq!(
            pick_asset(&m, "PIA19808", &links).as_deref(),
            Some(format!("https://{ASSET_HOST}/image/PIA19808/PIA19808~orig.jpg").as_str())
        );
        let m = json!([format!(
            "http://{ASSET_HOST}/image/PIA19808/PIA19808~medium.jpg"
        )]);
        assert_eq!(
            pick_asset(&m, "PIA19808", &links).as_deref(),
            Some(format!("https://{ASSET_HOST}/image/PIA19808/PIA19808~medium.jpg").as_str())
        );
        // An oversized "large" derivative is skipped too.
        let huge = vec![(
            format!("https://{ASSET_HOST}/image/PIA19808/PIA19808~large.jpg"),
            9000,
            7000,
        )];
        assert!(
            pick_asset(
                &json!([format!(
                    "http://{ASSET_HOST}/image/PIA19808/PIA19808~large.jpg"
                )]),
                "PIA19808",
                &huge
            )
            .is_none()
        );
        assert!(pick_asset(&json!({}), "PIA19808", &links).is_none());
        assert!(pick_asset(&json!([]), "PIA19808", &links).is_none());
    }

    #[test]
    fn candidate_carries_credit_and_never_says_public_domain() {
        let mut it = item(
            "KSC-2024",
            "KSC",
            "NASA/Brandon Hancock",
            "Artemis II Launch",
            &["Artemis"],
        );
        it.links.push((
            format!("https://{ASSET_HOST}/image/KSC-2024/KSC-2024~large.jpg"),
            1920,
            1280,
        ));
        let url = format!("https://{ASSET_HOST}/image/KSC-2024/KSC-2024~large.jpg");
        let c = candidate(&it, url.clone()).unwrap();
        assert_eq!(c.provider, "nasa");
        assert_eq!(c.kind, VisualKind::Image);
        assert_eq!((c.width, c.height), (Some(1920), Some(1280)));
        assert_eq!(c.page_url, "https://images.nasa.gov/details/KSC-2024");
        assert_eq!(
            c.thumbnail_url.as_deref(),
            Some(format!("https://{ASSET_HOST}/image/KSC-2024/KSC-2024~thumb.jpg").as_str())
        );
        let license = crate::provenance::license_info(&c);
        assert_eq!(license["status"], "source_declared_license");
        assert_eq!(license["cleared"], false);
        assert!(!license["permissive_cc_or_public_domain"].as_bool().unwrap());
        let text = format!("{} {}", c.title, c.extra["license"].as_str().unwrap_or(""));
        assert!(!text.to_lowercase().contains("public domain"), "{text}");
        let credit = crate::media::credit_for(&c);
        for part in [
            "NASA",
            "Artemis II Launch",
            "NASA/Brandon Hancock",
            "KSC",
            "guidelines",
            "https://images.nasa.gov/details/KSC-2024",
        ] {
            assert!(credit.contains(part), "{credit} lacks {part}");
        }
        // An ID with a space still makes a valid details page and download.
        let spaced = Item {
            nasa_id: "Causeway Main Launch".into(),
            links: vec![(
                format!("https://{ASSET_HOST}/image/Causeway%20Main%20Launch/x~large.jpg"),
                1920,
                1280,
            )],
            ..item(
                "Causeway Main Launch",
                "KSC",
                "NASA/Sam Lott",
                "Causeway",
                &[],
            )
        };
        let c = candidate(
            &spaced,
            format!("https://{ASSET_HOST}/image/Causeway%20Main%20Launch/x~large.jpg"),
        )
        .unwrap();
        assert_eq!(
            c.page_url,
            "https://images.nasa.gov/details/Causeway%20Main%20Launch"
        );
        // A record that fails the rights check never becomes a candidate.
        assert!(
            candidate(
                &item("x", "HQ", "ESA/S. Corvaja", "Selfie", &[]),
                url.clone()
            )
            .is_none()
        );
        assert!(candidate(&it, "https://evil.example/a.jpg".into()).is_none());
    }
}
