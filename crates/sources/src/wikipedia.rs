//! Wikipedia lead images and summaries. The REST summary names a page's lead
//! image, but says nothing about its rights: a file uploaded to Wikipedia
//! itself is usually non-free. Only a lead image that lives on Wikimedia
//! Commons with a permissive declared license becomes a candidate; everything
//! else falls back to the ordinary image search.

use std::time::Duration;

use clipcut_core::{Candidate, VisualKind};
use serde_json::{Value, json};

use crate::util::{
    REQUEST_TIMEOUT, content_words, endpoint, host, http_url, json_response, read_fresh, slug,
};
use crate::{SearchHit, Sources};

const REST: &str = "https://en.wikipedia.org/api/rest_v1/page/summary/";
const ENWIKI_API: &str = "https://en.wikipedia.org/w/api.php";
const COMMONS_API: &str = "https://commons.wikimedia.org/w/api.php";
const SUMMARY_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

/// What the summary of one article tells us.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lead {
    pub title: String,
    /// Canonical article URL, after redirects.
    pub article_url: String,
    pub extract: String,
    pub description: String,
    /// File name without the `File:` prefix, when the page has a lead image.
    pub image_file: Option<String>,
    pub revision: Option<String>,
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default().trim()
}

/// A standard article only: disambiguation, list, missing and malformed
/// pages are not entities and get no lead image or summary.
pub(crate) fn parse_summary(v: &Value) -> Option<Lead> {
    if v["type"].as_str() != Some("standard") {
        return None;
    }
    let title = text(v, "title");
    let article_url = v["content_urls"]["desktop"]["page"].as_str().unwrap_or("");
    if title.is_empty() || !http_url(article_url) || !article_url.contains("wikipedia.org/wiki/") {
        return None;
    }
    // `pageimage` is only a hint; the original file URL is what we check
    // against Commons, and it is there whenever the page has a lead image.
    let hinted = text(v, "pageimage").trim_start_matches("File:").to_string();
    let image_file = if hinted.is_empty() {
        v["originalimage"]["source"]
            .as_str()
            .and_then(commons_file_name)
            .unwrap_or_default()
    } else {
        hinted
    };
    Some(Lead {
        title: title.to_string(),
        article_url: article_url.to_string(),
        extract: text(v, "extract").chars().take(4000).collect(),
        description: text(v, "description").chars().take(300).collect(),
        image_file: (!image_file.is_empty() && image_file.len() <= 255).then_some(image_file),
        revision: v["revision"]
            .as_u64()
            .map(|r| r.to_string())
            .or_else(|| v["revision"].as_str().map(str::to_string)),
    })
}

