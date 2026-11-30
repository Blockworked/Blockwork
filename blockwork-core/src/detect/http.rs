//! A detector running as a separate local service, so no model runtime has
//! to ship inside Blockwork. Each frame is POSTed as a PNG; the reply lists
//! boxes in that image's pixels:
//!
//! ```json
//! [{"x": 40, "y": 20, "w": 64, "h": 128, "label": "player", "score": 0.87}]
//! ```
//!
//! `{"detections": [...]}` works too, as do `width`/`height`, corner pairs
//! `x1,y1,x2,y2`, `class`/`name` for the label and `confidence` for the score.
//! Only loopback addresses are accepted, so captures never leave the machine.

use super::{Detection, Detector};
use crate::screen::Image;
use serde_json::Value as Json;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

const LEGACY_TIMEOUT: Duration = Duration::from_secs(30);

pub struct HttpDetector {
    url: String,
}

impl HttpDetector {
    pub fn new(url: &str) -> Result<HttpDetector, String> {
        let url = url.trim();
        if url.is_empty() {
            return Err("no detector given (start a local detector and enter its URL)".into());
        }
        let uri: Uri = url
            .parse()
            .map_err(|_| format!("'{url}' isn't a detector URL"))?;
        if !matches!(uri.scheme_str(), Some("http" | "https")) {
            return Err(format!(
                "'{url}' isn't a detector URL (use http:// or https://)"
            ));
        }
        let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
        if !is_loopback(host) {
            return Err(format!(
                "the detector must run on this computer (localhost), not {host}"
            ));
        }
        Ok(HttpDetector {
            url: url.to_string(),
        })
    }
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[derive(Debug)]
struct LoopbackResolver;

impl Resolver for LoopbackResolver {
    fn resolve(
        &self,
        uri: &Uri,
        _: &ureq::config::Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let host = uri
            .host()
            .ok_or(ureq::Error::HostNotFound)?
            .trim_matches(['[', ']']);
        let port = uri
            .port_u16()
            .unwrap_or(if uri.scheme_str() == Some("https") {
                443
            } else {
                80
            });
        let mut addresses = self.empty();
        if host.eq_ignore_ascii_case("localhost") {
            addresses.push(SocketAddr::new(Ipv6Addr::LOCALHOST.into(), port));
            addresses.push(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port));
        } else {
            let address = host
                .parse::<IpAddr>()
                .ok()
                .filter(IpAddr::is_loopback)
                .ok_or(ureq::Error::HostNotFound)?;
            addresses.push(SocketAddr::new(address, port));
        }
        Ok(addresses)
    }
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .user_agent(concat!("Blockwork/", env!("CARGO_PKG_VERSION")))
            .build();
        ureq::Agent::with_parts(config, DefaultConnector::default(), LoopbackResolver)
    })
}

impl Detector for HttpDetector {
    fn detect(&self, image: &Image) -> Result<Vec<Detection>, String> {
        self.detect_until(image, Instant::now() + LEGACY_TIMEOUT)
    }

    fn detect_until(&self, image: &Image, deadline: Instant) -> Result<Vec<Detection>, String> {
        let deadline_error = "HTTP detector deadline exceeded";
        if Instant::now() >= deadline {
            return Err(deadline_error.into());
        }
        let png = image.to_png()?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(deadline_error.into());
        }
        let mut response = agent()
            .post(&self.url)
            .header("Content-Type", "image/png")
            .config()
            .timeout_global(Some(remaining))
            .build()
            .send(png)
            .map_err(|error| format!("Detector POST failed: {error}"))?;
        if !response.status().is_success() {
            return Err(format!("Detector returned HTTP {}", response.status()));
        }
        let reply = response
            .body_mut()
            .read_to_string()
            .map_err(|error| error.to_string())?;
        parse(&reply)
    }
}

/// Reads a detector's reply; see the module docs for the accepted shapes.
pub fn parse(reply: &str) -> Result<Vec<Detection>, String> {
    let root: Json =
        serde_json::from_str(reply).map_err(|e| format!("the detector's reply isn't JSON: {e}"))?;
    let items = match &root {
        Json::Array(items) => items,
        Json::Object(map) => match ["detections", "predictions", "boxes"]
            .iter()
            .find_map(|k| map.get(*k))
        {
            Some(Json::Array(items)) => items,
            _ => return Err("the detector's reply has no list of detections".into()),
        },
        _ => return Err("the detector's reply has no list of detections".into()),
    };
    items.iter().map(one).collect()
}

