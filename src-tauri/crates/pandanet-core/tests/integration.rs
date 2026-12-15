//! Integration test: runs the REAL Xray binary.
//!
//! Skipped when no xray binary is found (env `PANDANET_XRAY_BIN` or common
//! locations). Verified with the official Xray-linux-64 release.
//!
//! What it proves end-to-end:
//!   1. generated client config boots a real xray (socks + http + api inbounds)
//!   2. traffic through the socks inbound is counted by the stats API
//!   3. StatsPoller computes correct deltas
//!   4. a generated VLESS outbound talks to a generated VLESS inbound (full
//!      proxy loop through two xray processes)
//!   5. process kill works

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use pandanet_core::certpin;
use pandanet_core::link::parse_link;
use pandanet_core::process::{spawn_xray, xray_version};
use pandanet_core::stats::{query_all, query_traffic, StatsPoller};
use pandanet_core::xrayconf::{
    build_config, build_test_server_config, build_test_server_config_tls, BuildOpts,
    CorePorts, FragmentOpts, RoutingMode,
};
use pandanet_core::{latency, urltest, ProxyTarget};

fn find_xray() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PANDANET_XRAY_BIN") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let candidates = [
        "/home/z/my-project/work/xray-linux/xray",
        "/usr/local/bin/xray",
        "/usr/bin/xray",
        "xray",
    ];
    for c in candidates {
        if let Ok(out) = Command::new(c).arg("version").output() {
            if out.status.success() {
                return Some(PathBuf::from(c));
            }
        }
    }
    None
}

