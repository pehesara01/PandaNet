//! Subscription fetch + parse: plain text links or base64-encoded list.

use crate::link::parse_links;

/// Fetch a subscription URL and return parsed configs.
/// Response may be:
///   1. plain text with one share-link per line
///   2. base64 (standard or URL-safe) of such a list
pub async fn fetch_subscription(url: &str) -> Result<Vec<crate::link::ServerConfig>, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(url)
        .header("User-Agent", "PandaNet/1.0 (Xray client)")
        .send()
        .await
        .map_err(|e| format!("request failed: {}", e))?
        .error_for_status()
        .map_err(|e| format!("server returned {}", e.status().unwrap_or(reqwest::StatusCode::BAD_REQUEST)))?;

    let body = resp.text().await.map_err(|e| e.to_string())?;
    Ok(decode_subscription(&body))
}

/// Pure helper (also unit-tested): decode + parse a subscription body.
pub fn decode_subscription(body: &str) -> Vec<crate::link::ServerConfig> {
    let trimmed = body.trim();
    let direct = parse_links(trimmed);
    if !direct.is_empty() {
        return direct;
    }
    // try base64 variants
    use base64::Engine;
    let cleaned: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    let attempts = [
        base64::engine::general_purpose::STANDARD.decode(&cleaned),
        base64::engine::general_purpose::URL_SAFE.decode(&cleaned),
        base64::engine::general_purpose::STANDARD.decode(format!("{}{}", cleaned, "=".repeat((4 - cleaned.len() % 4) % 4))),
        base64::engine::general_purpose::URL_SAFE.decode(format!("{}{}", cleaned, "=".repeat((4 - cleaned.len() % 4) % 4))),
    ];
    for attempt in attempts {
        if let Ok(bytes) = attempt {
            if let Ok(txt) = String::from_utf8(bytes) {
                let cfgs = parse_links(&txt);
                if !cfgs.is_empty() {
                    return cfgs;
                }
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    #[test]
    fn plain_body() {
        let body = "vless://u@h.com:443?security=tls&type=tcp#one\ntrojan://p@h2.com:443#two";
        assert_eq!(decode_subscription(body).len(), 2);
    }

    #[test]
    fn base64_body() {
        let inner = "vless://u@h.com:443?security=tls&type=tcp#one\ntrojan://p@h2.com:443#two";
        let b64 = base64::engine::general_purpose::STANDARD.encode(inner);
        assert_eq!(decode_subscription(&b64).len(), 2);
    }
}
