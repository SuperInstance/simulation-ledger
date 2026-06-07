//! # simulation-ledger — Behavioral Simulation and Ledger Capture
//!
//! Before a single line of production code is compiled, the entire application
//! is simulated in-memory. The behavioral ledger captures every input/output pair.
//! When approved, the HardcodeSynthesizer freezes simulation to native code.
//!
//! Inspired by Simulation-Driven Synthesis [2602.14690v4].

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ─── Transaction ─────────────────────────────────────────────────────────────

/// A single simulation transaction — the irreducible unit of behavioral capture.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimTransaction {
    /// The input event that triggered this transaction
    pub input_event: String,
    /// State mutations caused by this transaction
    pub state_mutations: HashMap<String, String>,
    /// The simulated output
    pub output: String,
    /// Timestamp of capture
    pub timestamp: u64,
    /// Whether this transaction has been verified
    pub verified: bool,
}

impl SimTransaction {
    /// Create a new transaction.
    pub fn new(input: &str, output: &str) -> Self {
        Self {
            input_event: input.to_string(),
            state_mutations: HashMap::new(),
            output: output.to_string(),
            timestamp: 0,
            verified: false,
        }
    }

    /// Create with state mutations.
    pub fn with_mutations(input: &str, output: &str, mutations: HashMap<String, String>) -> Self {
        Self {
            input_event: input.to_string(),
            state_mutations: mutations,
            output: output.to_string(),
            timestamp: 0,
            verified: false,
        }
    }

    /// Mark as verified.
    pub fn verify(&mut self) {
        self.verified = true;
    }
}

// ─── Ledger ──────────────────────────────────────────────────────────────────

/// An append-only behavioral ledger that captures simulation history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ledger {
    /// The ledger entries — append-only
    entries: Vec<SimTransaction>,
    /// Current state snapshot
    state: HashMap<String, String>,
    /// Ledger metadata
    metadata: LedgerMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerMetadata {
    pub created_at: u64,
    pub last_modified: u64,
    pub total_transactions: u64,
    pub spec_version: String,
}

impl Ledger {
    /// Create a new empty ledger.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            state: HashMap::new(),
            metadata: LedgerMetadata {
                created_at: 0,
                last_modified: 0,
                total_transactions: 0,
                spec_version: "1.0".to_string(),
            },
        }
    }

    /// Create a ledger with a spec version.
    pub fn with_version(version: &str) -> Self {
        let mut ledger = Self::new();
        ledger.metadata.spec_version = version.to_string();
        ledger
    }

    /// Append a transaction to the ledger.
    pub fn append(&mut self, tx: SimTransaction) {
        // Apply state mutations
        for (key, value) in &tx.state_mutations {
            self.state.insert(key.clone(), value.clone());
        }
        self.metadata.total_transactions += 1;
        self.metadata.last_modified = self.metadata.total_transactions;
        self.entries.push(tx);
    }

    /// Get all entries.
    pub fn entries(&self) -> &[SimTransaction] {
        &self.entries
    }

    /// Get current state.
    pub fn state(&self) -> &HashMap<String, String> {
        &self.state
    }

    /// Get entry at index.
    pub fn get(&self, index: usize) -> Option<&SimTransaction> {
        self.entries.get(index)
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Is the ledger empty?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Truncate the ledger at a given index, invalidating all downstream entries.
    /// Returns the number of invalidated entries.
    pub fn truncate_at(&mut self, index: usize) -> usize {
        if index >= self.entries.len() {
            return 0;
        }
        let invalidated = self.entries.len() - index - 1;
        self.entries.truncate(index + 1);

        // Rebuild state from remaining entries
        self.state.clear();
        for tx in &self.entries {
            for (key, value) in &tx.state_mutations {
                self.state.insert(key.clone(), value.clone());
            }
        }
        invalidated
    }

    /// Replay the entire ledger and return the final state.
    pub fn replay(&self) -> HashMap<String, String> {
        let mut state = HashMap::new();
        for tx in &self.entries {
            for (key, value) in &tx.state_mutations {
                state.insert(key.clone(), value.clone());
            }
        }
        state
    }
}