/// A tiny HTTP server that replies with `size` bytes of payload.
fn spawn_http_server(port: u16, size: usize) -> std::thread::JoinHandle<()> {
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind test http server");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf); // read request (we don't care)
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                size
            );
            let _ = stream.write_all(head.as_bytes());
            let chunk = vec![b'x'; 64 * 1024];
            let mut sent = 0usize;
            while sent < size {
                let n = std::cmp::min(chunk.len(), size - sent);
                if stream.write_all(&chunk[..n]).is_err() {
                    break;
                }
                sent += n;
            }
            let _ = stream.flush();
        }
    })
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pandanet-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn full_loop_with_real_xray() {
    let Some(xray) = find_xray() else {
        eprintln!("SKIP: no xray binary found (set PANDANET_XRAY_BIN)");
        return;
    };
    println!("using xray at {}", xray.display());

    // ---- 1. version ----
    let ver = xray_version(&xray).expect("xray version");
    println!("xray version: {}", ver);
    assert!(!ver.is_empty());

    // ---- local test HTTP origin on 18080 ----
    let http_port = 18080;
    let _origin = spawn_http_server(http_port, 5 * 1024 * 1024);

    // ---- VLESS server xray on 20443 ----
    let uuid = "0f12aaaa-bbbb-cccc-dddd-eeeeffff1111";
    let server_dir = temp_dir("server");
    let server_conf = server_dir.join("server.json");
    std::fs::write(&server_conf, serde_json::to_vec(&build_test_server_config(20443, uuid)).unwrap()).unwrap();
    let server = spawn_xray(&xray, &server_conf, &server_dir.join("server.log")).expect("spawn server xray");
    std::thread::sleep(Duration::from_millis(600));
    assert!(server.is_alive(), "server xray should stay alive");

    // ---- client xray: vless outbound -> 127.0.0.1:20443 ----
    let client_dir = temp_dir("client");
    let client_conf = client_dir.join("client.json");
    let link = format!("vless://{}@127.0.0.1:20443?security=none&type=tcp#loopback", uuid);
    let cfg = parse_link(&link).expect("parse loopback link");
    let ports = CorePorts {
        socks: 20808,
        http: 20809,
        api: 25490,
    };
    let conf = build_config(&ProxyTarget::Server(cfg), ports, BuildOpts::default());
    std::fs::write(&client_conf, serde_json::to_vec(&conf).unwrap()).unwrap();
    let client = spawn_xray(&xray, &client_conf, &client_dir.join("client.log")).expect("spawn client xray");
    std::thread::sleep(Duration::from_millis(800));
    assert!(client.is_alive(), "client xray should stay alive: see log");

    // ---- 2. fetch through SOCKS ----
    let rt = tokio::runtime::Runtime::new().unwrap();
    let fetched = rt.block_on(async {
        let proxy = reqwest::Proxy::all("socks5h://127.0.0.1:20808").unwrap();
        let c = reqwest::Client::builder().proxy(proxy).timeout(Duration::from_secs(20)).build().unwrap();
        c.get(format!("http://127.0.0.1:{}/big.bin", http_port)).send().await
    });
    match fetched {
        Ok(resp) => {
            let status = resp.status();
            let body = rt.block_on(async { resp.bytes().await.unwrap() });
            println!("socks fetch status={} len={}", status, body.len());
            assert_eq!(body.len(), 5 * 1024 * 1024, "should download exactly 5MB");
        }
        Err(e) => panic!("socks fetch failed: {e}\n--- client log ---\n{}", std::fs::read_to_string(client_dir.join("client.log")).unwrap_or_default()),
    }

    // ---- 3. fetch through HTTP proxy inbound ----
    let fetched2 = rt.block_on(async {
        let proxy = reqwest::Proxy::all("http://127.0.0.1:20809").unwrap();
        let c = reqwest::Client::builder().proxy(proxy).timeout(Duration::from_secs(20)).build().unwrap();
        c.get(format!("http://127.0.0.1:{}/big.bin", http_port)).send().await
    });
    match fetched2 {
        Ok(resp) => {
            let body = rt.block_on(async { resp.bytes().await.unwrap() });
            println!("http-proxy fetch len={}", body.len());
            assert_eq!(body.len(), 5 * 1024 * 1024);
        }
        Err(e) => panic!("http fetch failed: {e}"),
    }

    // ---- 4. stats counters grew ----
    std::thread::sleep(Duration::from_millis(400));
    let counters = query_traffic(&xray, ports.api).expect("query stats");
    println!("counters: down={} up={}", counters.downlink, counters.uplink);
    assert!(counters.downlink >= 10 * 1024 * 1024, "socks-in downlink should count >=10MB, got {}", counters.downlink);
    assert!(counters.uplink > 0);

    let all = query_all(&xray, ports.api).unwrap();
    println!("counter names: {:?}", all.keys().collect::<Vec<_>>());
    assert!(all.keys().any(|k| k.contains("inbound>>>socks-in")));

    // ---- 5. StatsPoller deltas ----
    let mut poller = StatsPoller::new(xray.clone(), ports.api);
    let _ = poller.poll(); // baseline
    std::thread::sleep(Duration::from_millis(300));
    // generate a bit more traffic
    let _ = rt.block_on(async {
        let proxy = reqwest::Proxy::all("socks5h://127.0.0.1:20808").unwrap();
        let c = reqwest::Client::builder().proxy(proxy).timeout(Duration::from_secs(20)).build().unwrap();
        c.get(format!("http://127.0.0.1:{}/big.bin", http_port)).send().await
    });
    std::thread::sleep(Duration::from_millis(700));
    let delta = poller.poll().expect("poll delta");
    println!("delta: down_bytes={} down_bps={}", delta.down_bytes, delta.down_bps);
    assert!(delta.down_bytes > 0, "delta should see the new traffic");

    // ---- 6. latency ----
    let ms = latency::tcp_ping("127.0.0.1", 20443, Duration::from_secs(3)).expect("latency");
    println!("latency to local vless: {}ms", ms);
    assert!(ms < 1000);

    // ---- 7. shutdown ----
    client.kill();
    assert!(!client.is_alive());
    server.kill();
    assert!(!server.is_alive());
    // NOTE: the origin http thread is detached on purpose (accept loop has no
    // stop signal); the test process exiting reaps it.

    println!("ALL INTEGRATION CHECKS PASSED");
}

// ---------------------------------------------------------------------
// v1.2: config validation suite — every generated variant must be accepted
// by the REAL xray binary (`xray run -test`).
// ---------------------------------------------------------------------

