//! The AI seam. Rules come first; a `Suggester` only proposes, and the gate below (policy in
//! controls/ai_policy.json) decides whether a proposal may be applied automatically.
//! v1 ships `ReplaySuggester`, which replays suggestions recorded in the scenario file, so
//! tests are deterministic and need no API key.

use crate::money::Money;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct AiSuggestion {
    pub payment_id: String,
    pub invoice: String,
    pub amount: Money,
    /// 0..1
    pub confidence: Decimal,
    /// Model id and version, logged.
    pub model: String,
    /// Logged; changes to the prompt are change-managed.
    pub prompt_version: String,
    pub rationale: String,
    /// Optional ground truth for accuracy monitoring (C-16).
    pub ground_truth: Option<bool>,
}

/// What a suggester is shown: the payment and the invoices open for its customer.
#[derive(Debug, Clone)]
pub struct MatchContext {
    /// Position of the triggering event in the scenario (lets the replay suggester find its record).
    pub seq: usize,
    pub date: NaiveDate,
    pub payment_id: String,
    pub customer: String,
    pub unapplied: Money,
    pub open_invoices: Vec<(String, Money)>,
}

pub trait Suggester {
    fn suggest_match(&self, ctx: &MatchContext) -> Option<AiSuggestion>;
}

/// Returns suggestions recorded in the scenario, keyed by the event's position.
#[derive(Debug, Default)]
pub struct ReplaySuggester {
    recorded: HashMap<usize, AiSuggestion>,
}

impl ReplaySuggester {
    pub fn record(&mut self, seq: usize, s: AiSuggestion) {
        self.recorded.insert(seq, s);
    }
}

impl Suggester for ReplaySuggester {
    fn suggest_match(&self, ctx: &MatchContext) -> Option<AiSuggestion> {
        self.recorded.get(&ctx.seq).filter(|s| s.payment_id == ctx.payment_id).cloned()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PolicyChange {
    pub version: String,
    #[serde(default)]
    pub date: Option<String>,
    pub changed_by: String,
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub change: String,
}

/// The AI auto-apply policy. Thresholds are data, so a change shows up in the file hash.
#[derive(Debug, Clone, Deserialize)]
pub struct AiPolicy {
    pub min_confidence: Decimal,
    pub max_auto_amount: Money,
    #[serde(default = "yes")]
    pub require_exact_tie: bool,
    #[serde(default = "yes")]
    pub require_same_customer: bool,
    #[serde(default)]
    pub policy_version: String,
    #[serde(default)]
    pub change_log: Vec<PolicyChange>,
}

fn yes() -> bool {
    true
}

impl AiPolicy {
    /// The values in DESIGN.md 8.3, used only when no policy file is supplied.
    pub fn builtin_default() -> AiPolicy {
        AiPolicy {
            min_confidence: dec!(0.90),
            max_auto_amount: Money::parse("50000.00"),
            require_exact_tie: true,
            require_same_customer: true,
            policy_version: "builtin-default".into(),
            change_log: vec![],
        }
    }

    /// Load the policy and the SHA-256 of the exact bytes read (recorded in the evidence pack).
    pub fn load(path: &Path) -> Result<(AiPolicy, String), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let policy: AiPolicy =
            serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((policy, sha256_hex(&bytes)))
    }

    pub fn latest_change(&self) -> Option<&PolicyChange> {
        self.change_log.last()
    }

    /// C-17: a reviewer who authored the latest policy change may not review AI decisions.
    pub fn reviewer_conflicted(&self, reviewer: &str) -> bool {
        self.change_log.iter().any(|c| c.changed_by.trim().eq_ignore_ascii_case(reviewer.trim()))
    }

    /// C-15: every change needs an approver who is not the author.
    pub fn change_log_problems(&self) -> Vec<String> {
        change_log_problems(&self.change_log)
    }
}

/// Entries in a policy's change log that lack an independent approver.
pub fn change_log_problems(log: &[PolicyChange]) -> Vec<String> {
    log.iter()
        .filter_map(|c| match &c.approved_by {
            None => Some(format!("version {} has no approver", c.version)),
            Some(a) if a.trim().eq_ignore_ascii_case(c.changed_by.trim()) => Some(format!("version {} was approved by its author", c.version)),
            _ => None,
        })
        .collect()
}

/// Facts about the world the gate checks a suggestion against.
#[derive(Debug, Clone)]
pub struct GateFacts {
    pub payer: String,
    pub unapplied: Money,
    /// (customer, open amount) of the suggested invoice; None if it does not exist.
    pub invoice: Option<(String, Money)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateDecision {
    AutoApply,
    Review(Vec<String>),
}

/// DESIGN 8.3. Every condition must hold to auto-apply; otherwise the failed reasons are listed.
pub fn gate(policy: &AiPolicy, s: &AiSuggestion, facts: &GateFacts) -> GateDecision {
    let mut why = Vec::new();
    if s.confidence < policy.min_confidence {
        why.push(format!("confidence {} below minimum {}", s.confidence, policy.min_confidence));
    }
    if s.amount > policy.max_auto_amount {
        why.push(format!("amount {} above auto-apply limit {}", s.amount, policy.max_auto_amount));
    }
    match &facts.invoice {
        None => why.push(format!("invoice {} not found", s.invoice)),
        Some((cust, open)) => {
            if policy.require_exact_tie && s.amount != *open {
                why.push(format!("suggested amount {} does not tie to open invoice {}", s.amount, open));
            }
            if policy.require_same_customer && *cust != facts.payer {
                why.push(format!("invoice belongs to {cust}, payer is {}", facts.payer));
            }
        }
    }
    if facts.unapplied < s.amount {
        why.push(format!("only {} unapplied cash for a {} match", facts.unapplied, s.amount));
    }
    if why.is_empty() { GateDecision::AutoApply } else { GateDecision::Review(why) }
}

/// One row of ai_log.csv: the audit trail for a suggestion and what happened to it.
#[derive(Debug, Clone)]
pub struct AiLogRow {
    pub date: NaiveDate,
    pub payment_id: String,
    pub invoice: String,
    pub amount: Money,
    pub confidence: Decimal,
    pub model: String,
    pub prompt_version: String,
    pub rationale: String,
    pub gate: &'static str,
    pub reasons: String,
    pub reviewer: String,
    pub outcome: String,
    pub ground_truth: Option<bool>,
}

// --- SHA-256 (FIPS 180-4), small and dependency-free, used to fingerprint the policy file. ---

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, b) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sugg(conf: &str, amt: &str) -> AiSuggestion {
        AiSuggestion {
            payment_id: "P1".into(),
            invoice: "I1".into(),
            amount: Money::parse(amt),
            confidence: conf.parse().unwrap(),
            model: "m".into(),
            prompt_version: "p".into(),
            rationale: "r".into(),
            ground_truth: None,
        }
    }