fn one(item: &Json) -> Result<Detection, String> {
    let num = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| item.get(*k).and_then(Json::as_f64))
    };
    let (x, y, w, h) = match (
        num(&["x"]),
        num(&["y"]),
        num(&["w", "width"]),
        num(&["h", "height"]),
    ) {
        (Some(x), Some(y), Some(w), Some(h)) => (x, y, w, h),
        _ => match (num(&["x1"]), num(&["y1"]), num(&["x2"]), num(&["y2"])) {
            (Some(x1), Some(y1), Some(x2), Some(y2)) => {
                (x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs())
            }
            _ => return Err(format!("a detection has no box: {item}")),
        },
    };
    let label = ["label", "class", "name"]
        .iter()
        .find_map(|k| match item.get(*k) {
            Some(Json::String(s)) => Some(s.clone()),
            Some(Json::Number(n)) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_default();
    let score = num(&["score", "confidence"]).unwrap_or(1.0);
    // Some detectors report percentages.
    let score = if score > 1.0 { score / 100.0 } else { score };
    Ok(Detection {
        x,
        y,
        w,
        h,
        label,
        score: score.clamp(0.0, 1.0),
        id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn only_local_urls_are_accepted() {
        for ok in [
            "http://127.0.0.1:8765/detect",
            "http://localhost:9000",
            "https://[::1]:1/x",
            "http://127.4.5.6/",
        ] {
            assert!(HttpDetector::new(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "mc-player-320-v1",
            "http://example.com/detect",
            "http://192.168.1.4:8765",
            "ftp://127.0.0.1/",
        ] {
            assert!(HttpDetector::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn posts_the_frame_as_png_and_reads_the_reply() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let (mut length, mut content_type) = (0, String::new());
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let lower = line.trim().to_ascii_lowercase();
                if lower.is_empty() {
                    break;
                }
                if let Some(v) = lower.strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                if let Some(v) = lower.strip_prefix("content-type:") {
                    content_type = v.trim().to_string();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let reply = r#"{"detections": [{"x": 1, "y": 2, "w": 3, "h": 4, "label": "player", "score": 0.5}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
            reader.get_mut().write_all(response.as_bytes()).unwrap();
            (content_type, body)
        });
        let detector = HttpDetector::new(&format!("http://127.0.0.1:{port}/detect")).unwrap();
        let found = detector.detect(&Image::new(8, 6)).unwrap();
        assert_eq!(
            found,
            vec![Detection {
                x: 1.0,
                y: 2.0,
                w: 3.0,
                h: 4.0,
                label: "player".into(),
                score: 0.5,
                id: None
            }]
        );
        let (content_type, body) = server.join().unwrap();
        assert_eq!(content_type, "image/png");
        assert_eq!(
            Image::from_png(&body).map(|i| (i.width, i.height)),
            Ok((8, 6))
        );
    }

    fn read_request(stream: TcpStream) -> TcpStream {
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut size = 0;
        loop {
            let mut line = String::new();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            let line = line.trim().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.strip_prefix("content-length:") {
                size = value.trim().parse().unwrap();
            }
        }
        let mut png = vec![0; size];
        reader.read_exact(&mut png).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        reader.into_inner()
    }

    #[test]
    fn a_detector_redirect_cannot_forward_the_frame() {
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let redirected = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = first.local_addr().unwrap();
        let destination = redirected.local_addr().unwrap();
        let client = HttpDetector::new(&format!("http://{address}/detect")).unwrap();
        let thread = std::thread::spawn(move || {
            let (stream, _) = first.accept().unwrap();
            let mut stream = read_request(stream);
            write!(stream, "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{destination}/other\r\nContent-Length: 0\r\n\r\n").unwrap();
        });
        let outcome =
            client.detect_until(&Image::new(2, 2), Instant::now() + Duration::from_secs(1));
        thread.join().unwrap();
        assert!(outcome.unwrap_err().contains("307"));
        redirected.set_nonblocking(true).unwrap();
        assert_eq!(
            redirected.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn a_silent_detector_connection_releases_at_the_requested_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = HttpDetector::new(&format!(
            "http://localhost:{}/detect",
            listener.local_addr().unwrap().port()
        ))
        .unwrap();
        let (received, started_request) = std::sync::mpsc::channel();
        let (release, waiting) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _stream = read_request(stream);
            received.send(()).unwrap();
            let _ = waiting.recv_timeout(Duration::from_secs(1));
        });
        let started = Instant::now();
        let error = client
            .detect_until(&Image::new(2, 2), started + Duration::from_millis(150))
            .unwrap_err();
        let elapsed = started.elapsed();
        let _ = release.send(());
        server.join().unwrap();
        assert!(started_request.try_recv().is_ok());
        assert!(elapsed < Duration::from_millis(350), "{elapsed:?}: {error}");
    }

    /// Against a running `examples/detector/detector.py --color ff0000`; run
    /// by hand with `--ignored` (URL from `BLOCKWORK_TEST_DETECTOR` if set).
    #[test]
    #[ignore]
    fn finds_a_red_square_with_the_example_detector() {
        let url = std::env::var("BLOCKWORK_TEST_DETECTOR")
            .unwrap_or("http://127.0.0.1:8765/detect".into());
        let mut image = Image::new(320, 200);
        for y in 60..100 {
            for x in 200..240 {
                let i = (y * 320 + x) * 4;
                image.rgba[i..i + 3].copy_from_slice(&[255, 0, 0]);
            }
        }
        let found = HttpDetector::new(&url).unwrap().detect(&image).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].center(), (220.0, 80.0));
    }

    #[test]
    fn replies_parse_in_every_supported_shape() {
        let want = Detection {
            x: 40.0,
            y: 20.0,
            w: 64.0,
            h: 128.0,
            label: "player".into(),
            score: 0.87,
            id: None,
        };
        let plain = r#"[{"x": 40, "y": 20, "w": 64, "h": 128, "label": "player", "score": 0.87}]"#;
        assert_eq!(parse(plain), Ok(vec![want.clone()]));
        let wrapped = r#"{"detections": [{"x": 40, "y": 20, "width": 64, "height": 128, "class": "player", "confidence": 87}]}"#;
        assert_eq!(parse(wrapped), Ok(vec![want.clone()]));
        let corners = r#"{"predictions": [{"x1": 104, "y1": 148, "x2": 40, "y2": 20, "name": "player", "score": 0.87}]}"#;
        assert_eq!(parse(corners), Ok(vec![want]));
        assert_eq!(parse("[]"), Ok(vec![]));
        assert!(parse("nope").is_err());
        assert!(parse(r#"{"other": 1}"#).is_err());
        assert!(parse(r#"[{"x": 1}]"#).is_err());
    }
}