fn validate_config(xray: &PathBuf, conf: &serde_json::Value, label: &str) {
    let dir = temp_dir("validate");
    let path = dir.join(format!("{}.json", label));
    std::fs::write(&path, serde_json::to_vec(conf).unwrap()).unwrap();
    let out = Command::new(xray)
        .args(["run", "-test", "-c"])
        .arg(&path)
        .output()
        .expect("run xray -test");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let ok = out.status.success() && !stdout.contains("[Error]") && !stderr.contains("[Error]");
    assert!(
        ok,
        "config `{}` rejected by real xray:\n--- stdout ---\n{}\n--- stderr ---\n{}",
        label, stdout, stderr
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn config_variants_pass_real_xray_validation() {
    let Some(xray) = find_xray() else {
        eprintln!("SKIP: no xray binary found (set PANDANET_XRAY_BIN)");
        return;
    };
    let ports = CorePorts { socks: 21808, http: 21809, api: 26490 };

    // 1. VLESS + TLS + Vision flow (the PandaNet main scenario)
    let vision = parse_link(
        "vless://0f12aaaa-bbbb-cccc-dddd-eeeeffff1111@vpn.pandanet.site:443?security=tls&sni=vpn.pandanet.site&type=tcp&flow=xtls-rprx-vision&fp=chrome#vision",
    )
    .unwrap();
    validate_config(&xray, &build_config(&ProxyTarget::Server(vision.clone()), ports, BuildOpts::default()), "vless-tls-vision");

    // 2. Vision + mux requested -> mux auto-disabled, must still validate
    let mux_opts = BuildOpts { mux: true, mux_concurrency: 8, ..Default::default() };
    validate_config(&xray, &build_config(&ProxyTarget::Server(vision.clone()), ports, mux_opts), "vless-vision-mux-off");

    // 3. VLESS + REALITY
    let reality = parse_link(
        "vless://0f12aaaa-bbbb-cccc-dddd-eeeeffff1111@1.2.3.4:443?security=reality&pbk=GkbJMBk5Ex5m1Qf-fc3hMoPYayBJkNBCbwZABXy2jwQ&sid=ab12&fp=chrome&sni=www.microsoft.com&type=tcp#reality",
    )
    .unwrap();
    validate_config(&xray, &build_config(&ProxyTarget::Server(reality), ports, BuildOpts::default()), "vless-reality");

    // 4. Fragment chain (DPI bypass)
    let frag = parse_link(
        "vless://0f12aaaa-bbbb-cccc-dddd-eeeeffff1111@vpn.pandanet.site:443?security=tls&sni=vpn.pandanet.site&type=tcp#frag",
    )
    .unwrap();
    let frag_opts = BuildOpts { fragment: Some(FragmentOpts::default()), ..Default::default() };
    validate_config(&xray, &build_config(&ProxyTarget::Server(frag), ports, frag_opts), "fragment-chain");

    // 5. Global routing + allow LAN
    let plain = parse_link("vless://0f12aaaa-bbbb-cccc-dddd-eeeeffff1111@1.2.3.4:443?security=tls&type=tcp#plain").unwrap();
    let global = BuildOpts { routing_mode: RoutingMode::Global, allow_lan: true, ..Default::default() };
    validate_config(&xray, &build_config(&ProxyTarget::Server(plain.clone()), ports, global), "global-allowlan");

    // 6. Rule mode + block ads (needs geosite assets next to the xray binary)
    let ads = BuildOpts { block_ads: true, ..Default::default() };
    validate_config(&xray, &build_config(&ProxyTarget::Server(plain.clone()), ports, ads), "rule-blockads");

    // 7. DNS protection on (default)
    validate_config(&xray, &build_config(&ProxyTarget::Server(plain.clone()), ports, BuildOpts::default()), "dns-protect");

    // 8. TCP Fast Open
    let tfo = BuildOpts { tcp_fast_open: true, ..Default::default() };
    validate_config(&xray, &build_config(&ProxyTarget::Server(plain), ports, tfo), "tcp-fast-open");

    // 9. Lightweight (URL-test instance, no stats)
    let light = BuildOpts { with_stats: false, ..Default::default() };
    validate_config(
        &xray,
        &build_config(&ProxyTarget::Server(vision), CorePorts { socks: 21908, http: 0, api: 0 }, light),
        "lightweight-urltest",
    );

    println!("ALL CONFIG VARIANTS VALIDATED BY REAL XRAY");
}

// ---------------------------------------------------------------------
// v1.2: THE money test — VLESS + TLS + xtls-rprx-vision end to end with a
// real TLS server. Servers that require Vision reject clients that omit the
// flow, so this test fails on the pre-fix generator.
// ---------------------------------------------------------------------

#[test]
fn vision_flow_e2e_with_real_tls() {
    let Some(xray) = find_xray() else {
        eprintln!("SKIP: no xray binary found (set PANDANET_XRAY_BIN)");
        return;
    };
    if !have_internet() {
        eprintln!("SKIP: no direct internet access for the real-tunnel test");
        return;
    }

    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let cert = fixtures.join("cert.pem");
    let key = fixtures.join("key.pem");
    assert!(cert.is_file() && key.is_file(), "test fixtures missing");

    // VLESS + TLS + vision server on 20444
    let uuid = "0f12aaaa-bbbb-cccc-dddd-eeeeffff1111";
    let server_dir = temp_dir("vision-server");
    let server_conf = server_dir.join("server.json");
    std::fs::write(
        &server_conf,
        serde_json::to_vec(&build_test_server_config_tls(
            20444,
            uuid,
            "xtls-rprx-vision",
            cert.to_str().unwrap(),
            key.to_str().unwrap(),
        ))
        .unwrap(),
    )
    .unwrap();
    let server = spawn_xray(&xray, &server_conf, &server_dir.join("server.log")).expect("spawn vision server");
    std::thread::sleep(Duration::from_millis(700));
    assert!(server.is_alive(), "vision server should stay alive");

    // client with flow in the link (allowInsecure=1 in the link exercises
    // the auto-pin path against the self-signed fixture certificate)
    let link = format!(
        "vless://{}@127.0.0.1:20444?security=tls&sni=127.0.0.1&type=tcp&flow=xtls-rprx-vision&fp=chrome&allowInsecure=1#vision-e2e",
        uuid
    );
    let cfg = parse_link(&link).expect("parse vision link");
    let mut opts = BuildOpts::default();
    certpin::prepare_tls_mode(&cfg, &mut opts);
    assert!(opts.pinned_cert_sha256.is_some(), "self-signed fixture cert must be auto-pinned");
    let client_dir = temp_dir("vision-client");
    let client_conf = client_dir.join("client.json");
    let ports = CorePorts { socks: 20818, http: 20819, api: 25491 };
    let conf = build_config(&ProxyTarget::Server(cfg), ports, opts);
    std::fs::write(&client_conf, serde_json::to_vec(&conf).unwrap()).unwrap();
    let client = spawn_xray(&xray, &client_conf, &client_dir.join("client.log")).expect("spawn vision client");
    std::thread::sleep(Duration::from_millis(900));
    assert!(client.is_alive(), "vision client should stay alive");

    // REAL fetch through the tunnel — public target, so the private-IP
    // bypass rule cannot steal it: the request must traverse
    // VLESS + TLS + Vision + auto-pin end to end.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let fetched = rt.block_on(async {
        let proxy = reqwest::Proxy::all("socks5h://127.0.0.1:20818").unwrap();
        let c = reqwest::Client::builder().proxy(proxy).timeout(Duration::from_secs(20)).build().unwrap();
        c.get("https://www.gstatic.com/generate_204").send().await
    });
    match fetched {
        Ok(resp) => {
            let status = resp.status();
            println!("vision tunnel fetch status={}", status.as_u16());
            assert_eq!(status.as_u16(), 204, "vision tunnel should carry real traffic");
        }
        Err(e) => panic!(
            "VISION FLOW E2E FAILED: {e}\n--- client log ---\n{}\n--- server log ---\n{}",
            std::fs::read_to_string(client_dir.join("client.log")).unwrap_or_default(),
            std::fs::read_to_string(server_dir.join("server.log")).unwrap_or_default()
        ),
    }

    // real URL test through this tunnel (the latency metric)
    let ms = rt
        .block_on(async { latency::url_test("https://www.gstatic.com/generate_204", 20818, Duration::from_secs(10)).await })
        .expect("url test through vision tunnel");
    println!("url_test through vision tunnel: {}ms", ms);
    assert!(ms < 5000);

    client.kill();
    server.kill();
    println!("VISION FLOW E2E PASSED (flow correctly emitted end-to-end)");
}

