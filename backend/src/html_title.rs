use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use scraper::{Html, Selector};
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

fn normalize(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .nfc()
        .collect()
}

pub(crate) fn validate(body: &[u8], content_type: Option<&str>, expected: &str) -> &'static str {
    let content_type = content_type.and_then(|value| value.parse::<mime::Mime>().ok());
    if content_type
        .as_ref()
        .is_some_and(|value| value.essence_str() != "text/html")
    {
        return "not_html";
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
        return "invalid_encoding";
    }
    let document = Html::parse_document(&decoded);
    let Some(title) = document.select(&TITLE).next() else {
        return "missing";
    };
    let actual = normalize(&title.text().collect::<String>());
    if actual.is_empty() {
        "missing"
    } else if actual == normalize(expected) {
        "matched"
    } else {
        "mismatch"
    }
}

#[cfg(test)]
mod tests {
    use super::validate;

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
