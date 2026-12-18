//! Shared registry of configured token contracts and their display symbols.
//!
//! Built once from [`Config`] and passed into commands, sync/card rendering,
//! `/config`, and `/stats` so every layer resolves symbols and formats unknown
//! token ids identically.

use crate::{command::TokenSymbol, config::Config};

fn normalize(id: Option<String>) -> Option<String> {
    id.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
    })
}

/// Canonical display format for a token contract id that is not in the registry.
///
/// - Empty or whitespace-only ids display as `"unknown"`.
/// - Ids of 4 characters or fewer display as-is (trimmed).
/// - Longer ids display as their first 4 characters followed by an ellipsis (`…`), e.g. `"CABC…"`.
pub fn format_unknown_token(contract_id: &str) -> String {
    let trimmed = contract_id.trim();
    if trimmed.is_empty() {
        return "unknown".into();
    }
    let mut chars = trimmed.chars();
    let prefix: String = chars.by_ref().take(4).collect();
    if chars.next().is_some() { format!("{prefix}…") } else { prefix }
}

/// Maps configured [`TokenSymbol`]s to their Soroban contract ids and back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenRegistry {
    usdc: Option<String>,
    xlm: Option<String>,
}

impl TokenRegistry {
    /// Builds a registry from optional USDC and XLM contract ids.
    /// Empty or whitespace-only ids are treated as unconfigured (`None`).
    pub fn new(usdc: Option<impl Into<String>>, xlm: Option<impl Into<String>>) -> Self {
        Self { usdc: normalize(usdc.map(Into::into)), xlm: normalize(xlm.map(Into::into)) }
    }

    /// Builds the registry from validated [`Config`].
    pub fn from_config(cfg: &Config) -> Self {
        Self::new(Some(cfg.token_usdc.as_str()), Some(cfg.token_xlm.as_str()))
    }

    /// Returns the configured contract id for `symbol`, if enabled.
    pub fn address(&self, symbol: TokenSymbol) -> Option<&str> {
        match symbol {
            TokenSymbol::Usdc => self.usdc.as_deref(),
            TokenSymbol::Xlm => self.xlm.as_deref(),
        }
    }

    /// Returns the configured contract id for `symbol`, or `""` when unconfigured.
    pub fn address_or_empty(&self, symbol: TokenSymbol) -> &str {
        self.address(symbol).unwrap_or("")
    }

    /// Resolves a contract id back to its configured [`TokenSymbol`].
    /// An empty id never matches an unconfigured token.
    pub fn symbol_of(&self, contract_id: &str) -> Option<TokenSymbol> {
        if contract_id.is_empty() {
            return None;
        }
        TokenSymbol::ALL.into_iter().find(|&sym| self.address(sym) == Some(contract_id))
    }

    /// Returns the display symbol (`"USDC"`, `"XLM"`) for a configured contract id,
    /// or [`format_unknown_token`] for any unconfigured or unknown id.
    pub fn symbol_for(&self, contract_id: &str) -> String {
        match self.symbol_of(contract_id) {
            Some(sym) => sym.as_str().to_string(),
            None => format_unknown_token(contract_id),
        }
    }
}

impl From<&Config> for TokenRegistry {
    fn from(cfg: &Config) -> Self {
        Self::from_config(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_configured_symbols_both_ways() {
        let reg = TokenRegistry::new(Some("CUSDC123"), Some("CXLM456"));
        assert_eq!(reg.address(TokenSymbol::Usdc), Some("CUSDC123"));
        assert_eq!(reg.address(TokenSymbol::Xlm), Some("CXLM456"));
        assert_eq!(reg.address_or_empty(TokenSymbol::Usdc), "CUSDC123");
        assert_eq!(reg.address_or_empty(TokenSymbol::Xlm), "CXLM456");

        assert_eq!(reg.symbol_of("CUSDC123"), Some(TokenSymbol::Usdc));
        assert_eq!(reg.symbol_of("CXLM456"), Some(TokenSymbol::Xlm));
        assert_eq!(reg.symbol_for("CUSDC123"), "USDC");
        assert_eq!(reg.symbol_for("CXLM456"), "XLM");
    }

    #[test]
    fn empty_or_unconfigured_ids_are_never_matched() {
        let empty = TokenRegistry::new(Some(""), Some("   "));
        assert_eq!(empty.address(TokenSymbol::Usdc), None);
        assert_eq!(empty.address(TokenSymbol::Xlm), None);
        assert_eq!(empty.address_or_empty(TokenSymbol::Usdc), "");
        assert_eq!(empty.address_or_empty(TokenSymbol::Xlm), "");
        assert_eq!(empty.symbol_of(""), None);
        assert_eq!(empty.symbol_of("   "), None);

        let default = TokenRegistry::default();
        assert_eq!(default.symbol_of(""), None);
        assert_eq!(default.symbol_for(""), "unknown");
    }

    #[test]
    fn unknown_tokens_display_consistently() {
        let reg = TokenRegistry::new(Some("CUSDC"), None::<String>);
        // Long unknown contract id -> first 4 chars + ellipsis
        assert_eq!(reg.symbol_for("CABCDEF"), "CABC…");
        assert_eq!(reg.symbol_for("CCEKBPYCWKNTXIQLXJHVAF7RYGUZZ6MITA7VVJBOK5BHXUO44ELZ4F4V"), "CCEK…");
        // Short unknown id (<= 4 chars) -> shown without spurious ellipsis
        assert_eq!(reg.symbol_for("CTOK"), "CTOK");
        assert_eq!(reg.symbol_for("CX"), "CX");
        // Empty / whitespace-only -> "unknown"
        assert_eq!(reg.symbol_for(""), "unknown");
        assert_eq!(reg.symbol_for("   "), "unknown");
        // Multi-byte UTF-8 never panics on character boundaries
        assert_eq!(reg.symbol_for("🪙🪙🪙🪙🪙"), "🪙🪙🪙🪙…");
    }

    #[test]
    fn builds_from_config() {
        let contract = "CCEKBPYCWKNTXIQLXJHVAF7RYGUZZ6MITA7VVJBOK5BHXUO44ELZ4F4V";
        let env = [
            ("DATABASE_URL", "postgres://u:p@localhost/db"),
            ("BOUNTY_CONTRACT_ID", contract),
            ("SESSION_SECRET", &"s".repeat(32)),
            ("CSRF_SECRET", &"c".repeat(32)),
            ("GITHUB_WEBHOOK_SECRET", "whsec-1234"),
            ("TOKEN_XLM_CONTRACT_ID", contract),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let cfg = Config::from_map(&env).unwrap();
        let reg = cfg.tokens();
        assert_eq!(reg.address(TokenSymbol::Usdc), None);
        assert_eq!(reg.address(TokenSymbol::Xlm), Some(contract));
        assert_eq!(reg.symbol_for(contract), "XLM");
        assert_eq!(reg.symbol_for(""), "unknown");
    }
}