/// Public connectivity check — the "real tunnel" tests below push actual
/// internet traffic through the VLESS tunnel (a loopback origin would be
/// stolen by the client's private-IP bypass rule and never exercise the
/// tunnel at all).
fn have_internet() -> bool {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(6),
            latency::url_test_direct("https://www.gstatic.com/generate_204", Duration::from_secs(5)),
        )
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
    })
}

// ---------------------------------------------------------------------
// v1.3: THE user-scenario test — the "free net" / NetMod-style config:
// a VLESS server with a SELF-SIGNED certificate behind a spoofed SNI
// (sni=www.microsoft.com). Xray v26 removed allowInsecure, so strict
// verification hard-fails — exactly why the same link worked in NetMod
// (skip-verify) but not in PandaNet. prepare_tls_mode must auto-pin the
// REAL server certificate and the tunnel must carry real traffic.
// ---------------------------------------------------------------------

#[test]
fn freenet_selfsigned_autopin_e2e() {
    let Some(xray) = find_xray() else {
        eprintln!("SKIP: no xray binary found (set PANDANET_XRAY_BIN)");
        return;
    };
    if !have_internet() {
        eprintln!("SKIP: no direct internet access for the real-tunnel test");
        return;
    }

    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let cert = fixtures.join("cert.pem");
    let key = fixtures.join("key.pem");
    assert!(cert.is_file() && key.is_file(), "test fixtures missing");

    let uuid = "0f12aaaa-bbbb-cccc-dddd-eeeeffff1111";
    let sport = 20446;

    // server: VLESS + TLS with a SELF-SIGNED certificate (CN=127.0.0.1)
    let server_dir = temp_dir("freenet-server");
    let server_conf = server_dir.join("server.json");
    std::fs::write(
        &server_conf,
        serde_json::to_vec(&build_test_server_config_tls(
            sport,
            uuid,
            "",
            cert.to_str().unwrap(),
            key.to_str().unwrap(),
        ))
        .unwrap(),
    )
    .unwrap();
    let server = spawn_xray(&xray, &server_conf, &server_dir.join("server.log")).expect("spawn freenet server");
    std::thread::sleep(Duration::from_millis(700));
    assert!(server.is_alive(), "freenet server should stay alive");

    // client: the user's actual link shape — spoofed SNI, NO allowInsecure.
    // Strict verification MUST fail here (self-signed + wrong name).
    let link = format!(
        "vless://{}@127.0.0.1:{}?security=tls&sni=www.microsoft.com&type=tcp&encryption=none&flow=none&fp=chrome#Panda-Main",
        uuid, sport
    );
    let cfg = parse_link(&link).expect("parse freenet link");
    assert_eq!(cfg.sni.as_deref(), Some("www.microsoft.com"));
    assert!(!cfg.meta.allow_insecure, "link must not carry allowInsecure");

    // the fix: auto-pin kicks in because strict verification fails
    let mut opts = BuildOpts::default();
    certpin::prepare_tls_mode(&cfg, &mut opts);
    assert!(
        opts.pinned_cert_sha256.is_some(),
        "auto-pin must fetch + pin the real server certificate"
    );

    let ports = CorePorts { socks: 20828, http: 0, api: 0 };
    let pin = opts.pinned_cert_sha256.clone().unwrap();
    let conf = build_config(&ProxyTarget::Server(cfg), ports, BuildOpts { with_stats: false, ..opts });
    assert_eq!(
        conf["outbounds"][0]["streamSettings"]["tlsSettings"]["pinnedPeerCertSha256"],
        serde_json::json!(pin),
        "the pin must land in the generated xray config"
    );

    let client_dir = temp_dir("freenet-client");
    let client_conf = client_dir.join("client.json");
    std::fs::write(&client_conf, serde_json::to_vec(&conf).unwrap()).unwrap();
    let client = spawn_xray(&xray, &client_conf, &client_dir.join("client.log")).expect("spawn freenet client");
    std::thread::sleep(Duration::from_millis(900));
    assert!(client.is_alive(), "freenet client should stay alive: see log");

    // REAL traffic through the tunnel (public target — private bypass
    // must NOT steal it; it has to traverse VLESS+TLS+pin)
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ms = rt
        .block_on(async { latency::url_test("https://www.gstatic.com/generate_204", ports.socks, Duration::from_secs(15)).await })
        .unwrap_or_else(|e| {
            panic!(
                "FREENET AUTO-PIN E2E FAILED (this is the user's exact scenario): {e}\n--- client log ---\n{}\n--- server log ---\n{}",
                std::fs::read_to_string(client_dir.join("client.log")).unwrap_or_default(),
                std::fs::read_to_string(server_dir.join("server.log")).unwrap_or_default()
            )
        });
    println!("freenet auto-pin tunnel latency: {}ms", ms);
    assert!(ms < 15000);

    client.kill();
    server.kill();
    println!("FREENET AUTO-PIN E2E PASSED (self-signed + spoofed SNI + auto-pinned, real traffic)");
}

