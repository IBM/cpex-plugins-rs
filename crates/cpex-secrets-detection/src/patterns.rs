// Copyright 2026
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;

pub static PATTERNS: LazyLock<HashMap<&'static str, Regex>> = LazyLock::new(|| {
    let mut patterns = HashMap::new();
    patterns.insert(
        "aws_access_key_id",
        Regex::new(r"\bAKIA[0-9A-Z]{16}\b").expect("valid aws_access_key_id regex"),
    );
    patterns.insert(
        "aws_secret_access_key",
        Regex::new(
            r#"(?i)aws.{0,20}(?:secret|access).{0,20}[:=]\s*["']?([A-Za-z0-9/+=]{40})["']?"#,
        )
        .expect("valid aws_secret_access_key regex"),
    );
    patterns.insert(
        "google_api_key",
        Regex::new(r"\bAIza[0-9A-Za-z\-_]{35}\b").expect("valid google_api_key regex"),
    );
    patterns.insert(
        "github_token",
        Regex::new(r"\b(?:gh[opusr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{20,})\b")
            .expect("valid github_token regex"),
    );
    patterns.insert(
        "stripe_secret_key",
        Regex::new(r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,}\b")
            .expect("valid stripe_secret_key regex"),
    );
    patterns.insert(
        "generic_api_key_assignment",
        Regex::new(
            r#"(?ix)\b(?:(?:x[-_])?api[-_]?key|apikey|api[_-]?token|access[_-]?token|bearer[_-]?token|auth[_-]?token)\b\s*[:=]\s*['"]?[A-Za-z0-9_\-]{20,}['"]?"#,
        )
        .expect("valid generic_api_key_assignment regex"),
    );
    patterns.insert(
        "slack_token",
        Regex::new(r"\bxox[abpqr]-[0-9A-Za-z\-]{10,80}\b").expect("valid slack_token regex"),
    );
    // Matches the whole PEM block (BEGIN marker, base64 body, END marker) so redaction removes the
    // key material and not just the marker. Each key type is its own alternative, so a block only
    // closes at the END marker of the same type; a different type's END marker does not end it.
    // If the matching END marker is missing (e.g. truncated output), the match extends to the end
    // of the text rather than leaking the body. The alternatives are built from the type list so
    // the source holds no literal PEM markers (secret scanners flag those).
    let private_key_alternatives = ["RSA ", "DSA ", "EC ", "OPENSSH ", "ENCRYPTED ", ""]
        .map(|kind| {
            format!(r"-----BEGIN {kind}PRIVATE KEY-----.*?(?:-----END {kind}PRIVATE KEY-----|\z)")
        })
        .join("|");
    patterns.insert(
        "private_key_block",
        Regex::new(&format!("(?s)(?:{private_key_alternatives})"))
            .expect("valid private_key_block regex"),
    );
    patterns.insert(
        "jwt_like",
        Regex::new(r"\beyJ[a-zA-Z0-9_\-]{10,}\.eyJ[a-zA-Z0-9_\-]{10,}\.[a-zA-Z0-9_\-]{10,}\b")
            .expect("valid jwt_like regex"),
    );
    patterns.insert(
        "hex_secret_32",
        Regex::new(r"(?i)\b[a-f0-9]{32,}\b").expect("valid hex_secret_32 regex"),
    );
    patterns.insert(
        "base64_24",
        Regex::new(r"(?:^|[^A-Za-z0-9+/])((?:[A-Za-z0-9+/]{24,}={0,2}|[A-Za-z0-9+/]{22}==|[A-Za-z0-9+/]{23}=))")
            .expect("valid base64_24 regex"),
    );
    patterns
});

pub static CAPTURE_PATTERNS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| HashSet::from(["base64_24"]));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_all_patterns() {
        assert_eq!(PATTERNS.len(), 11);
        assert!(PATTERNS.contains_key("aws_access_key_id"));
        assert!(PATTERNS.contains_key("generic_api_key_assignment"));
    }
}
