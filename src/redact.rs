use regex::Regex;
use std::sync::OnceLock;

/// Scrub sensitive credentials, bearer tokens, API keys, and proxy passwords from logs/errors.
pub fn redact_secrets(input: &str) -> String {
    static RE_BEARER: OnceLock<Regex> = OnceLock::new();
    static RE_SK: OnceLock<Regex> = OnceLock::new();
    static RE_URL_AUTH: OnceLock<Regex> = OnceLock::new();
    static RE_KV: OnceLock<Regex> = OnceLock::new();

    let re_bearer = RE_BEARER.get_or_init(|| {
        Regex::new(r"(?i)(bearer\s+|basic\s+)[^\s'\x22,;]+").expect("valid bearer regex")
    });
    let re_sk = RE_SK.get_or_init(|| {
        Regex::new(r"\bsk-[A-Za-z0-9_\-]{10,}\b").expect("valid sk regex")
    });
    let re_url_auth = RE_URL_AUTH.get_or_init(|| {
        Regex::new(r"(?i)(https?|socks5h?|socks4)://[^:@\s/]+:[^@\s/]+@").expect("valid url auth regex")
    });
    let re_kv = RE_KV.get_or_init(|| {
        Regex::new(r#"(?i)("?(?:access_token|refresh_token|id_token|api_key|apikey|password|secret|authorization|code_verifier)"?\s*[:=]\s*"?)[^\s'",}&]+"#)
            .expect("valid kv regex")
    });

    let step1 = re_bearer.replace_all(input, "${1}***");
    let step2 = re_sk.replace_all(&step1, "sk-***");
    let step3 = re_url_auth.replace_all(&step2, "${1}://***:***@");
    re_kv.replace_all(&step3, "${1}***").into_owned()
}
