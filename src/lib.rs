//! # Simulation Ledger
//!
//! Append-only behavioral simulation ledger with replay and differential comparison.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ── transaction ─────────────────────────────────────────────────────────────

/// A single simulation transaction recording an input-output pair with mutations.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimTransaction {
    pub id: u64,
    pub label: String,
    pub input: Vec<u8>,
    pub output: Vec<u8>,
    /// Named mutations applied during this transaction.
    pub mutations: HashMap<String, String>,
}

impl SimTransaction {
    pub fn new(id: u64, label: &str) -> Self {
        Self {
            id,
            label: label.to_string(),
            input: Vec::new(),
            output: Vec::new(),
            mutations: HashMap::new(),
        }
    }

    pub fn with_input(mut self, input: Vec<u8>) -> Self {
        self.input = input;
        self
    }

    pub fn with_output(mut self, output: Vec<u8>) -> Self {
        self.output = output;
        self
    }

    pub fn with_mutation(mut self, key: &str, value: &str) -> Self {
        self.mutations.insert(key.to_string(), value.to_string());
        self
    }
}

// ── ledger ──────────────────────────────────────────────────────────────────

/// An append-only ledger of simulation transactions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Ledger {
    transactions: Vec<SimTransaction>,
    /// Sequence number for next transaction.
    next_id: u64,
}

impl Ledger {
    pub fn new() -> Self {
        Self {
            transactions: Vec::new(),
            next_id: 0,
        }
    }

    /// Append a transaction, assigning it the next sequential id.
    pub fn append(&mut self, label: &str) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let tx = SimTransaction::new(id, label);
        self.transactions.push(tx);
        id
    }

    /// Append a fully-formed transaction.
    pub fn append_tx(&mut self, tx: SimTransaction) {
        if tx.id >= self.next_id {
            self.next_id = tx.id + 1;
        }
        self.transactions.push(tx);
    }

    /// Read a transaction by id.
    pub fn get(&self, id: u64) -> Option<&SimTransaction> {
        self.transactions.iter().find(|tx| tx.id == id)
    }

    /// Read all transactions.
    pub fn all(&self) -> &[SimTransaction] {
        &self.transactions
    }

    /// Number of transactions.
    pub fn len(&self) -> usize {
        self.transactions.len()
    }

    /// Is the ledger empty?
    pub fn is_empty(&self) -> bool {
        self.transactions.is_empty()
    }

    /// Truncate to at most `count` transactions (removes from the end).
    /// Returns the truncated transactions.
    pub fn truncate(&mut self, count: usize) -> Vec<SimTransaction> {
        if count >= self.transactions.len() {
            return Vec::new();
        }
        self.transactions.split_off(count)
    }
}

impl Default for Ledger {
    fn default() -> Self {
        Self::new()
    }
}

// ── replay ──────────────────────────────────────────────────────────────────

/// Result of replaying a ledger against a specification function.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayResult {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub failures: Vec<(u64, String)>,
}

/// Replay all transactions in `ledger` against a spec function.
///
/// The spec receives each transaction and returns `Ok(())` if it passes.
pub fn replay<F>(ledger: &Ledger, spec: F) -> ReplayResult
where
    F: Fn(&SimTransaction) -> Result<(), String>,
{
    let mut passed = 0;
    let mut failed = 0;
    let mut failures = Vec::new();

    for tx in ledger.all() {
        match spec(tx) {
            Ok(()) => passed += 1,
            Err(e) => {
                failures.push((tx.id, e));
                failed += 1;
            }
        }
    }

    ReplayResult {
        total: ledger.len(),
        passed,
        failed,
        failures,
    }
}

// ── diff ────────────────────────────────────────────────────────────────────

/// A differential entry between two ledgers.
#[derive(Debug, Clone, PartialEq)]
pub enum DiffEntry {
    /// Transaction exists only in the left (original) ledger.
    LeftOnly(u64, String),
    /// Transaction exists only in the right (new) ledger.
    RightOnly(u64, String),
    /// Transaction differs between ledgers.
    Mismatch(u64, String, String),
    /// Transaction is identical in both.
    Match(u64),
}

