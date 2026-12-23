use serde_json::Value;

pub(crate) const FAILURE_KINDS: &[&str] = &[
    "forbidden_content",
    "dns",
    "connection",
    "tls",
    "timeout",
    "policy",
    "required_endpoint",
    "http_server",
    "http_status",
    "application_validation",
    "response_body",
    "unavailable",
];

pub(crate) struct Classification {
    pub severity: &'static str,
    pub kind: &'static str,
}

fn failure(result: &Value) -> (&'static str, i32) {
    let http = &result["http"];
    let status = http["status_code"].as_u64();
    if http["forbidden_keyword_validation"] == "detected" {
        ("forbidden_content", 1)
    } else {
        match result["evidence"]["failure_stage"].as_str() {
            Some("dns") => ("dns", 1),
            Some("connect") => ("connection", 1),
            Some("tls") => ("tls", 1),
            Some("deadline") => ("timeout", 0),
            Some("policy") => ("policy", 0),
            Some("body") => ("response_body", 0),
            _ if http["required_endpoint_failed"] == true
                && http["status_mismatch"] != true
                && (http["status_mismatch"] == false
                    || status.is_some_and(|code| (200..400).contains(&code))) =>
            {
                ("required_endpoint", -1)
            }
            _ if http["status_mismatch"] != false
                && status.is_some_and(|code| (500..600).contains(&code)) =>
            {
                ("http_server", 0)
            }
            _ if http["status_mismatch"] == true
                || (http["status_mismatch"] != false
                    && status.is_some_and(|code| (400..500).contains(&code))) =>
            {
                ("http_status", -1)
            }
            _ if [
                "keyword_validation",
                "title_validation",
                "final_url_validation",
                "response_size_validation",
            ]
            .into_iter()
            .any(|key| http[key].as_str().is_some_and(|value| value != "matched")) =>
            {
                ("application_validation", -1)
            }
            _ => ("unavailable", 0),
        }
    }
}

pub(crate) fn failure_kind(result: &Value) -> &'static str {
    failure(result).0
}

pub(crate) fn classify(result: &Value, baseline: &str) -> Classification {
    let (kind, adjustment) = failure(result);
    let base = match baseline {
        "low" => 0,
        "medium" => 1,
        "high" => 2,
        _ => 3,
    };
    let severity = ["low", "medium", "high", "critical"][(base + adjustment).clamp(0, 3) as usize];
    Classification { severity, kind }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn severity_uses_failure_scope_and_bounded_criticality_adjustments() {
        for (result, baseline, severity, kind) in [
            (
                json!({"http":{"status_code":503}}),
                "high",
                "high",
                "http_server",
            ),
            (
                json!({"http":{"status_code":503,"status_mismatch":false,"keyword_validation":"missing"}}),
                "medium",
                "low",
                "application_validation",
            ),
            (
                json!({"http":{"status_code":200,"required_endpoint_failed":true}}),
                "low",
                "low",
                "required_endpoint",
            ),
            (
                json!({"evidence":{"failure_stage":"tls"}}),
                "critical",
                "critical",
                "tls",
            ),
            (
                json!({"evidence":{"failure_stage":"dns"}}),
                "medium",
                "high",
                "dns",
            ),
            (
                json!({"http":{"status_code":200,"forbidden_keyword_validation":"detected"}}),
                "medium",
                "high",
                "forbidden_content",
            ),
            (
                json!({"http":{"keyword_validation":"incomplete"},"evidence":{"failure_stage":"body"}}),
                "medium",
                "medium",
                "response_body",
            ),
        ] {
            let classification = classify(&result, baseline);
            assert_eq!(
                (classification.severity, classification.kind),
                (severity, kind)
            );
        }
    }
}
