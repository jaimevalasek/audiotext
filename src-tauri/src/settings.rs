//! Configuration for the one external boundary the app has: the LLM endpoint.
//!
//! The accelerators, the microphone and the theme live in `state::AppSettings`
//! because they are local preferences. What is here is different in kind — it
//! decides *where the user's text goes*, so it carries its own validation, its
//! own consent record and its own revocation rule.
//!
//! Nothing in this module ever holds the API key. The key lives in the Windows
//! Credential Manager (`providers::secrets`); what is persisted here is only the
//! destination the user chose and whether they authorised it.

use crate::error::{AppError, AppResult, ErrorCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::IpAddr;

/// Clipboard snapshot ceiling. Anything above this is refused before a socket is
/// opened (AC-AAT-explain-01).
pub const SOURCE_MAX_CHARS: usize = 20_000;

/// Ceiling on what the provider may return (AC-AAT-explain-05). It matches the
/// idea text limit, because an explanation that cannot be saved is not a
/// deliverable answer.
pub const EXPLANATION_MAX_CHARS: usize = 100_000;

pub const ENDPOINT_MAX_CHARS: usize = 2_000;
pub const MODEL_MAX_CHARS: usize = 120;
pub const PROVIDER_LABEL_MAX_CHARS: usize = 60;

/// How many redirects the client will follow before giving up. Each hop is
/// re-checked against `redirect_allowed`.
pub const MAX_REDIRECTS: usize = 3;

/// The destination for `Explicar clipboard`, plus the consent attached to it.
///
/// `consent_fingerprint` is the whole revocation mechanism: consent is recorded
/// *against a specific destination*, so changing the provider, the endpoint or
/// the model makes the stored fingerprint stop matching and both the consent and
/// trusted mode lapse without anyone having to remember to clear them
/// (AC-AAT-explain-02).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LlmSettings {
    /// Free text naming the provider, shown next to the host. Never sent.
    pub provider_label: String,
    /// Full chat-completions URL, exactly as the user typed it.
    pub endpoint: String,
    pub model: String,
    /// Skip the preview on the next gestures. Only meaningful while the
    /// fingerprint still matches.
    pub trusted_mode: bool,
    pub consent_fingerprint: Option<String>,
}

impl LlmSettings {
    /// Identity of the current destination. Provider, endpoint and model all
    /// take part: a model swap on the same host is still a different place for
    /// the text to end up.
    pub fn fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        // Length-prefixed so `provider="ab", model="c"` cannot hash the same as
        // `provider="a", model="bc"`.
        for field in [
            self.provider_label.trim(),
            self.endpoint.trim(),
            self.model.trim(),
        ] {
            hasher.update(field.len().to_le_bytes());
            hasher.update(field.as_bytes());
        }
        hex::encode(hasher.finalize())
    }

    pub fn is_configured(&self) -> bool {
        !self.endpoint.trim().is_empty() && !self.model.trim().is_empty()
    }

    /// True when consent was granted for *this* destination and nothing has
    /// changed since.
    pub fn consent_granted(&self) -> bool {
        self.consent_fingerprint.as_deref() == Some(self.fingerprint().as_str())
    }

    /// Trusted mode is never read on its own: a stale flag against a changed
    /// destination must not skip the preview.
    pub fn trusted(&self) -> bool {
        self.trusted_mode && self.consent_granted()
    }

    /// Records consent for the destination as it stands right now.
    pub fn grant_consent(&mut self, remember: bool) {
        self.consent_fingerprint = Some(self.fingerprint());
        self.trusted_mode = remember;
    }

    pub fn revoke_consent(&mut self) {
        self.consent_fingerprint = None;
        self.trusted_mode = false;
    }

    /// A sentence naming where the text goes. Host and model only — the path can
    /// carry a tenant id and the label is the user's own free text, so neither
    /// is a reliable name for "the destination".
    pub fn destination(&self) -> String {
        let host = validate_endpoint(&self.endpoint)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_else(|| "destino não configurado".to_string());

        let model = self.model.trim();
        let label = self.provider_label.trim();

        match (label.is_empty(), model.is_empty()) {
            (true, true) => host,
            (true, false) => format!("{host} · {model}"),
            (false, true) => format!("{label} ({host})"),
            (false, false) => format!("{label} ({host}) · {model}"),
        }
    }

    /// Rejects a destination the app will not send to, before it is persisted.
    pub fn validate(&self) -> AppResult<()> {
        if self.provider_label.chars().count() > PROVIDER_LABEL_MAX_CHARS {
            return Err(AppError::with_message(
                ErrorCode::InvalidInput,
                "O nome do provedor é longo demais.",
            ));
        }
        let model = self.model.trim();
        if model.is_empty() || model.chars().count() > MODEL_MAX_CHARS {
            return Err(AppError::with_message(
                ErrorCode::InvalidInput,
                "Informe um modelo com até 120 caracteres.",
            ));
        }
        validate_endpoint(&self.endpoint)?;
        Ok(())
    }
}