// ---------------------------------------------------------------------
// v1.3: valid public certificates must stay STRICT (no pin) — probe a
// real HTTPS host through prepare_tls_mode with a config pointing at it.
// ---------------------------------------------------------------------

#[test]
fn valid_public_cert_stays_strict() {
    if !have_internet() {
        eprintln!("SKIP: no direct internet access");
        return;
    }
    // www.microsoft.com:443 has a valid public certificate
    let cfg = parse_link("vless://u@www.microsoft.com:443?security=tls&sni=www.microsoft.com&type=tcp#strict")
        .expect("parse");
    let mut opts = BuildOpts::default();
    certpin::prepare_tls_mode(&cfg, &mut opts);
    assert!(
        opts.pinned_cert_sha256.is_none(),
        "valid public certificate must keep strict verification (no pin)"
    );
}

// ---------------------------------------------------------------------
// v1.3.1: THE REAL USER SERVER test — the exact link the user pastes
// (from their NetMod setup): VLESS over TCP+TLS at 104.64.213.182:443
// (= vpn.pandanet.site) with a spoofed SNI (www.microsoft.com) while the
// server serves a Let's Encrypt cert for vpn.pandanet.site. Strict
// verification must fail -> auto-pin must kick in -> the REAL tunnel
// must carry REAL traffic through the REAL public server.
// Opt-in (hits the user's production server): PANDANET_REAL_E2E=1
// ---------------------------------------------------------------------

