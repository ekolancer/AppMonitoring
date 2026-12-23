use chrono::{DateTime, Utc};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use regex::{Regex, RegexBuilder};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static TITLE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("head > title").unwrap());
static META: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("head meta[charset], head meta[http-equiv][content]").unwrap()
});

fn charset(content_type: &mime::Mime) -> Option<&'static Encoding> {
    content_type
        .get_param(mime::CHARSET)
        .and_then(|value| Encoding::for_label(value.as_str().as_bytes()))
}

fn declared_encoding(body: &[u8]) -> Option<&'static Encoding> {
    // HTML permits a charset declaration in the first 1024 bytes.
    let prefix = String::from_utf8_lossy(&body[..body.len().min(1024)]);
    let document = Html::parse_document(&prefix);
    document.select(&META).find_map(|element| {
        let encoding = if let Some(label) = element.attr("charset") {
            Encoding::for_label(label.as_bytes())
        } else if element
            .attr("http-equiv")?
            .eq_ignore_ascii_case("content-type")
        {
            charset(&element.attr("content")?.parse().ok()?)
        } else {
            None
        }?;
        Some(if encoding == UTF_16LE || encoding == UTF_16BE {
            UTF_8
        } else {
            encoding
        })
    })
}

pub(crate) fn normalize(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .nfc()
        .collect()
}

pub(crate) fn parse_document(
    body: &[u8],
    content_type: Option<&str>,
) -> Result<Html, &'static str> {
    let content_type = content_type.and_then(|value| value.parse::<mime::Mime>().ok());
    if content_type
        .as_ref()
        .is_some_and(|value| value.essence_str() != "text/html")
    {
        return Err("not_html");
    }
    let (encoding, bom_length) = Encoding::for_bom(body).unwrap_or_else(|| {
        let encoding = content_type
            .as_ref()
            .and_then(charset)
            .or_else(|| declared_encoding(body))
            .unwrap_or_else(|| {
                if std::str::from_utf8(body).is_ok() {
                    UTF_8
                } else {
                    WINDOWS_1252
                }
            });
        (encoding, 0)
    });
    let (decoded, malformed) = encoding.decode_without_bom_handling(&body[bom_length..]);
    if malformed {
        return Err("invalid_encoding");
    }
    Ok(Html::parse_document(&decoded))
}

pub(crate) fn extract_title(document: &Html) -> Result<String, &'static str> {
    let Some(title) = document.select(&TITLE).next() else {
        return Err("missing");
    };
    let actual = normalize(&title.text().collect::<String>());
    if actual.is_empty() {
        Err("missing")
    } else {
        Ok(actual)
    }
}

pub(crate) fn matches_expected(actual: &str, expected: &str) -> &'static str {
    if actual == normalize(expected) {
        "matched"
    } else {
        "mismatch"
    }
}

pub(crate) fn tracking_rules(config: &Value) -> Option<Vec<Regex>> {
    let patterns = config.as_array()?;
    if patterns.len() > 3 {
        return None;
    }
    patterns
        .iter()
        .map(|pattern| {
            let pattern = pattern.as_str()?;
            if pattern.trim().is_empty()
                || pattern.len() > 128
                || pattern.chars().any(char::is_control)
            {
                return None;
            }
            let regex = RegexBuilder::new(pattern).size_limit(65536).build().ok()?;
            (!regex.is_match("")).then_some(regex)
        })
        .collect()
}

pub(crate) fn fingerprint(title: &str, rules: &[Regex]) -> Result<String, &'static str> {
    if title.len() > 4096 {
        return Err("too_long");
    }
    let mut filtered = title.to_owned();
    for rule in rules {
        filtered = rule.replace_all(&filtered, " ").into_owned();
    }
    let stable = normalize(&filtered);
    if stable.is_empty() {
        return Err("excluded");
    }
    Ok(format!("{:x}", Sha256::digest(stable.as_bytes())))
}

#[derive(Deserialize, Serialize)]
struct TitleState {
    generation: i64,
    fingerprint: String,
    last_changed_at: Option<DateTime<Utc>>,
}