    fn facts(open: &str, unapplied: &str) -> GateFacts {
        GateFacts { payer: "C1".into(), unapplied: Money::parse(unapplied), invoice: Some(("C1".into(), Money::parse(open))) }
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // crosses a block boundary
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn gate_auto_applies_inside_policy() {
        let p = AiPolicy::builtin_default();
        assert_eq!(gate(&p, &sugg("0.97", "6000.00"), &facts("6000.00", "6000.00")), GateDecision::AutoApply);
        // boundary: exactly the minimum confidence and exactly the limit are allowed
        assert_eq!(gate(&p, &sugg("0.90", "50000.00"), &facts("50000.00", "50000.00")), GateDecision::AutoApply);
    }

    #[test]
    fn gate_lists_every_failed_reason() {
        let p = AiPolicy::builtin_default();
        let GateDecision::Review(r) = gate(&p, &sugg("0.72", "72000.00"), &facts("70000.00", "72000.00")) else {
            panic!("should route to review")
        };
        assert_eq!(r.len(), 3, "{r:?}");
        let mut f = facts("100.00", "100.00");
        f.payer = "C2".into();
        assert!(matches!(gate(&p, &sugg("0.99", "100.00"), &f), GateDecision::Review(r) if r.len() == 1));
        assert!(matches!(gate(&p, &sugg("0.99", "100.00"), &facts("100.00", "50.00")), GateDecision::Review(_)));
    }

    #[test]
    fn replay_suggester_returns_recorded_suggestion() {
        let mut r = ReplaySuggester::default();
        r.record(4, sugg("0.9", "1.00"));
        let ctx = MatchContext {
            seq: 4,
            date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            payment_id: "P1".into(),
            customer: "C1".into(),
            unapplied: Money::ZERO,
            open_invoices: vec![],
        };
        assert!(r.suggest_match(&ctx).is_some());
        assert!(r.suggest_match(&MatchContext { seq: 5, ..ctx }).is_none());
    }
}