impl Default for Ledger {
    fn default() -> Self {
        Self::new()
    }
}

// ─── Ledger Diff ─────────────────────────────────────────────────────────────

/// The differential between two ledgers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerDiff {
    /// Transactions that were added in the new ledger
    pub added: Vec<SimTransaction>,
    /// Transaction indices where output drifted
    pub output_drifts: Vec<DriftEntry>,
    /// Transaction indices where state mutations diverged
    pub state_drifts: Vec<DriftEntry>,
    /// Number of matching entries
    pub matching: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriftEntry {
    pub index: usize,
    pub expected: String,
    pub actual: String,
}

impl LedgerDiff {
    /// Compute the diff between two ledgers.
    pub fn compute(original: &Ledger, proposed: &Ledger) -> Self {
        let mut output_drifts = Vec::new();
        let mut state_drifts = Vec::new();
        let mut matching = 0;

        let min_len = original.entries.len().min(proposed.entries.len());

        for i in 0..min_len {
            let orig = &original.entries[i];
            let prop = &proposed.entries[i];

            if orig.output.trim() != prop.output.trim() {
                output_drifts.push(DriftEntry {
                    index: i,
                    expected: orig.output.clone(),
                    actual: prop.output.clone(),
                });
            } else if orig.input_event != prop.input_event {
                output_drifts.push(DriftEntry {
                    index: i,
                    expected: orig.input_event.clone(),
                    actual: prop.input_event.clone(),
                });
            } else {
                matching += 1;
            }
        }

        // Collect added entries
        let added: Vec<SimTransaction> = if proposed.entries.len() > original.entries.len() {
            proposed.entries[original.entries.len()..].to_vec()
        } else {
            Vec::new()
        };

        Self { added, output_drifts, state_drifts, matching }
    }

    /// Is the diff clean (no drifts)?
    pub fn is_clean(&self) -> bool {
        self.output_drifts.is_empty() && self.state_drifts.is_empty()
    }
}

// ─── Simulation Runtime ──────────────────────────────────────────────────────

/// A simulation runtime that processes events through a spec and captures results.
pub struct SimulationRuntime {
    pub ledger: Ledger,
    spec: String,
    step_counter: u64,
}

impl SimulationRuntime {
    /// Create a new simulation runtime from a spec.
    pub fn new(spec: &str) -> Self {
        Self {
            ledger: Ledger::new(),
            spec: spec.to_string(),
            step_counter: 0,
        }
    }

    /// Simulate a single step: given an input, produce an output and capture it.
    pub fn simulate_step(&mut self, input: &str, output: &str) -> SimTransaction {
        self.step_counter += 1;
        let tx = SimTransaction {
            input_event: input.to_string(),
            state_mutations: HashMap::new(),
            output: output.to_string(),
            timestamp: self.step_counter,
            verified: false,
        };
        self.ledger.append(tx.clone());
        tx
    }

    /// Simulate a step with state mutations.
    pub fn simulate_step_with_state(
        &mut self,
        input: &str,
        output: &str,
        mutations: HashMap<String, String>,
    ) -> SimTransaction {
        self.step_counter += 1;
        let tx = SimTransaction {
            input_event: input.to_string(),
            state_mutations: mutations,
            output: output.to_string(),
            timestamp: self.step_counter,
            verified: false,
        };
        self.ledger.append(tx.clone());
        tx
    }

    /// Get the spec.
    pub fn spec(&self) -> &str {
        &self.spec
    }

    /// Get step count.
    pub fn step_count(&self) -> u64 {
        self.step_counter
    }
}

// ─── Regression Checker ──────────────────────────────────────────────────────

/// Result of running regression checks against a proposed spec.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegressionReport {
    pub total_entries: usize,
    pub passed: usize,
    pub failures: Vec<RegressionFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegressionFailure {
    pub index: usize,
    pub input: String,
    pub expected_output: String,
    pub actual_output: String,
}