#[test]
fn real_user_server_e2e() {
    if std::env::var("PANDANET_REAL_E2E").ok().as_deref() != Some("1") {
        eprintln!("SKIP: set PANDANET_REAL_E2E=1 to hit the real server");
        return;
    }
    let Some(xray) = find_xray() else {
        eprintln!("SKIP: no xray binary found (set PANDANET_XRAY_BIN)");
        return;
    };
    if !have_internet() {
        eprintln!("SKIP: no direct internet access");
        return;
    }

    // 1. the user's exact link, including the non-standard `sip` param
    //    (ignored) — must parse cleanly.
    let link = "vless://083ebc2a-0f2d-4fc1-8ce9-9e26a3a7b70b@104.64.213.182:443/?encryption=none&flow=none&security=tls&sni=www.microsoft.com&sip=h2&type=tcp&headerType=none#Panda-Main%20(Zoom)-Me";
    let cfg = parse_link(link).expect("user's exact link must parse");
    assert_eq!(cfg.host, "104.64.213.182");
    assert_eq!(cfg.port, 443);
    assert_eq!(cfg.security, "tls");
    assert_eq!(cfg.sni.as_deref(), Some("www.microsoft.com"));
    assert_eq!(cfg.network, "tcp");
    assert_eq!(cfg.name, "Panda-Main (Zoom)-Me");

    // 2. the same link split across two lines (how it arrived in the
    //    user's paste) must still import.
    let split = "vless://083ebc2a-0f2d-4fc1-8ce9-9e26a3a7b70b@104.64.213.182:443/?encryption=none&flow=none&security=tls&sni=www.microsoft.com&s\nip=h2&type=tcp&headerType=none#Panda-Main%20(Zoom)-Me";
    let joined = pandanet_core::link::parse_links(split);
    assert_eq!(joined.len(), 1, "split link must still import as ONE config");
    assert_eq!(joined[0].name, "Panda-Main (Zoom)-Me");

    // 3. auto-pin: cert is CN=vpn.pandanet.site but serverName is
    //    www.microsoft.com -> strict fails -> pin the real cert.
    let mut opts = BuildOpts::default();
    certpin::prepare_tls_mode(&cfg, &mut opts);
    assert!(
        opts.pinned_cert_sha256.is_some(),
        "SNI-mismatched cert must be auto-pinned"
    );

    // 4. full tunnel through the REAL server with the REAL xray core.
    let ports = CorePorts { socks: 20838, http: 0, api: 0 };
    let conf = build_config(&ProxyTarget::Server(cfg), ports, BuildOpts { with_stats: false, ..opts });
    let dir = temp_dir("realuser-client");
    let conf_path = dir.join("client.json");
    std::fs::write(&conf_path, serde_json::to_vec(&conf).unwrap()).unwrap();
    let client = spawn_xray(&xray, &conf_path, &dir.join("client.log")).expect("spawn real-server client");
    std::thread::sleep(Duration::from_millis(1000));
    assert!(client.is_alive(), "client core died — see client.log");

    let rt = tokio::runtime::Runtime::new().unwrap();
    let ms = rt
        .block_on(async { latency::url_test("https://www.gstatic.com/generate_204", ports.socks, Duration::from_secs(20)).await })
        .unwrap_or_else(|e| {
            panic!(
                "REAL USER SERVER E2E FAILED (the user's exact scenario): {e}\n--- client log ---\n{}",
                std::fs::read_to_string(dir.join("client.log")).unwrap_or_default()
            )
        });
    println!("real user server tunnel latency: {}ms", ms);
    client.kill();
    println!("REAL USER SERVER E2E PASSED");
}