pub(crate) fn observe(
    generation: i64,
    previous: Option<Value>,
    fingerprint: String,
    observed_at: DateTime<Utc>,
) -> (Option<Value>, Value) {
    let previous = previous
        .and_then(|value| serde_json::from_value::<TitleState>(value).ok())
        .filter(|state| state.generation == generation);
    if let Some(state) = &previous
        && state.fingerprint == fingerprint
    {
        return (
            None,
            json!({"status":"unchanged","last_changed_at":state.last_changed_at}),
        );
    }
    let last_changed_at = previous.as_ref().map(|_| observed_at);
    let status = if last_changed_at.is_some() {
        "changed"
    } else {
        "baseline"
    };
    let next = TitleState {
        generation,
        fingerprint,
        last_changed_at,
    };
    (
        Some(json!(next)),
        json!({"status":status,"last_changed_at":last_changed_at}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate(body: &[u8], content_type: Option<&str>, expected: &str) -> &'static str {
        parse_document(body, content_type)
            .and_then(|document| extract_title(&document))
            .map(|actual| matches_expected(&actual, expected))
            .unwrap_or_else(|error| error)
    }

    #[test]
    fn dynamic_segments_do_not_change_the_baseline() {
        let rules = tracking_rules(&json!([r"\b20\d{2}-\d{2}-\d{2}\b", r"#\d+"])).unwrap();
        let first = fingerprint("Café #12 — 2026-12-21", &rules).unwrap();
        let same = fingerprint("Café #77 — 2026-12-22", &rules).unwrap();
        let changed = fingerprint("Status #77 — 2026-12-22", &rules).unwrap();
        let at = "2026-12-22T12:00:00Z".parse().unwrap();
        let (state, baseline) = observe(1, None, first, at);
        assert_eq!(baseline["status"], "baseline");
        let (_, comparison) = observe(1, state.clone(), same, at);
        assert_eq!(comparison["status"], "unchanged");
        let (state, comparison) = observe(1, state, changed.clone(), at);
        assert_eq!(comparison, json!({"status":"changed","last_changed_at":at}));
        let (_, comparison) = observe(2, state, changed, at);
        assert_eq!(comparison["status"], "baseline");
        assert_eq!(fingerprint("#123", &rules), Err("excluded"));
        assert!(tracking_rules(&json!(["("])).is_none());
        assert!(tracking_rules(&json!([".*"])).is_none());
    }

    #[test]
    fn normalizes_unicode_whitespace_and_html_entities_in_the_real_title() {
        let body = b"<!-- <title>fake</title> --><script>let x = '<title>fake</title>';</script>\
            <TITLE class='example'>  Cafe&#x301;&nbsp; &amp;\t Status &#x2014; &#9731; </TITLE>\
            <svg><title>svg title</title></svg>";
        assert_eq!(
            validate(body, Some("text/html"), "Café & Status — ☃"),
            "matched"
        );
        assert_eq!(validate(body, None, "Café & status — ☃"), "mismatch");
        assert_eq!(
            validate(body, Some("text/plain"), "Café & Status — ☃"),
            "not_html"
        );
        assert_eq!(
            validate(b"<svg><title>fake</title></svg>", None, "fake"),
            "missing"
        );
        assert_eq!(
            validate(b"<title>&nbsp; \n</title>", None, "test"),
            "missing"
        );
    }

    #[test]
    fn chooses_bom_then_header_then_html_meta_to_decode_the_title() {
        let text = "<title>Café €</title>";
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(
            validate(&utf16, Some("text/html; charset=utf-8"), "Café €"),
            "matched"
        );

        let legacy = b"<meta charset='utf-8'><title>Caf\xe9 \x80</title>";
        assert_eq!(
            validate(legacy, Some("text/html; charset=ISO-8859-1"), "Café €"),
            "matched"
        );
        assert_eq!(validate(legacy, None, "Café €"), "invalid_encoding");
        let meta = b"<meta http-equiv='Content-Type' content='text/html; charset=windows-1252'>\
            <title>Caf\xe9 \x80</title>";
        assert_eq!(validate(meta, None, "Café €"), "matched");
        assert_eq!(
            validate(
                b"<meta charset=windows-1252><title>Caf\xe9</title>",
                None,
                "Café"
            ),
            "matched"
        );
    }
}