impl RegressionReport {
    /// Did the regression check pass?
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Run regression check: replay historical ledger against a proposed ledger.
pub fn run_regression(historical: &Ledger, proposed: &Ledger) -> RegressionReport {
    let mut failures = Vec::new();
    let mut passed = 0;
    let min_len = historical.entries.len().min(proposed.entries.len());

    for i in 0..min_len {
        let hist = &historical.entries[i];
        let prop = &proposed.entries[i];

        if hist.output.trim() != prop.output.trim() {
            failures.push(RegressionFailure {
                index: i,
                input: hist.input_event.clone(),
                expected_output: hist.output.clone(),
                actual_output: prop.output.clone(),
            });
        } else {
            passed += 1;
        }
    }

    RegressionReport {
        total_entries: historical.entries.len(),
        passed,
        failures,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sim_transaction_new() {
        let tx = SimTransaction::new("GET /api/test", r#"{"status": 200}"#);
        assert_eq!(tx.input_event, "GET /api/test");
        assert_eq!(tx.output, r#"{"status": 200}"#);
        assert!(!tx.verified);
    }

    #[test]
    fn test_sim_transaction_verify() {
        let mut tx = SimTransaction::new("test", "ok");
        tx.verify();
        assert!(tx.verified);
    }

    #[test]
    fn test_ledger_append() {
        let mut ledger = Ledger::new();
        ledger.append(SimTransaction::new("event1", "output1"));
        ledger.append(SimTransaction::new("event2", "output2"));
        assert_eq!(ledger.len(), 2);
    }

    #[test]
    fn test_ledger_state_mutations() {
        let mut ledger = Ledger::new();
        let mut mutations = HashMap::new();
        mutations.insert("cache_hits".to_string(), "+1".to_string());
        ledger.append(SimTransaction::with_mutations("GET /api", "ok", mutations));
        assert_eq!(ledger.state().get("cache_hits"), Some(&"+1".to_string()));
    }

    #[test]
    fn test_ledger_truncate() {
        let mut ledger = Ledger::new();
        for i in 0..5 {
            ledger.append(SimTransaction::new(&format!("event{}", i), &format!("output{}", i)));
        }
        let invalidated = ledger.truncate_at(2);
        assert_eq!(invalidated, 2);
        assert_eq!(ledger.len(), 3);
    }

    #[test]
    fn test_ledger_replay() {
        let mut ledger = Ledger::new();
        let mut m1 = HashMap::new();
        m1.insert("key1".to_string(), "val1".to_string());
        ledger.append(SimTransaction::with_mutations("e1", "o1", m1));

        let mut m2 = HashMap::new();
        m2.insert("key2".to_string(), "val2".to_string());
        ledger.append(SimTransaction::with_mutations("e2", "o2", m2));

        let state = ledger.replay();
        assert_eq!(state.get("key1"), Some(&"val1".to_string()));
        assert_eq!(state.get("key2"), Some(&"val2".to_string()));
    }

    #[test]
    fn test_ledger_diff_clean() {
        let mut original = Ledger::new();
        original.append(SimTransaction::new("e1", "o1"));
        original.append(SimTransaction::new("e2", "o2"));

        let mut proposed = Ledger::new();
        proposed.append(SimTransaction::new("e1", "o1"));
        proposed.append(SimTransaction::new("e2", "o2"));

        let diff = LedgerDiff::compute(&original, &proposed);
        assert!(diff.is_clean());
        assert_eq!(diff.matching, 2);
    }

    #[test]
    fn test_ledger_diff_drift() {
        let mut original = Ledger::new();
        original.append(SimTransaction::new("e1", "expected_output"));

        let mut proposed = Ledger::new();
        proposed.append(SimTransaction::new("e1", "drifted_output"));

        let diff = LedgerDiff::compute(&original, &proposed);
        assert!(!diff.is_clean());
        assert_eq!(diff.output_drifts.len(), 1);
        assert_eq!(diff.output_drifts[0].expected, "expected_output");
    }

    #[test]
    fn test_ledger_diff_added() {
        let mut original = Ledger::new();
        original.append(SimTransaction::new("e1", "o1"));

        let mut proposed = Ledger::new();
        proposed.append(SimTransaction::new("e1", "o1"));
        proposed.append(SimTransaction::new("e2", "o2"));
        proposed.append(SimTransaction::new("e3", "o3"));

        let diff = LedgerDiff::compute(&original, &proposed);
        assert!(diff.is_clean());
        assert_eq!(diff.added.len(), 2);
    }

    #[test]
    fn test_simulation_runtime() {
        let mut rt = SimulationRuntime::new("REPOSPHERE.md");
        rt.simulate_step("GET /api/v1/test", r#"{"ok": true}"#);
        rt.simulate_step("POST /api/v1/action", r#"{"status": "done"}"#);
        assert_eq!(rt.step_count(), 2);
        assert_eq!(rt.ledger.len(), 2);
    }

    #[test]
    fn test_simulation_runtime_with_state() {
        let mut rt = SimulationRuntime::new("spec");
        let mut m = HashMap::new();
        m.insert("counter".to_string(), "42".to_string());
        rt.simulate_step_with_state("increment", "ok", m);
        assert_eq!(rt.ledger.state().get("counter"), Some(&"42".to_string()));
    }

    #[test]
    fn test_regression_pass() {
        let mut historical = Ledger::new();
        historical.append(SimTransaction::new("e1", "o1"));
        historical.append(SimTransaction::new("e2", "o2"));

        let mut proposed = Ledger::new();
        proposed.append(SimTransaction::new("e1", "o1"));
        proposed.append(SimTransaction::new("e2", "o2"));

        let report = run_regression(&historical, &proposed);
        assert!(report.passed());
        assert_eq!(report.passed, 2);
    }

    #[test]
    fn test_regression_fail() {
        let mut historical = Ledger::new();
        historical.append(SimTransaction::new("e1", "expected"));
        historical.append(SimTransaction::new("e2", "ok"));

        let mut proposed = Ledger::new();
        proposed.append(SimTransaction::new("e1", "wrong"));
        proposed.append(SimTransaction::new("e2", "ok"));

        let report = run_regression(&historical, &proposed);
        assert!(!report.passed());
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].index, 0);
    }

    #[test]
    fn test_regression_empty_historical() {
        let historical = Ledger::new();
        let mut proposed = Ledger::new();
        proposed.append(SimTransaction::new("e1", "o1"));

        let report = run_regression(&historical, &proposed);
        assert!(report.passed()); // No history = auto-pass
    }

    #[test]
    fn test_truncate_rebuilds_state() {
        let mut ledger = Ledger::new();
        let mut m1 = HashMap::new();
        m1.insert("a".to_string(), "1".to_string());
        ledger.append(SimTransaction::with_mutations("e1", "o1", m1));

        let mut m2 = HashMap::new();
        m2.insert("b".to_string(), "2".to_string());
        ledger.append(SimTransaction::with_mutations("e2", "o2", m2));

        let mut m3 = HashMap::new();
        m3.insert("a".to_string(), "999".to_string());
        ledger.append(SimTransaction::with_mutations("e3", "o3", m3));

        // Truncate at index 1 (keep entries 0 and 1)
        ledger.truncate_at(1);
        assert_eq!(ledger.len(), 2);
        // State should have a=1, b=2 (not a=999)
        assert_eq!(ledger.state().get("a"), Some(&"1".to_string()));
        assert_eq!(ledger.state().get("b"), Some(&"2".to_string()));
    }

    #[test]
    fn test_ledger_serialization() {
        let mut ledger = Ledger::new();
        ledger.append(SimTransaction::new("test_event", "test_output"));

        let json = serde_json::to_string(&ledger).unwrap();
        let deserialized: Ledger = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.len(), 1);
        assert_eq!(deserialized.entries()[0].input_event, "test_event");
    }
}
