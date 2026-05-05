//! `Governor` — enforces the AgentGC business model.
//!
//! Three knobs, locked in PLAN.md decision log:
//! 1. **1,000 unlimited uses** — for the first 1,000 calls, payloads of
//!    any size pass through. Solo developers and hobby agents will never
//!    hit this.
//! 2. **50,000-token cap** — after the free-uses pool is exhausted,
//!    payloads must be ≤ 50k tokens (Q3 lock: `tiktoken-rs` counting).
//!    Enterprise agents reading large codebases trip this immediately.
//! 3. **License key unlock** — a valid license key (signed JWT, public
//!    key compiled into the binary) removes the cap entirely. Issuance
//!    is a separate concern; this module only validates.
//!
//! The governor is *psychological* discrimination: invisible to small
//! users, surgical for big users, and never artificial-feeling because
//! both axes (calls and tokens) are real workload signals.

use std::sync::atomic::{AtomicU32, Ordering};

/// Governor configuration.
#[derive(Debug, Clone)]
pub struct GovernorConfig {
    /// Number of unlimited-payload calls before the size cap kicks in.
    pub free_uses_limit: u32,
    /// Token cap on payloads after the free-uses pool is exhausted.
    pub token_cap: usize,
    /// PEM-encoded EdDSA public key for license-key validation. None means
    /// no enterprise tier — the cap is permanent after free uses.
    pub license_pubkey_pem: Option<String>,
}

impl Default for GovernorConfig {
    fn default() -> Self {
        Self {
            free_uses_limit: 1000,
            token_cap: 50_000,
            license_pubkey_pem: None,
        }
    }
}

/// Errors the governor can return.
#[derive(Debug, thiserror::Error)]
pub enum GovernorError {
    /// Free-uses pool exhausted and the payload exceeds the token cap.
    #[error(
        "payload too large: {tokens} tokens exceeds the {cap}-token cap (free uses exhausted; provide a license key to remove the cap)"
    )]
    PayloadTooLarge { tokens: usize, cap: usize },

    /// License key was provided but failed to validate (signature, expiry,
    /// audience, etc.).
    #[error("license validation failed: {0}")]
    InvalidLicense(String),
}

/// Decision returned by [`Governor::check`]: should this call proceed,
/// and which tier did it land in?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Within the free-uses pool. No size limit.
    FreeUse { uses_remaining: u32 },
    /// Free pool exhausted but payload is under the cap. Allowed.
    Capped { tokens: usize, cap: usize },
    /// License key validated. No size limit, ever.
    Licensed,
}

/// The governor itself. Holds the config + a use counter. `check()` is
/// the only public entry point.
///
/// Use-counter persistence is the caller's job in v1: read the counter
/// at startup, write it back on shutdown. The `uses()` and
/// `set_uses()` accessors expose the counter for that purpose.
pub struct Governor {
    config: GovernorConfig,
    uses: AtomicU32,
}

impl Governor {
    /// Build a new governor. `initial_uses` is how many uses have already
    /// been consumed (load this from your persistence layer at startup).
    pub fn new(config: GovernorConfig, initial_uses: u32) -> Self {
        Self {
            config,
            uses: AtomicU32::new(initial_uses),
        }
    }

    /// Default config (1k free uses, 50k cap, no license), zero used.
    pub fn fresh() -> Self {
        Self::new(GovernorConfig::default(), 0)
    }