/// The file name in a Commons original URL,
/// `https://upload.wikimedia.org/wikipedia/commons/x/xy/<File name>`.
pub(crate) fn commons_file_name(url: &str) -> Option<String> {
    if !http_url(url) || !host(url).ends_with("upload.wikimedia.org") {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    let segments: Vec<_> = u.path().split('/').filter(|s| !s.is_empty()).collect();
    // wikipedia / commons / x / xy / name (a thumbnail has more after it).
    if segments.len() < 5 || segments[0] != "wikipedia" || segments[1] != "commons" {
        return None;
    }
    let name = percent_decode(segments[4])?;
    (name.contains('.') && name.len() <= 255 && !name.contains('/')).then_some(name)
}

/// Decode `%xx` escapes; MediaWiki writes spaces as `_`, which stay.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Article titles from `list=search`, namespace 0 only.
pub(crate) fn parse_search_titles(v: &Value) -> Vec<String> {
    v["query"]["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["ns"].as_i64() == Some(0))
        .filter_map(|r| r["title"].as_str().map(str::to_string))
        .take(5)
        .collect()
}

/// Only a search result that is plainly about the query's subject, so a
/// broad search ("james webb telescope facts") finds its article while an
/// ambiguous one picks nothing.
pub(crate) fn title_matches(query: &str, title: &str) -> bool {
    let q = content_words(query);
    let t = content_words(title);
    if q.is_empty() || t.is_empty() {
        return false;
    }
    let covered = q.iter().filter(|w| t.contains(w)).count();
    covered * 2 >= q.len() && covered * 2 >= t.len()
}

/// Turn a verified lead image into one image candidate, or `None` when the
/// file is not on Commons, is not an image or has no permissive license.
pub(crate) fn lead_candidate(lead: &Lead, commons: &Value) -> Option<Candidate> {
    let page = &commons["query"]["pages"].as_array()?[0];
    if page["missing"].as_bool() == Some(true) || page["invalid"].as_bool() == Some(true) {
        return None;
    }
    let mut c = crate::providers::commons_first_image(commons)?;
    let file_title = c.title.trim_start_matches("File:").to_string();
    let media = c.media_url.as_deref()?;
    let allowed =
        crate::util::mock_base().is_some() || host(media).ends_with("upload.wikimedia.org");
    if !allowed || !http_url(&c.page_url) {
        return None;
    }
    let file_page = std::mem::take(&mut c.page_url);
    c.kind = VisualKind::Image;
    c.provider = "wikipedia".into();
    c.title = format!("{} (Wikipedia lead image)", lead.title);
    c.page_url = file_page.clone();
    c.extra["file_page"] = json!(file_page);
    c.extra["file_title"] = json!(file_title);
    c.extra["article_title"] = json!(lead.title);
    c.extra["article_url"] = json!(lead.article_url);
    c.extra["article_description"] = json!(lead.description);
    c.extra["article_revision"] = json!(lead.revision);
    c.extra["lead_image"] = json!(true);
    Some(c)
}

fn cache_path(paths: &clipcut_core::Paths, key: &str) -> std::path::PathBuf {
    paths
        .cache()
        .join("wikipedia")
        .join(format!("{}.json", slug(key)))
}

impl Sources {
    async fn get_json(
        &self,
        service: &str,
        default: &str,
        query: &[(&str, &str)],
    ) -> Option<Value> {
        // Wikimedia wants a client that says what it is; the generic browser
        // User-Agent of the shared client is rate-limited.
        let agent = format!(
            "ClipCut/{} (https://github.com/adeebahmad01/clipcut)",
            env!("CARGO_PKG_VERSION")
        );
        let r = self
            .http
            .get(endpoint(service, default))
            .header(reqwest::header::USER_AGENT, agent)
            .query(query)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await;
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!("wikipedia {service}: {e:#}");
                return None;
            }
        };
        // A missing page is an ordinary answer, not a failure worth a log line.
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return None;
        }
        match json_response(service, r).await {
            Ok(v) => Some(v),
            Err(e) => {
                tracing::debug!("wikipedia {service}: {e:#}");
                None
            }
        }
    }

    /// The summary of the article a query names, following redirects. Falls
    /// back to a text search only for a result whose title is about the query.
    /// Cached per query for a week.
    pub(crate) async fn lead(&self, query: &str) -> Option<Lead> {
        let query = query.trim();
        if query.is_empty() || query.len() > 300 {
            return None;
        }
        let cache = cache_path(&self.paths, query);
        if let Some(text) = read_fresh(&cache, SUMMARY_MAX_AGE)
            && let Ok(v) = serde_json::from_str::<Value>(&text)
        {
            // `null` is cached too: a query with no article is not looked up
            // again on every beat that uses it.
            if v.is_null() {
                return None;
            }
            if let Some(l) = parse_summary(&v) {
                return Some(l);
            }
        }
        let title = query.replace(' ', "_");
        let mut summary = self
            .get_json(
                "wikipedia",
                &format!("{REST}{title}"),
                &[("redirect", "true")],
            )
            .await;
        if summary.as_ref().and_then(parse_summary).is_none() {
            let found = self
                .get_json(
                    "wikipedia",
                    ENWIKI_API,
                    &[
                        ("action", "query"),
                        ("format", "json"),
                        ("formatversion", "2"),
                        ("list", "search"),
                        ("srsearch", query),
                        ("srnamespace", "0"),
                        ("srlimit", "5"),
                    ],
                )
                .await;
            summary = None;
            for t in found.map(|v| parse_search_titles(&v)).unwrap_or_default() {
                if !title_matches(query, &t) {
                    continue;
                }
                let t = t.replace(' ', "_");
                let v = self
                    .get_json("wikipedia", &format!("{REST}{t}"), &[("redirect", "true")])
                    .await;
                if v.as_ref().and_then(parse_summary).is_some() {
                    summary = v;
                    break;
                }
            }
        }
        let lead = summary.as_ref().and_then(parse_summary);
        let to_cache = match (&summary, &lead) {
            (_, Some(_)) => summary.clone(),
            // Not an article at all: remember that. A transient failure is not
            // cached, so the next beat can try again.
            (Some(_), None) => Some(Value::Null),
            (None, None) => None,
        };
        if let Some(v) = to_cache
            && let Ok(bytes) = serde_json::to_vec(&v)
            && let Err(e) = clipcut_core::model::write_atomic(&cache, &bytes)
        {
            tracing::debug!("wikipedia summary cache: {e:#}");
        }
        lead
    }

    /// The lead image of `query`'s article, as 0 or 1 image candidates.
    pub(crate) async fn wikipedia_images(&self, query: &str) -> anyhow::Result<Vec<Candidate>> {
        let Some(lead) = self.lead(query).await else {
            return Ok(Vec::new());
        };
        let Some(file) = lead.image_file.as_deref() else {
            return Ok(Vec::new());
        };
        let commons = self
            .get_json(
                "wikimedia",
                COMMONS_API,
                &[
                    ("action", "query"),
                    ("format", "json"),
                    ("formatversion", "2"),
                    ("titles", &format!("File:{file}")),
                    ("prop", "imageinfo"),
                    ("iiprop", "url|size|mime|extmetadata"),
                    ("iiurlwidth", "1600"),
                    ("iiurlheight", "1600"),
                    ("iiextmetadatafilter", "LicenseShortName|LicenseUrl|Artist|Credit|Attribution|AttributionRequired|Copyrighted|Restrictions|ObjectName|ImageDescription"),
                ],
            )
            .await;
        Ok(commons
            .as_ref()
            .and_then(|v| lead_candidate(&lead, v))
            .into_iter()
            .collect())
    }

    /// The article's lead section, as one attributed evidence record for
    /// research. `None` when the topic names no single article.
    pub async fn wikipedia_summary(&self, topic: &str) -> Option<SearchHit> {
        let lead = self.lead(topic).await?;
        let extract = lead.extract.trim();
        if extract.len() < 40 {
            return None;
        }
        Some(SearchHit {
            title: format!("Wikipedia — {}", lead.title),
            url: lead.article_url,
            snippet: format!(
                "Encyclopedia lead section (tertiary source; check its citations): {extract}"
            ),
            image_url: None,
            thumbnail_url: None,
            published: None,
            engine: "wikipedia".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(title: &str, ty: &str, image: Option<&str>) -> Value {
        let mut v = json!({
            "type": ty, "title": title, "pageid": 1, "lang": "en",
            "extract": "Coffee bean is a seed of the Coffea plant and a source of coffee.",
            "description": "seed of the Coffea plant",
            "content_urls": {"desktop": {"page": format!("https://en.wikipedia.org/wiki/{title}")}},
            "revision": "123456",
        });
        if let Some(i) = image {
            v["pageimage"] = json!(i);
        }
        v
    }

    fn commons(license: &str) -> Value {
        json!({"query": {"pages": [{
            "title": "File:Coffee bean.jpg",
            "imageinfo": [{
                "url": "https://upload.wikimedia.org/wikipedia/commons/c/cf/Coffee_bean.jpg",
                "descriptionurl": "https://commons.wikimedia.org/wiki/File:Coffee_bean.jpg",
                "thumburl": "https://upload.wikimedia.org/wikipedia/commons/thumb/c/cf/Coffee_bean.jpg/800px-Coffee_bean.jpg",
                "width": 2000, "height": 1600, "thumbwidth": 800, "thumbheight": 640,
                "mime": "image/jpeg",
                "extmetadata": {"LicenseShortName": {"value": license},
                    "LicenseUrl": {"value": "https://creativecommons.org/licenses/by-sa/4.0/"},
                    "Artist": {"value": "Fixture Creator"}},
            }],
        }]}})
    }

    #[test]
    fn only_standard_articles_are_leads() {
        let l =
            parse_summary(&summary("Coffee_bean", "standard", Some("Coffee bean.jpg"))).unwrap();
        assert_eq!(l.image_file.as_deref(), Some("Coffee bean.jpg"));
        assert_eq!(l.article_url, "https://en.wikipedia.org/wiki/Coffee_bean");
        assert!(parse_summary(&summary("Coffee", "disambiguation", Some("X.jpg"))).is_none());
        assert!(parse_summary(&summary("Coffee", "nothing", None)).is_none());
        let mut bad = summary("Coffee", "standard", None);
        bad["content_urls"]["desktop"]["page"] = json!("javascript:alert(1)");
        assert!(parse_summary(&bad).is_none());
        let mut local = summary("Coffee", "standard", None);
        local["content_urls"]["desktop"]["page"] = json!("https://evil.example/wiki/Coffee");
        assert!(parse_summary(&local).is_none());
    }

    #[test]
    fn file_name_comes_from_the_commons_original_url() {
        assert_eq!(
            commons_file_name(
                "https://upload.wikimedia.org/wikipedia/commons/2/2a/JWST_model.png?utm_source=x"
            )
            .as_deref(),
            Some("JWST_model.png")
        );
        assert_eq!(
            commons_file_name(
                "https://upload.wikimedia.org/wikipedia/commons/c/c7/Arabica_%28cr%C3%B3pped%29.jpg"
            )
            .as_deref(),
            Some("Arabica_(crópped).jpg")
        );
        assert!(commons_file_name("https://evil.example/wikipedia/commons/2/2a/a.png").is_none());
        assert!(
            commons_file_name("https://upload.wikimedia.org/wikipedia/commons/2/2a/").is_none()
        );
        assert!(
            commons_file_name("https://upload.wikimedia.org/wikipedia/en/a/ab/a.png").is_none()
        );
        let mut v = summary("JWST", "standard", None);
        v["originalimage"]["source"] =
            json!("https://upload.wikimedia.org/wikipedia/commons/2/2a/JWST_model.png");
        assert_eq!(
            parse_summary(&v).unwrap().image_file.as_deref(),
            Some("JWST_model.png")
        );
        assert_eq!(
            parse_summary(&summary("A", "standard", None))
                .unwrap()
                .image_file,
            None
        );
    }

    #[test]
    fn search_fallback_takes_only_articles_about_the_query() {
        assert!(title_matches(
            "james webb telescope",
            "James Webb Space Telescope"
        ));
        assert!(title_matches("Coffee bean", "Coffee bean"));
        assert!(!title_matches(
            "james webb telescope",
            "Webb (disambiguation)"
        ));
        assert!(!title_matches(
            "coffee",
            "History of coffee cultivation in Brazil"
        ));
        assert!(!title_matches("", "Coffee"));
        let v = json!({"query": {"search": [
            {"title": "Coffee bean", "ns": 0},
            {"title": "User:Coffee", "ns": 2},
        ]}});
        assert_eq!(parse_search_titles(&v), vec!["Coffee bean".to_string()]);
    }

    #[test]
    fn lead_image_needs_a_commons_file_with_a_permissive_license() {
        let lead =
            parse_summary(&summary("Coffee_bean", "standard", Some("Coffee bean.jpg"))).unwrap();
        let c = lead_candidate(&lead, &commons("CC BY-SA 4.0")).unwrap();
        assert_eq!(c.provider, "wikipedia");
        assert_eq!(c.kind, VisualKind::Image);
        assert_eq!(
            c.page_url,
            "https://commons.wikimedia.org/wiki/File:Coffee_bean.jpg"
        );
        assert_eq!(
            c.extra["article_url"],
            "https://en.wikipedia.org/wiki/Coffee_bean"
        );
        assert_eq!(c.extra["license"], "CC BY-SA 4.0");
        assert_eq!(c.extra["article_revision"], "123456");
        // Non-free and unknown licenses never become candidates.
        assert!(lead_candidate(&lead, &commons("Fair use")).is_none());
        assert!(lead_candidate(&lead, &commons("CC BY-NC 4.0")).is_none());
        assert!(lead_candidate(&lead, &commons("")).is_none());
        // A file that is not on Commons (a local Wikipedia upload).
        let missing =
            json!({"query": {"pages": [{"title": "File:Coffee bean.jpg", "missing": true}]}});
        assert!(lead_candidate(&lead, &missing).is_none());
        // A file served from somewhere other than Wikimedia's upload host.
        let mut elsewhere = commons("CC BY-SA 4.0");
        elsewhere["query"]["pages"][0]["imageinfo"][0]["url"] = json!("https://evil.example/a.jpg");
        elsewhere["query"]["pages"][0]["imageinfo"][0]["thumburl"] =
            json!("https://evil.example/t.jpg");
        assert!(lead_candidate(&lead, &elsewhere).is_none());
        assert!(lead_candidate(&lead, &json!({})).is_none());
    }

    #[test]
    fn credit_names_the_article_and_the_file() {
        let lead =
            parse_summary(&summary("Coffee_bean", "standard", Some("Coffee bean.jpg"))).unwrap();
        let c = lead_candidate(&lead, &commons("CC BY-SA 4.0")).unwrap();
        let credit = crate::media::credit_for(&c);
        assert!(credit.contains("Wikipedia"), "{credit}");
        assert!(credit.contains("Coffee bean.jpg"), "{credit}");
        assert!(credit.contains("CC BY-SA 4.0"), "{credit}");
    }
}