#[test]
fn urltest_module_e2e() {
    let Some(xray) = find_xray() else {
        eprintln!("SKIP: no xray binary found (set PANDANET_XRAY_BIN)");
        return;
    };

    let origin_port = 18082;
    let _origin = spawn_http_server(origin_port, 256 * 1024);

    let uuid = "0f12aaaa-bbbb-cccc-dddd-eeeeffff1111";
    let server_dir = temp_dir("urltest-server");
    let server_conf = server_dir.join("server.json");
    std::fs::write(&server_conf, serde_json::to_vec(&build_test_server_config(20445, uuid)).unwrap()).unwrap();
    let server = spawn_xray(&xray, &server_conf, &server_dir.join("server.log")).expect("spawn urltest server");
    std::thread::sleep(Duration::from_millis(600));
    assert!(server.is_alive());

    let link = format!("vless://{}@127.0.0.1:20445?security=none&type=tcp#urltest-target", uuid);
    let cfg = parse_link(&link).unwrap();
    let test_url = format!("http://127.0.0.1:{}/big.bin", origin_port);
    let outcome = urltest::test_server(&xray, &cfg, BuildOpts::default(), &test_url)
        .expect("per-config URL test should succeed");
    println!("urltest::test_server measured {}ms", outcome.latency_ms());
    assert!(outcome.latency_ms() < 5000);

    server.kill();
    println!("URLTEST MODULE E2E PASSED");
}

// ---------------------------------------------------------------------
// v1.4 VPN (TUN) layer: the generated sing-box config must pass the
// REAL `sing-box check` validation. This is the exact config the app
// writes on every VPN-mode connect (server IPs excluded so the tunnel
// never routes its own uplink into itself).
// ---------------------------------------------------------------------

fn find_singbox() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PANDANET_SBOX_BIN") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let candidates = [
        "/home/z/my-project/work/engines/sing-box",
        "/usr/local/bin/sing-box",
        "/usr/bin/sing-box",
        "sing-box",
    ];
    for c in candidates {
        if let Ok(out) = Command::new(c).arg("version").output() {
            if out.status.success() {
                return Some(PathBuf::from(c));
            }
        }
    }
    None
}