/// The URL policy (AC-AAT-explain-06).
///
/// HTTPS anywhere; HTTP only against loopback, which is what makes a local
/// llama.cpp or Ollama usable without opening a hole for plaintext traffic to
/// leave the machine. Credentials embedded in the URL are refused outright: they
/// would end up in the persisted settings file in clear text, which is exactly
/// what the Credential Manager exists to avoid.
pub fn validate_endpoint(raw: &str) -> AppResult<reqwest::Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(ErrorCode::LlmNotConfigured));
    }
    if trimmed.chars().count() > ENDPOINT_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::LlmEndpointRejected,
            "O endereço informado é longo demais.",
        ));
    }

    let url = reqwest::Url::parse(trimmed).map_err(|_| {
        AppError::with_message(
            ErrorCode::LlmEndpointRejected,
            "O endereço informado não é uma URL válida.",
        )
    })?;

    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::with_message(
            ErrorCode::LlmEndpointRejected,
            "Não coloque usuário ou senha na URL. A chave é guardada no Gerenciador de Credenciais.",
        ));
    }

    let Some(host) = url.host_str() else {
        return Err(AppError::new(ErrorCode::LlmEndpointRejected));
    };

    match url.scheme() {
        "https" => Ok(url),
        "http" if is_loopback(host) => Ok(url),
        "http" => Err(AppError::with_message(
            ErrorCode::LlmEndpointRejected,
            "HTTP só é aceito em localhost. Para um endpoint remoto, use HTTPS.",
        )),
        _ => Err(AppError::new(ErrorCode::LlmEndpointRejected)),
    }
}

/// Whether a host is this machine. IPv6 arrives bracketed from the URL parser,
/// and every loopback address counts, not just `127.0.0.1` — `127.0.0.2` is
/// equally local and refusing it would be arbitrary.
fn is_loopback(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.parse::<IpAddr>()
        .map(|address| address.is_loopback())
        .unwrap_or(false)
}

