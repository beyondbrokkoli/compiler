//! The Absent fact (Card 13c, `--nil=minimal`): per allocation site,
//! statement-order unions — the written const keys, the dynamic-write
//! kill, the escape kill — and the read candidates proven absent against
//! the converged maps after the walk's fixpoint. Everything here is
//! gated on the flag: the default surface records nothing and sees
//! nothing (the design's ungated movement is deferred to D1).

use super::facts::NilKey;
use super::{Analyzer, GhostKey, Recorded};
use crate::ast::{Expr, NodeId};
use crate::shape::core::{is_ghost, is_root};
use crate::shape::helpers::const_key_value;
use crate::shape::ty::Ty;
use crate::surface::NilMode;
use std::collections::BTreeSet;

impl Analyzer {
    pub(super) fn nil_gate(&self) -> bool {
        self.surface.nil_mode() == NilMode::Minimal
    }

    /// The site a nil fact lands on: root and boundary sentinels carry no
    /// allocation, a ghost resolves to the row it displaced (a store
    /// through a displaced row writes the same allocation).
    fn nil_real_site(&self, s: usize) -> Option<usize> {
        if is_root(&s) {
            None
        } else if is_ghost(&s) {
            self.lattice.ghost_site.get(&s).copied()
        } else {
            Some(s)
        }
    }

    fn nil_key(key: &GhostKey) -> NilKey {
        match key {
            GhostKey::Int(slot) => NilKey::Int(*slot),
            GhostKey::Str(name) => NilKey::Str(name.clone()),
        }
    }

    /// A const key lands in its lane's written set.
    pub(super) fn note_nil_write(&mut self, site: usize, key: &NilKey) {
        if !self.nil_gate() {
            return;
        }
        match key {
            NilKey::Int(slot) => {
                self.reads
                    .nil_written_int
                    .entry(site)
                    .or_default()
                    .insert(*slot);
            }
            NilKey::Str(name) => {
                self.reads
                    .nil_written_str
                    .entry(site)
                    .or_default()
                    .insert(name.clone());
            }
        }
    }

    /// A key that does not fold kills its lane's proofs on the site. The
    /// lane follows the key's type; an unknown-typed key could be either
    /// lane, so both die.
    pub(super) fn note_nil_dyn(&mut self, site: usize, kty: &Ty) {
        if !self.nil_gate() {
            return;
        }
        match kty {
            Ty::Str => {
                self.reads.nil_dyn_str.insert(site);
            }
            Ty::Int => {
                self.reads.nil_dyn_int.insert(site);
            }
            _ => {
                self.reads.nil_dyn_str.insert(site);
                self.reads.nil_dyn_int.insert(site);
            }
        }
    }

    /// A store `obj[key] = value`: the key folds to its lane's written
    /// set, or kills the lane. Sites resolve through the alias set.
    pub(super) fn note_nil_store(&mut self, sites: &BTreeSet<usize>, key: &Expr, kty: &Ty) {
        if !self.nil_gate() {
            return;
        }
        let real: Vec<usize> = sites
            .iter()
            .copied()
            .filter_map(|s| self.nil_real_site(s))
            .collect();
        if real.is_empty() {
            return;
        }
        match key {
            Expr::String { value, .. } => {
                for s in real {
                    self.note_nil_write(s, &NilKey::Str(value.clone()));
                }
            }
            _ => match const_key_value(key, self.surface.index_base()) {
                Some(slot) => {
                    for s in real {
                        self.note_nil_write(s, &NilKey::Int(slot));
                    }
                }
                None => {
                    for s in real {
                        self.note_nil_dyn(s, kty);
                    }
                }
            },
        }
    }

    /// A table value reached a call, a closure, another table, or a
    /// return: every proof on its allocation dies.
    pub(super) fn note_nil_escape(&mut self, sites: impl IntoIterator<Item = usize>) {
        if !self.nil_gate() {
            return;
        }
        for s in sites {
            if let Some(site) = self.nil_real_site(s) {
                self.reads.nil_escaped.insert(site);
            }
        }
    }

    /// A const-key read is a candidate: proven absent only if every site
    /// it can read still proves the key absent after convergence.
    pub(super) fn note_nil_read(&mut self, node: NodeId, sites: &BTreeSet<usize>, key: &GhostKey) {
        if !self.nil_gate() {
            return;
        }
        let k = Self::nil_key(key);
        let real: Vec<usize> = sites
            .iter()
            .copied()
            .filter_map(|s| self.nil_real_site(s))
            .collect();
        let entry = self.reads.nil_read_candidates.entry(node).or_default();
        for s in real {
            entry.insert((s, k.clone()));
        }
    }
}

impl Recorded {
    /// The post-fixpoint evaluation: a candidate read is in nil_reads
    /// when every (site, key) pair still proves absence — not escaped,
    /// no dynamic write in the key's lane, the key unwritten. The
    /// accumulators are empty on the default surface (every recorder is
    /// gated), so the evaluation needs no gate of its own.
    pub(super) fn evaluate_nil_reads(&self) -> BTreeSet<NodeId> {
        let mut out = BTreeSet::new();
        for (node, pairs) in &self.reads.nil_read_candidates {
            // no resolvable sites proves nothing — an empty candidate set
            // must never read as "absent everywhere"
            if pairs.is_empty() {
                continue;
            }
            let proven = pairs.iter().all(|(site, key)| {
                if self.reads.nil_escaped.contains(site) {
                    return false;
                }
                match key {
                    NilKey::Int(slot) => {
                        !self.reads.nil_dyn_int.contains(site)
                            && !self
                                .reads
                                .nil_written_int
                                .get(site)
                                .is_some_and(|w| w.contains(slot))
                    }
                    NilKey::Str(name) => {
                        !self.reads.nil_dyn_str.contains(site)
                            && !self
                                .reads
                                .nil_written_str
                                .get(site)
                                .is_some_and(|w| w.contains(name))
                    }
                }
            });
            if proven {
                out.insert(*node);
            }
        }
        out
    }
}
