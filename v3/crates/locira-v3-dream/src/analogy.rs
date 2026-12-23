use locira_v3_schema::{
    Archetype, BondElementClass, MechanismEdge, MechanismEdgeRel, PortRole, StoredAnalogy, V3Store,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;

/// Domain-stripped Bond Graph structural signature for Gentner Structure-Mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuralSignature {
    pub archetype_id: String,
    pub bond_class: BondElementClass,
    pub port_roles: BTreeMap<PortRole, usize>,
    pub has_dissipative_regime: bool,
    pub has_locking_regime: bool,
    pub is_multi_regime: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscoveredAnalogy {
    pub archetype_a: String,
    pub archetype_b: String,
    pub domain_a: String,
    pub domain_b: String,
    pub bond_class: String,
    pub score: f64,
    pub summary: String,
    pub port_mappings: Vec<(String, String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SleepAnalogyReport {
    pub pairs_evaluated: usize,
    pub analogies_found: usize,
    pub analogies: Vec<DiscoveredAnalogy>,
    pub latency_us: u64,
}

pub fn extract_signature(a: &Archetype) -> StructuralSignature {
    let mut port_roles: BTreeMap<PortRole, usize> = BTreeMap::new();
    for p in &a.ports {
        *port_roles.entry(p.role).or_insert(0) += 1;
    }
    let has_dissipative_regime = a.regimes.iter().any(|r| r.dissipates_energy);
    let has_locking_regime = a.regimes.iter().any(|r| r.locks_ports);
    let is_multi_regime = a.regimes.len() >= 2;
    StructuralSignature {
        archetype_id: a.id.clone(),
        bond_class: a.bond_class,
        port_roles,
        has_dissipative_regime,
        has_locking_regime,
        is_multi_regime,
    }
}

fn role_multiset_jaccard(a: &BTreeMap<PortRole, usize>, b: &BTreeMap<PortRole, usize>) -> f64 {
    let mut inter = 0usize;
    let mut uni = 0usize;
    let keys: std::collections::BTreeSet<PortRole> = a.keys().chain(b.keys()).copied().collect();
    for k in keys {
        let ca = a.get(&k).copied().unwrap_or(0);
        let cb = b.get(&k).copied().unwrap_or(0);
        inter += ca.min(cb);
        uni += ca.max(cb);
    }
    if uni == 0 {
        1.0
    } else {
        inter as f64 / uni as f64
    }
}

/// Compare two archetypes from DIFFERENT physical domains strictly by their abstract
/// Bond Graph element class, port-role topology, and operating-regime signature.
pub fn compute_structural_analogy(a: &Archetype, b: &Archetype) -> Option<DiscoveredAnalogy> {
    if a.id == b.id || a.primary_domain == b.primary_domain {
        return None;
    }
    let sa = extract_signature(a);
    let sb = extract_signature(b);

    let class_score = if sa.bond_class == sb.bond_class { 1.0 } else { 0.0 };
    if class_score == 0.0 {
        return None;
    }
    let role_score = role_multiset_jaccard(&sa.port_roles, &sb.port_roles);

    let mut regime_hits = 0.0;
    if sa.has_dissipative_regime == sb.has_dissipative_regime {
        regime_hits += 1.0;
    }
    if sa.has_locking_regime == sb.has_locking_regime {
        regime_hits += 1.0;
    }
    if sa.is_multi_regime == sb.is_multi_regime {
        regime_hits += 1.0;
    }
    let regime_score = regime_hits / 3.0;

    let score = (0.55 * class_score + 0.30 * role_score + 0.15 * regime_score).clamp(0.0, 1.0);

    // Build explicit port mappings pairing ports sharing identical domain-agnostic PortRole.
    let mut port_mappings = Vec::new();
    let mut used_b = vec![false; b.ports.len()];
    for pa in &a.ports {
        if let Some((idx, pb)) = b
            .ports
            .iter()
            .enumerate()
            .find(|(i, pb)| !used_b[*i] && pb.role == pa.role)
        {
            used_b[idx] = true;
            port_mappings.push((pa.name.clone(), pb.name.clone(), pa.role.as_str().to_string()));
        }
    }

    let (arch_a, arch_b, dom_a, dom_b, mapped) = if a.id <= b.id {
        (
            a.id.clone(),
            b.id.clone(),
            a.primary_domain.as_str().to_string(),
            b.primary_domain.as_str().to_string(),
            port_mappings,
        )
    } else {
        (
            b.id.clone(),
            a.id.clone(),
            b.primary_domain.as_str().to_string(),
            a.primary_domain.as_str().to_string(),
            port_mappings
                .into_iter()
                .map(|(pa, pb, role)| (pb, pa, role))
                .collect(),
        )
    };

    let summary = format!(
        "Both act as {} ({} <-> {}) with {:.0}% structural port/regime isomorphism.",
        sa.bond_class.as_str(),
        dom_a,
        dom_b,
        score * 100.0
    );

    Some(DiscoveredAnalogy {
        archetype_a: arch_a,
        archetype_b: arch_b,
        domain_a: dom_a,
        domain_b: dom_b,
        bond_class: sa.bond_class.as_str().to_string(),
        score,
        summary,
        port_mappings: mapped,
    })
}

/// Sleep consolidation pass: scan cross-domain archetype pairs grouped by `bond_class`,
/// keeping ALL 111 canonical core×core pairs uncapped while sampling diverse pack representatives
/// per domain, then persist analogies & `AnalogousTo` edges in one SQLite transaction.
pub fn sleep_discover_analogies(store: &V3Store, min_score: f64) -> Result<SleepAnalogyReport> {
    use std::collections::HashSet;

    const MAX_REP_PER_DOMAIN: usize = 8;
    const MAX_PAIR_ANALOGIES: usize = 12;

    let t0 = Instant::now();
    let archs = store.list_archetypes()?;
    let base_ids = locira_v3_schema::core_base_ids();
    let now = chrono::Utc::now().to_rfc3339();

    let mut by_class: BTreeMap<BondElementClass, Vec<&Archetype>> = BTreeMap::new();
    for a in &archs {
        by_class.entry(a.bond_class).or_default().push(a);
    }

    let mut pairs_evaluated = 0usize;
    let mut seen_pairs: HashSet<(String, String)> = HashSet::new();
    let mut analogies: Vec<DiscoveredAnalogy> = Vec::new();

    for (bc, group) in by_class {
        let mut core_items: Vec<&Archetype> = Vec::new();
        let mut pack_by_domain: BTreeMap<String, Vec<&Archetype>> = BTreeMap::new();
        for a in group {
            if base_ids.contains(&a.id) {
                core_items.push(a);
            } else {
                pack_by_domain
                    .entry(a.primary_domain.as_str().to_string())
                    .or_default()
                    .push(a);
            }
        }
        core_items.sort_by(|a, b| a.id.cmp(&b.id));

        // Pick up to MAX_REP_PER_DOMAIN diverse pack representatives per domain (distinct categories first)
        let mut reps: Vec<&Archetype> = Vec::new();
        for (_dom, mut list) in pack_by_domain {
            list.sort_by(|a, b| a.category.cmp(&b.category).then_with(|| a.id.cmp(&b.id)));
            let mut picked_cats: HashSet<&str> = HashSet::new();
            let mut chosen: Vec<&Archetype> = Vec::with_capacity(MAX_REP_PER_DOMAIN);
            let mut deferred: Vec<&Archetype> = Vec::new();
            for item in list {
                if chosen.len() >= MAX_REP_PER_DOMAIN {
                    break;
                }
                if picked_cats.insert(item.category.as_str()) {
                    chosen.push(item);
                } else {
                    deferred.push(item);
                }
            }
            for item in deferred {
                if chosen.len() >= MAX_REP_PER_DOMAIN {
                    break;
                }
                chosen.push(item);
            }
            reps.extend(chosen);
        }

        let mut pool: Vec<(&Archetype, bool)> = Vec::with_capacity(core_items.len() + reps.len());
        for a in core_items {
            pool.push((a, true));
        }
        for a in reps {
            pool.push((a, false));
        }

        let mut pair_counts: BTreeMap<(BondElementClass, String, String), usize> = BTreeMap::new();
        for i in 0..pool.len() {
            for j in (i + 1)..pool.len() {
                let (aa, is_core_a) = pool[i];
                let (ab, is_core_b) = pool[j];
                if aa.primary_domain == ab.primary_domain {
                    continue;
                }
                pairs_evaluated += 1;
                let both_core = is_core_a && is_core_b;
                let (d1, d2) = if aa.primary_domain.as_str() <= ab.primary_domain.as_str() {
                    (
                        aa.primary_domain.as_str().to_string(),
                        ab.primary_domain.as_str().to_string(),
                    )
                } else {
                    (
                        ab.primary_domain.as_str().to_string(),
                        aa.primary_domain.as_str().to_string(),
                    )
                };
                if !both_core {
                    let cur = pair_counts.get(&(bc, d1.clone(), d2.clone())).copied().unwrap_or(0);
                    if cur >= MAX_PAIR_ANALOGIES {
                        continue;
                    }
                }
                if let Some(an) = compute_structural_analogy(aa, ab) {
                    if an.score >= min_score {
                        let key = (an.archetype_a.clone(), an.archetype_b.clone());
                        if seen_pairs.insert(key) {
                            if !both_core {
                                *pair_counts.entry((bc, d1, d2)).or_insert(0) += 1;
                            }
                            analogies.push(an);
                        }
                    }
                }
            }
        }
    }

    analogies.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.archetype_a.cmp(&b.archetype_a))
            .then_with(|| a.archetype_b.cmp(&b.archetype_b))
    });

    let mut stored_list = Vec::with_capacity(analogies.len());
    let mut edge_list = Vec::with_capacity(analogies.len() * 2);
    for an in &analogies {
        stored_list.push(StoredAnalogy {
            id: format!("an::{}::{}", an.archetype_a, an.archetype_b),
            archetype_a: an.archetype_a.clone(),
            archetype_b: an.archetype_b.clone(),
            domain_a: an.domain_a.clone(),
            domain_b: an.domain_b.clone(),
            score: an.score,
            bond_class: an.bond_class.clone(),
            summary: an.summary.clone(),
            mappings: an.port_mappings.clone(),
            discovered_at: now.clone(),
        });
        edge_list.push(MechanismEdge::new(
            &an.archetype_a,
            &an.archetype_b,
            MechanismEdgeRel::AnalogousTo,
            an.score,
            &an.summary,
        ));
        edge_list.push(MechanismEdge::new(
            &an.archetype_b,
            &an.archetype_a,
            MechanismEdgeRel::AnalogousTo,
            an.score,
            &an.summary,
        ));
    }
    store.save_analogies_batch(&stored_list, &edge_list)?;

    Ok(SleepAnalogyReport {
        pairs_evaluated,
        analogies_found: analogies.len(),
        analogies,
        latency_us: t0.elapsed().as_micros() as u64,
    })
}