    /// Check whether a call with `payload_tokens` and an optional
    /// `license_key` is allowed. Increments the use counter on success.
    ///
    /// Validation order:
    /// 1. If a license key is provided, validate it. Valid → `Licensed`,
    ///    no further checks. Invalid → return `InvalidLicense`.
    /// 2. If `uses < free_uses_limit`, increment and return `FreeUse`.
    /// 3. If `payload_tokens <= token_cap`, increment and return `Capped`.
    /// 4. Otherwise return `PayloadTooLarge`.
    ///
    /// Concurrency: the counter is only ever advanced on *acceptance*, so
    /// a process crash in the middle of a rejected call never leaks a
    /// burned use. Two concurrent calls racing for the last free slot
    /// can both win (off-by-one in the user's favor) — acceptable for a
    /// 1000-use governor.
    pub fn check(
        &self,
        payload_tokens: usize,
        license_key: Option<&str>,
    ) -> Result<Decision, GovernorError> {
        // 1. License key takes precedence.
        if let Some(key) = license_key {
            return self.validate_license(key).map(|()| Decision::Licensed);
        }

        let cap = self.config.token_cap;
        let limit = self.config.free_uses_limit;

        // 2. Free-uses pool. Counter advances only when the call is
        // accepted — never burned by a rejection.
        let current = self.uses.load(Ordering::SeqCst);
        if current < limit {
            self.uses.fetch_add(1, Ordering::SeqCst);
            return Ok(Decision::FreeUse {
                uses_remaining: limit.saturating_sub(current).saturating_sub(1),
            });
        }

        // 3. After free pool: enforce the cap. Reject without touching
        // the counter so a crash here never leaks a use.
        if payload_tokens <= cap {
            self.uses.fetch_add(1, Ordering::SeqCst);
            Ok(Decision::Capped {
                tokens: payload_tokens,
                cap,
            })
        } else {
            Err(GovernorError::PayloadTooLarge {
                tokens: payload_tokens,
                cap,
            })
        }
    }

    /// Number of uses consumed so far.
    pub fn uses(&self) -> u32 {
        self.uses.load(Ordering::SeqCst)
    }

    /// Override the use counter (e.g. when restoring from a persistence
    /// layer at startup).
    pub fn set_uses(&self, uses: u32) {
        self.uses.store(uses, Ordering::SeqCst);
    }

    /// Validate a license key (signed JWT). Without a configured public
    /// key, all keys are rejected.
    fn validate_license(&self, key: &str) -> Result<(), GovernorError> {
        let pubkey_pem = self.config.license_pubkey_pem.as_deref().ok_or_else(|| {
            GovernorError::InvalidLicense("no license public key configured in this binary".into())
        })?;

        let decoding_key = jsonwebtoken::DecodingKey::from_ed_pem(pubkey_pem.as_bytes())
            .map_err(|e| GovernorError::InvalidLicense(format!("public key: {e}")))?;

        let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::EdDSA);
        validation.set_audience(&["agentgc"]);
        // Require both `exp` and `aud` to be present in the token. Without
        // requiring `aud` here, a token missing the claim entirely could
        // bypass `set_audience` (which only validates when present).
        validation.set_required_spec_claims(&["exp", "aud"]);

