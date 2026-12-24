use crate::config::Config;
use crate::http::Http;
use crate::registry::ResolvedProvider;
use scraper::{Html, Selector};

const UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:109.0) Gecko/20100101 Firefox/115.0";

pub fn backend_string(config: &Config) -> String {
    if config.no_search {
        return "off".to_string();
    }
    match config.search_backend.as_str() {
        "auto" => {
            if config.provider == "gemini"
                && std::env::var("GEMINI_API_KEY")
                    .map(|k| !k.is_empty())
                    .unwrap_or(false)
            {
                "gemini".to_string()
            } else {
                "ddg".to_string()
            }
        }
        "gemini" | "ddg" | "off" => config.search_backend.clone(),
        _ => "ddg".to_string(),
    }
}

pub fn web_search(
    config: &Config,
    resolved: &ResolvedProvider,
    query: &str,
    backend: &str,
) -> Option<String> {
    if backend == "off" {
        return None;
    }
    web_search_with(config, resolved, query, backend, config.curl_max_time)
}

pub fn web_search_with(
    config: &Config,
    resolved: &ResolvedProvider,
    query: &str,
    backend: &str,
    max_time: u64,
) -> Option<String> {
    if backend == "off" {
        return None;
    }
    let http = Http::new(max_time, 0).ok()?;
    let result = match backend {
        "gemini" => crate::provider::gemini::grounded_search(
            &http,
            resolved,
            query,
            config.answer_max_tokens,
        )
        .ok()
        .or_else(|| scrape_fallback(&http, config, query)),
        "ddg" => scrape_fallback(&http, config, query),
        _ => {
            eprintln!(
                "bash-ai: Warning: Unknown BASH_AI_SEARCH_BACKEND '{}' (use auto, gemini, ddg, or off)",
                backend
            );
            scrape_fallback(&http, config, query)
        }
    };
    result.filter(|s| !s.is_empty())
}

fn scrape_fallback(http: &Http, config: &Config, query: &str) -> Option<String> {
    ddg(http, config, query).or_else(|| bing(http, config, query))
}

fn clean_text(s: &str) -> String {
    let no_tags = regex::Regex::new(r"<[^>]+>").unwrap().replace_all(s, "");
    let no_entities = no_tags
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#0*39;", "'")
        .replace("&#x27;", "'")
        .replace("&#x2F;", "/");
    regex::Regex::new(r"\s+")
        .unwrap()
        .replace_all(&no_entities, " ")
        .trim()
        .to_string()
}

fn decode_uddg(href: &str) -> String {
    if let Some(idx) = href.find("uddg=") {
        let val = href[idx + 5..].split('&').next().unwrap_or("");
        let decoded = url::form_urlencoded::parse(format!("u={val}").as_bytes())
            .next()
            .map(|(_, v)| v.into_owned())
            .unwrap_or_else(|| val.to_string());
        return decoded;
    }
    href.to_string()
}

fn format_results(header: &str, items: &[(String, String, String)]) -> String {
    let mut out = format!("{header}\n\n");
    for (i, (title, url, snip)) in items.iter().enumerate() {
        out.push_str(&format!("{i}. {title}\n   {url}\n   {snip}\n"));
    }
    out
}

fn ddg(http: &Http, config: &Config, query: &str) -> Option<String> {
    let url = "https://html.duckduckgo.com/html/";
    let params = [
        ("q", query.to_string()),
        ("kl", "us-en".to_string()),
    ];
    let html = http.get_text(url, &params, Some(UA)).ok()?;
    if html.is_empty() || html.contains("anomaly") || html.contains("challenge-form") {
        return None;
    }
    let doc = Html::parse_document(&html);
    let result_sel = Selector::parse("div.result").ok()?;
    let title_sel = Selector::parse("a.result__a").ok()?;
    let snip_sel = Selector::parse("a.result__snippet").ok()?;
    let mut items = Vec::new();
    for node in doc.select(&result_sel) {
        let Some(link) = node.select(&title_sel).next() else { continue };
        let title = clean_text(&link.text().collect::<String>());
        if title.is_empty() {
            continue;
        }
        let href = link.value().attr("href").unwrap_or("").to_string();
        let snip = node
            .select(&snip_sel)
            .next()
            .map(|n| clean_text(&n.text().collect::<String>()))
            .unwrap_or_default();
        items.push((title, decode_uddg(&href), snip));
        if items.len() >= config.search_max_results.max(1) {
            break;
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(format_results("Web search results (DuckDuckGo):", &items))
}

fn decode_bing_url(href: &str) -> String {
    use base64::Engine;
    let clean = href.replace("&amp;", "&");
    for (k, v) in url::form_urlencoded::parse(clean.as_bytes()) {
        if k == "u" {
            let mut s = v.into_owned();
            let engine = base64::engine::general_purpose::STANDARD;
            if let Ok(decoded) = engine.decode(&s) {
                let text = String::from_utf8_lossy(&decoded).to_string();
                if text.starts_with("http") {
                    return text;
                }
            }
            if let Some(rest) = s.strip_prefix("a1") {
                s = rest.to_string();
                while s.len() % 4 != 0 {
                    s.push('=');
                }
                if let Ok(decoded) = engine.decode(&s) {
                    let text = String::from_utf8_lossy(&decoded).to_string();
                    if text.starts_with("http") {
                        return text;
                    }
                }
            }
        }
    }
    clean
}

fn bing(http: &Http, config: &Config, query: &str) -> Option<String> {
    let params = [
        ("q", query.to_string()),
        ("count", config.search_max_results.max(1).to_string()),
        ("mkt", "en-US".to_string()),
    ];
    let html = http
        .get_text("https://www.bing.com/search", &params, Some(UA))
        .ok()?;
    let doc = Html::parse_document(&html);
    let result_sel = Selector::parse("li.b_algo").ok()?;
    let title_sel = Selector::parse("h2 a").ok()?;
    let snip_sel = Selector::parse("p.b_lineclamp2, .b_caption p").ok()?;
    let mut items = Vec::new();
    for node in doc.select(&result_sel) {
        let Some(link) = node.select(&title_sel).next() else { continue };
        let title = clean_text(&link.text().collect::<String>());
        if title.is_empty() {
            continue;
        }
        let href = link.value().attr("href").unwrap_or("").to_string();
        let snip = node
            .select(&snip_sel)
            .next()
            .map(|n| clean_text(&n.text().collect::<String>()))
            .unwrap_or_default();
        items.push((title, decode_bing_url(&href), snip));
        if items.len() >= config.search_max_results.max(1) {
            break;
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(format_results("Web search results (Bing):", &items))
}