/// Whether one redirect hop may be followed.
///
/// The rule is same-origin, not "still a valid endpoint": a provider answering
/// 302 to a third-party host would otherwise be able to redirect the user's
/// clipboard text anywhere it liked, and the request carries the API key. Staying
/// on the configured origin is the only version of "redirects do not escape the
/// policy" that actually holds.
pub fn redirect_allowed(origin: &reqwest::Url, target: &reqwest::Url, hops: usize) -> bool {
    hops < MAX_REDIRECTS
        && validate_endpoint(target.as_str()).is_ok()
        && target.scheme() == origin.scheme()
        && target.host_str() == origin.host_str()
        && target.port_or_known_default() == origin.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured() -> LlmSettings {
        LlmSettings {
            provider_label: "OpenAI".into(),
            endpoint: "https://api.openai.com/v1/chat/completions".into(),
            model: "gpt-4o-mini".into(),
            trusted_mode: false,
            consent_fingerprint: None,
        }
    }

    #[test]
    fn https_is_accepted_anywhere() {
        validate_endpoint("https://api.exemplo.com/v1/chat/completions").unwrap();
    }

    #[test]
    fn http_is_accepted_only_on_loopback() {
        validate_endpoint("http://localhost:11434/v1/chat/completions").unwrap();
        validate_endpoint("http://127.0.0.1:8080/v1/chat/completions").unwrap();
        validate_endpoint("http://[::1]:8080/v1/chat/completions").unwrap();

        assert_eq!(
            validate_endpoint("http://api.exemplo.com/v1/chat")
                .unwrap_err()
                .code,
            ErrorCode::LlmEndpointRejected
        );
    }

    /// A host that merely *looks* local is not local. This is the shape an
    /// exfiltration endpoint takes when the check is a string prefix.
    #[test]
    fn a_hostname_resembling_loopback_is_not_loopback() {
        for disguise in [
            "http://localhost.exemplo.com/v1",
            "http://127.0.0.1.exemplo.com/v1",
            "http://notlocalhost/v1",
        ] {
            assert_eq!(
                validate_endpoint(disguise).unwrap_err().code,
                ErrorCode::LlmEndpointRejected,
                "aceitou {disguise}"
            );
        }
    }

    #[test]
    fn non_http_schemes_are_refused() {
        for scheme in [
            "file:///c:/segredo.txt",
            "ftp://exemplo.com/x",
            "data:text/plain,oi",
        ] {
            assert_eq!(
                validate_endpoint(scheme).unwrap_err().code,
                ErrorCode::LlmEndpointRejected
            );
        }
    }

    #[test]
    fn credentials_in_the_url_are_refused() {
        assert_eq!(
            validate_endpoint("https://user:senha@api.exemplo.com/v1")
                .unwrap_err()
                .code,
            ErrorCode::LlmEndpointRejected
        );
    }

    #[test]
    fn a_redirect_must_stay_on_the_configured_origin() {
        let origin = validate_endpoint("https://api.exemplo.com/v1/chat").unwrap();

        let same = reqwest::Url::parse("https://api.exemplo.com/v2/chat").unwrap();
        assert!(redirect_allowed(&origin, &same, 0));

        for escape in [
            "https://outro.exemplo.com/v1/chat",
            "http://api.exemplo.com/v1/chat",
            "https://api.exemplo.com:8443/v1/chat",
        ] {
            let target = reqwest::Url::parse(escape).unwrap();
            assert!(!redirect_allowed(&origin, &target, 0), "seguiu {escape}");
        }
    }

    #[test]
    fn a_redirect_chain_is_bounded() {
        let origin = validate_endpoint("https://api.exemplo.com/v1/chat").unwrap();
        let target = reqwest::Url::parse("https://api.exemplo.com/v2/chat").unwrap();
        assert!(redirect_allowed(&origin, &target, MAX_REDIRECTS - 1));
        assert!(!redirect_allowed(&origin, &target, MAX_REDIRECTS));
    }

    #[test]
    fn consent_lapses_when_the_destination_changes() {
        let mut settings = configured();
        settings.grant_consent(true);
        assert!(settings.consent_granted());
        assert!(settings.trusted());

        // Same host, different model: still a different destination.
        settings.model = "gpt-4o".into();
        assert!(!settings.consent_granted());
        assert!(!settings.trusted());
    }

    #[test]
    fn consent_lapses_for_endpoint_and_provider_changes_too() {
        for mutate in [
            (|settings: &mut LlmSettings| settings.endpoint = "https://outro.com/v1".into())
                as fn(&mut LlmSettings),
            |settings: &mut LlmSettings| settings.provider_label = "Outro".into(),
        ] {
            let mut settings = configured();
            settings.grant_consent(true);
            mutate(&mut settings);
            assert!(!settings.consent_granted());
        }
    }

    /// Trusted mode without consent is not trusted. The flag alone must never be
    /// enough to skip the preview.
    #[test]
    fn trusted_mode_alone_does_not_skip_the_preview() {
        let settings = LlmSettings {
            trusted_mode: true,
            consent_fingerprint: None,
            ..configured()
        };
        assert!(!settings.trusted());
    }

    #[test]
    fn the_fingerprint_does_not_confuse_adjacent_fields() {
        let a = LlmSettings {
            provider_label: "ab".into(),
            model: "c".into(),
            ..configured()
        };
        let b = LlmSettings {
            provider_label: "a".into(),
            model: "bc".into(),
            ..configured()
        };
        assert_ne!(a.fingerprint(), b.fingerprint());
    }

    #[test]
    fn the_destination_names_the_host_and_the_model() {
        let destination = configured().destination();
        assert!(destination.contains("api.openai.com"), "{destination}");
        assert!(destination.contains("gpt-4o-mini"), "{destination}");
    }

    #[test]
    fn an_empty_model_is_refused() {
        let settings = LlmSettings {
            model: "  ".into(),
            ..configured()
        };
        assert_eq!(
            settings.validate().unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }
}