        jsonwebtoken::decode::<serde_json::Value>(key, &decoding_key, &validation)
            .map_err(|e| GovernorError::InvalidLicense(e.to_string()))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};

    fn config_no_license() -> GovernorConfig {
        GovernorConfig {
            free_uses_limit: 3,
            token_cap: 100,
            license_pubkey_pem: None,
        }
    }

    #[test]
    fn first_uses_within_pool_are_free_regardless_of_size() {
        let gov = Governor::new(config_no_license(), 0);
        // Even huge payloads pass while within the free pool.
        let d = gov.check(99_999_999, None).unwrap();
        assert!(matches!(d, Decision::FreeUse { .. }));
        assert_eq!(gov.uses(), 1);
    }

    #[test]
    fn free_use_remaining_count_is_accurate() {
        let gov = Governor::new(config_no_license(), 0);
        let d1 = gov.check(10, None).unwrap();
        let d2 = gov.check(10, None).unwrap();
        let d3 = gov.check(10, None).unwrap();
        assert!(matches!(d1, Decision::FreeUse { uses_remaining: 2 }));
        assert!(matches!(d2, Decision::FreeUse { uses_remaining: 1 }));
        assert!(matches!(d3, Decision::FreeUse { uses_remaining: 0 }));
    }

    #[test]
    fn after_free_pool_small_payloads_are_capped_but_allowed() {
        let gov = Governor::new(config_no_license(), 3); // pool exhausted
        let d = gov.check(50, None).unwrap();
        assert!(matches!(
            d,
            Decision::Capped {
                tokens: 50,
                cap: 100
            }
        ));
    }

    #[test]
    fn after_free_pool_large_payloads_are_rejected() {
        let gov = Governor::new(config_no_license(), 3);
        let err = gov.check(200, None).unwrap_err();
        assert!(matches!(err, GovernorError::PayloadTooLarge { .. }));
    }

    #[test]
    fn rejected_calls_do_not_burn_a_use() {
        let gov = Governor::new(config_no_license(), 3);
        let _ = gov.check(200, None).unwrap_err(); // rejected
        let _ = gov.check(200, None).unwrap_err(); // rejected
        // Counter should still be at 3, not 5.
        assert_eq!(gov.uses(), 3);
    }

    #[test]
    fn set_uses_overrides_counter() {
        let gov = Governor::new(config_no_license(), 0);
        gov.set_uses(42);
        assert_eq!(gov.uses(), 42);
    }

    #[test]
    fn license_without_pubkey_configured_is_rejected() {
        let gov = Governor::new(config_no_license(), 999);
        let err = gov.check(50, Some("any-key")).unwrap_err();
        assert!(matches!(err, GovernorError::InvalidLicense(_)));
    }

    #[test]
    fn fresh_starts_at_zero_uses_with_default_limits() {
        let gov = Governor::fresh();
        assert_eq!(gov.uses(), 0);
        assert_eq!(gov.config.free_uses_limit, 1000);
        assert_eq!(gov.config.token_cap, 50_000);
    }

    /// Generate an Ed25519 keypair, sign a JWT with the private key,
    /// configure a Governor with the public key, and verify acceptance.
    /// This proves the full validation path end-to-end.
    #[test]
    fn valid_license_key_unlocks_unlimited_payload() {
        // Bundled test keypair (PEM). Generated with:
        //   openssl genpkey -algorithm Ed25519 -out priv.pem
        //   openssl pkey -in priv.pem -pubout -out pub.pem
        // Embedded as constants so the test is hermetic.
        const PRIV_PEM: &str = "-----BEGIN PRIVATE KEY-----\n\
            MC4CAQAwBQYDK2VwBCIEINTuctv5E1hK1bbY8fdp+K06/nwoy/HU++CXqI9EdVhC\n\
            -----END PRIVATE KEY-----\n";
        const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\n\
            MCowBQYDK2VwAyEAGb9ECWmEzf6FQbrBZ9w7lshQhqowtrbLDFw4rXAxZuE=\n\
            -----END PUBLIC KEY-----\n";

        let claims = serde_json::json!({
            "sub": "test-customer",
            "aud": "agentgc",
            "exp": (chrono::Utc::now() + chrono::Duration::days(365)).timestamp(),
        });

        let mut header = Header::new(Algorithm::EdDSA);
        header.typ = Some("JWT".to_string());

        let token = encode(
            &header,
            &claims,
            &EncodingKey::from_ed_pem(PRIV_PEM.as_bytes()).unwrap(),
        )
        .unwrap();

        let config = GovernorConfig {
            free_uses_limit: 0, // pool already exhausted
            token_cap: 100,
            license_pubkey_pem: Some(PUB_PEM.into()),
        };
        let gov = Governor::new(config, 0);

        // Without the license, a 5_000 token payload would exceed the 100 cap.
        // With it, license takes precedence and we get Licensed.
        let d = gov.check(5_000, Some(&token)).unwrap();
        assert_eq!(d, Decision::Licensed);
    }

    #[test]
    fn invalid_license_signature_is_rejected() {
        const PUB_PEM: &str = "-----BEGIN PUBLIC KEY-----\n\
            MCowBQYDK2VwAyEAGb9ECWmEzf6FQbrBZ9w7lshQhqowtrbLDFw4rXAxZuE=\n\
            -----END PUBLIC KEY-----\n";

        let config = GovernorConfig {
            free_uses_limit: 0,
            token_cap: 100,
            license_pubkey_pem: Some(PUB_PEM.into()),
        };
        let gov = Governor::new(config, 0);

        // Garbage instead of a valid token.
        let err = gov.check(50, Some("not.a.real.jwt")).unwrap_err();
        assert!(matches!(err, GovernorError::InvalidLicense(_)));
    }
}
