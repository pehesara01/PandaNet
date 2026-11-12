//! Public IP lookup (through the tunnel when connected).

use std::time::Duration;

async fn fetch_ip(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let txt = client
        .get(url)
        .header("User-Agent", "PandaNet/1.0")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let ip = txt.trim().to_string();
    if ip.is_empty() || ip.len() > 45 || ip.contains('<') {
        return Err("invalid response".into());
    }
    Ok(ip)
}

/// Returns the public IP as seen by the endpoint.
/// When `socks_port` is set, the request goes through the local SOCKS proxy
/// so we see the *exit* IP of the tunnel.
pub async fn public_ip(socks_port: Option<u16>) -> Result<String, String> {
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(6));
    if let Some(port) = socks_port {
        let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{}", port))
            .map_err(|e| e.to_string())?;
        builder = builder.proxy(proxy);
    }
    let client = builder.build().map_err(|e| e.to_string())?;

    // Through the tunnel plain HTTP works and avoids TLS friction; direct
    // mode uses https first.
    let urls = if socks_port.is_some() {
        ["http://ip-api.com/ip", "https://api.ipify.org/"]
    } else {
        ["https://api.ipify.org/", "http://ip-api.com/ip"]
    };

    let mut last_err = String::from("no endpoints tried");
    for url in urls {
        match fetch_ip(&client, url).await {
            Ok(ip) => return Ok(ip),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}