#[test]
fn singbox_tun_config_passes_real_validation() {
    let Some(sbox) = find_singbox() else {
        eprintln!("SKIP: no sing-box binary found (set PANDANET_SBOX_BIN)");
        return;
    };

    // the user's real server shape: IP host (104.64.213.182) → excluded
    let ips = pandanet_core::tunmode::resolve_server_ips("104.64.213.182");
    assert_eq!(ips.len(), 1, "IP host resolves to itself");

    for (strict, name) in [(true, "strict"), (false, "non-strict")] {
        let conf = pandanet_core::tunmode::build_singbox_config(
            &ips,
            10808,
            &pandanet_core::tunmode::TunOpts { strict_route: strict, ..Default::default() },
        );
        let dir = temp_dir(&format!("sbox-{name}"));
        let path = dir.join("sing-box.json");
        std::fs::write(&path, serde_json::to_vec_pretty(&conf).unwrap()).unwrap();

        let out = Command::new(&sbox)
            .args(["check", "-c"])
            .arg(&path)
            .output()
            .expect("run sing-box check");
        assert!(
            out.status.success(),
            "sing-box check failed for {name} config:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    // v2.0.1: the restricted-server DNS fallback must also validate
    let conf = pandanet_core::tunmode::build_singbox_config(
        &ips,
        10808,
        &pandanet_core::tunmode::TunOpts {
            dns_mode: "local".into(),
            dns_ip: "8.8.8.8".into(),
            ..Default::default()
        },
    );
    let dir = temp_dir("sbox-localdns");
    let path = dir.join("sing-box.json");
    std::fs::write(&path, serde_json::to_vec_pretty(&conf).unwrap()).unwrap();
    let out = Command::new(&sbox).args(["check", "-c"]).arg(&path).output().expect("run sing-box check");
    assert!(
        out.status.success(),
        "sing-box check failed for local-dns config:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    println!("SING-BOX TUN CONFIG VALIDATION PASSED (real sing-box check, doh + local dns)");
}

#[test]
fn singbox_tun_config_domain_host_resolves_for_exclusion() {
    // A DOMAIN server host (some free-net configs use them) must resolve
    // to IPs before the TUN routes appear; those IPs are excluded. We
    // can't assert on a specific domain from CI safely, but localhost
    // always resolves — proving the resolution path itself works.
    let ips = pandanet_core::tunmode::resolve_server_ips("localhost");
    assert!(!ips.is_empty(), "localhost must resolve for route exclusion");

    let conf = pandanet_core::tunmode::build_singbox_config(
        &ips,
        10808,
        &pandanet_core::tunmode::TunOpts::default(),
    );
    let excludes = conf["inbounds"][0]["route_exclude_address"].as_array().unwrap();
    assert!(!excludes.is_empty(), "resolved IPs land in the exclusion list");
    for e in excludes {
        let s = e.as_str().unwrap();
        assert!(s.ends_with("/32") || s.ends_with("/128"), "CIDR form: {s}");
    }
}

// ---------------------------------------------------------------------
// v2.0.1: the tunnel-verification ladder
// ---------------------------------------------------------------------

#[test]
fn verification_ladder_passes_on_real_tunnel() {
    let Some(xray) = find_xray() else {
        eprintln!("SKIP: no xray binary found");
        return;
    };
    // a DIRECT outbound (freedom) behaves like a working tunnel: the
    // SOCKS handshake must pass AND a URL test through it must pass
    // (network sandbox dependent; socks part is offline-provable).
    let dir = temp_dir("ladder");
    let conf = dir.join("client.json");
    std::fs::write(
        &conf,
        serde_json::to_vec(&build_config(
            &ProxyTarget::Direct,
            CorePorts { socks: 21808, http: 21809, api: 21549 },
            BuildOpts { with_stats: false, ..Default::default() },
        ))
        .unwrap(),
    )
    .unwrap();
    let h = spawn_xray(&xray, &conf, &dir.join("xray.log")).expect("spawn xray");
    std::thread::sleep(Duration::from_millis(600));
    assert!(h.is_alive(), "xray stays up");

    // 1) raw SOCKS5 handshake: offline-provable, engine serving
    let hs = tokio::runtime::Runtime::new().unwrap();
    hs.block_on(async {
        let r = latency::socks_handshake(21808, Duration::from_secs(3)).await;
        assert!(r.is_ok(), "socks handshake on a live engine: {:?}", r.err());

        // 2) dead port must NOT handshake
        let dead = latency::socks_handshake(1, Duration::from_millis(700)).await;
        assert!(dead.is_err(), "nothing listens on port 1");

        // 3) full ladder on the live direct tunnel
        let out = latency::verify_tunnel(
            "https://www.gstatic.com/generate_204",
            None,
            21808,
            Duration::from_secs(8),
        )
        .await;
        assert!(out.socks_alive, "ladder sees the SOCKS inbound alive");
        // url_verified depends on sandbox egress; both outcomes are valid
        // as long as socks_alive is true and the fields are consistent
        if out.url_verified {
            assert!(out.latency_ms.is_some());
            assert!(out.via.is_some());
        } else {
            assert!(out.latency_ms.is_none());
        }
    });
    h.kill();
}

#[test]
fn verification_ladder_rejects_dead_engine() {
    // nothing on this port: every part of the ladder must fail
    let hs = tokio::runtime::Runtime::new().unwrap();
    hs.block_on(async {
        let out = latency::verify_tunnel(
            "https://www.gstatic.com/generate_204",
            None,
            21899,
            Duration::from_millis(1500),
        )
        .await;
        assert!(!out.url_verified, "no engine -> no URL verification");
        assert!(!out.socks_alive, "no engine -> no SOCKS handshake");
        assert!(!out.verified(), "VerifyOutcome::verified is false");
    });
}