/// Compute the differential between two ledgers.
pub fn diff_ledgers(left: &Ledger, right: &Ledger) -> Vec<DiffEntry> {
    let mut entries = Vec::new();

    let left_ids: std::collections::HashSet<u64> =
        left.all().iter().map(|tx| tx.id).collect();
    let right_ids: std::collections::HashSet<u64> =
        right.all().iter().map(|tx| tx.id).collect();

    // Entries in both
    let both: std::collections::HashSet<_> = left_ids.intersection(&right_ids).copied().collect();
    for id in &both {
        let l = left.get(*id).unwrap();
        let r = right.get(*id).unwrap();
        if l == r {
            entries.push(DiffEntry::Match(*id));
        } else {
            entries.push(DiffEntry::Mismatch(*id, l.label.clone(), r.label.clone()));
        }
    }

    // Left only
    for id in left_ids.difference(&right_ids) {
        let tx = left.get(*id).unwrap();
        entries.push(DiffEntry::LeftOnly(*id, tx.label.clone()));
    }

    // Right only
    for id in right_ids.difference(&left_ids) {
        let tx = right.get(*id).unwrap();
        entries.push(DiffEntry::RightOnly(*id, tx.label.clone()));
    }

    entries.sort_by_key(|e| match e {
        DiffEntry::LeftOnly(id, _) | DiffEntry::RightOnly(id, _) | DiffEntry::Mismatch(id, _, _) | DiffEntry::Match(id) => *id,
    });

    entries
}

// ── tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ledger_append_and_get() {
        let mut ledger = Ledger::new();
        let id = ledger.append("step1");
        let tx = ledger.get(id).unwrap();
        assert_eq!(tx.label, "step1");
        assert_eq!(tx.id, 0);
    }

    #[test]
    fn test_ledger_sequential_ids() {
        let mut ledger = Ledger::new();
        let id0 = ledger.append("a");
        let id1 = ledger.append("b");
        assert_eq!(id0, 0);
        assert_eq!(id1, 1);
        assert_eq!(ledger.len(), 2);
    }

    #[test]
    fn test_ledger_append_tx() {
        let mut ledger = Ledger::new();
        let tx = SimTransaction::new(5, "custom").with_input(vec![1, 2, 3]);
        ledger.append_tx(tx);
        assert_eq!(ledger.get(5).unwrap().input, vec![1, 2, 3]);
    }

    #[test]
    fn test_ledger_truncate() {
        let mut ledger = Ledger::new();
        ledger.append("a");
        ledger.append("b");
        ledger.append("c");
        let removed = ledger.truncate(1);
        assert_eq!(removed.len(), 2);
        assert_eq!(ledger.len(), 1);
    }

    #[test]
    fn test_ledger_truncate_noop() {
        let mut ledger = Ledger::new();
        ledger.append("a");
        let removed = ledger.truncate(10);
        assert!(removed.is_empty());
        assert_eq!(ledger.len(), 1);
    }

    #[test]
    fn test_replay_all_pass() {
        let mut ledger = Ledger::new();
        ledger.append_tx(SimTransaction::new(0, "ok").with_output(vec![42]));
        ledger.append_tx(SimTransaction::new(1, "ok2").with_output(vec![43]));
        let result = replay(&ledger, |_tx| Ok(()));
        assert_eq!(result.passed, 2);
        assert_eq!(result.failed, 0);
    }

    #[test]
    fn test_replay_with_failure() {
        let mut ledger = Ledger::new();
        ledger.append_tx(SimTransaction::new(0, "good").with_output(vec![1]));
        ledger.append_tx(SimTransaction::new(1, "bad").with_output(vec![0]));
        let result = replay(&ledger, |tx| {
            if tx.output[0] == 0 {
                Err("zero output".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(result.passed, 1);
        assert_eq!(result.failed, 1);
        assert_eq!(result.failures[0].0, 1);
    }

    #[test]
    fn test_diff_identical_ledgers() {
        let mut l1 = Ledger::new();
        l1.append("a");
        l1.append("b");
        let mut l2 = Ledger::new();
        l2.append("a");
        l2.append("b");
        let diffs = diff_ledgers(&l1, &l2);
        assert!(diffs.iter().all(|d| matches!(d, DiffEntry::Match(_))));
    }

    #[test]
    fn test_diff_right_only() {
        let mut l1 = Ledger::new();
        l1.append("a");
        let mut l2 = Ledger::new();
        l2.append("a");
        l2.append("b");
        let diffs = diff_ledgers(&l1, &l2);
        assert!(diffs.iter().any(|d| matches!(d, DiffEntry::RightOnly(1, _))));
    }

    #[test]
    fn test_diff_left_only() {
        let mut l1 = Ledger::new();
        l1.append("a");
        l1.append("b");
        let mut l2 = Ledger::new();
        l2.append("a");
        let diffs = diff_ledgers(&l1, &l2);
        assert!(diffs.iter().any(|d| matches!(d, DiffEntry::LeftOnly(1, _))));
    }

    #[test]
    fn test_transaction_builder() {
        let tx = SimTransaction::new(0, "test")
            .with_input(vec![1])
            .with_output(vec![2])
            .with_mutation("key", "val");
        assert_eq!(tx.input, vec![1]);
        assert_eq!(tx.output, vec![2]);
        assert_eq!(tx.mutations.get("key"), Some(&"val".to_string()));
    }

    #[test]
    fn test_ledger_empty() {
        let ledger = Ledger::new();
        assert!(ledger.is_empty());
        assert_eq!(ledger.len(), 0);
    }
}
