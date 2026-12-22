//! Turns what was typed in the address bar into a URL.
use url::{Host, Url};

/// A search engine. All of these take the query as `q`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    #[serde(skip)]
    url: &'static str,
}

/// The first one is the default. Each needs a logo in `crates/aurel/ui/engines`.
pub const ENGINES: [Engine; 5] = [
    Engine { id: "google", name: "Google", url: "https://www.google.com/search" },
    Engine { id: "bing", name: "Bing", url: "https://www.bing.com/search" },
    Engine { id: "duckduckgo", name: "DuckDuckGo", url: "https://duckduckgo.com/" },
    Engine { id: "brave", name: "Brave Search", url: "https://search.brave.com/search" },
    Engine { id: "ecosia", name: "Ecosia", url: "https://www.ecosia.org/search" },
];

/// The engine with this id, or the default.
pub fn engine(id: &str) -> Engine {
    ENGINES.into_iter().find(|e| e.id == id).unwrap_or(ENGINES[0])
}

/// Returns a URL to load, or `None` for empty input.
pub fn resolve(input: &str, engine: Engine) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    if let Ok(url) = Url::parse(input) {
        // "localhost:3000" parses as scheme "localhost", so only known schemes count.
        // javascript: and data: are searched instead of run, as pasting them is a known attack.
        if matches!(url.scheme(), "http" | "https" | "file") || input == "about:blank" {
            return Some(url.into());
        }
    }
    if !input.contains(char::is_whitespace)
        && let Ok(url) = Url::parse(&format!("https://{input}"))
        && url.username().is_empty()
    {
        let local = match url.host() {
            Some(Host::Domain(d)) if d == "localhost" || d.ends_with(".localhost") => Some(true),
            Some(Host::Domain(d)) if d.trim_end_matches('.').contains('.') => Some(false),
            // "42" and "1.5" also parse as IPv4, so require the dotted form to have been typed.
            Some(Host::Ipv4(ip)) if input.starts_with(&ip.to_string()) => Some(ip.is_loopback() || ip.is_private()),
            Some(Host::Ipv6(ip)) => Some(ip.is_loopback()),
            _ => None,
        };
        match local {
            Some(true) => return Some(format!("http://{input}")),
            Some(false) => return Some(url.into()),
            None => {}
        }
    }
    Some(Url::parse_with_params(engine.url, [("q", input)]).expect("valid search URL").into())
}

#[cfg(test)]
mod tests {
    use super::{ENGINES, engine, resolve};

    #[test]
    fn urls_and_searches() {
        for (input, want) in [
            ("example.com", "https://example.com/"),
            (" https://a.b/c?d=e ", "https://a.b/c?d=e"),
            ("http://a.b", "http://a.b/"),
            ("localhost:3000/x", "http://localhost:3000/x"),
            ("127.0.0.1:8080", "http://127.0.0.1:8080"),
            ("8.8.8.8", "https://8.8.8.8/"),
            ("about:blank", "about:blank"),
            ("rust cef", "https://www.google.com/search?q=rust+cef"),
            ("rust", "https://www.google.com/search?q=rust"),
            ("42", "https://www.google.com/search?q=42"),
            ("1.5", "https://www.google.com/search?q=1.5"),
            ("a&b=c", "https://www.google.com/search?q=a%26b%3Dc"),
            ("me@example.com", "https://www.google.com/search?q=me%40example.com"),
            ("javascript:alert(1)", "https://www.google.com/search?q=javascript%3Aalert%281%29"),
        ] {
            assert_eq!(resolve(input, ENGINES[0]).as_deref(), Some(want), "{input}");
        }
        assert_eq!(resolve("  ", ENGINES[0]), None);
        assert_eq!(resolve("a b", engine("duckduckgo")).as_deref(), Some("https://duckduckgo.com/?q=a+b"));
        assert_eq!(engine("gone"), ENGINES[0]);
    }
}
