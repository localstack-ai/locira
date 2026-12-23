use crate::analogy::sleep_discover_analogies;
use crate::compiler::compile_thought_to_model;
use crate::discover::{run_dream_discovery, DreamDiscoveryRequest};
use anyhow::Result;
use locira_v3_physics::{
    build_automatic_transmission, build_hydraulic_press, build_manual_parallel_gearbox,
    build_novel_coaxial_torque_splitter, check_mental_model, AutoTransMode, MentalModel,
};
use locira_v3_schema::{deduce_from_boundaries, parse_boundary_spec, V3Store};
use locira_v3_spatial::{
    check_spatial_assembly, expand_mental_model_to_3d, render_cutaway_png, render_isometric_png,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum V3VerbCall {
    Deduce { query: String },
    CheckModel { model: String },
    Picture { view: String, model: Option<String> },
    Analogy { target: String },
    Compile { query: String },
    Dream { problem: String, scenario: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V3VerbOutput {
    pub op: String,
    pub inner_voice: String,
    pub data: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub png_byte_len: Option<usize>,
    #[serde(skip)]
    pub png_bytes: Option<Vec<u8>>,
}

fn bracket_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?is)\[\s*(?P<op>deduce|check_model|picture|analogy|compile|dream)(?:\s+(?:"(?P<dq>[^"\n]+)"|'(?P<sq>[^'\n]+)'|(?P<bare>[^\]]+)))?\s*\]"#,
        )
        .expect("valid v3 bracket verb regex")
    })
}

fn xml_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<brain\s+([^>]*?)/?>"#).expect("valid v3 xml verb regex")
    })
}

fn attr_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"([a-zA-Z_][a-zA-Z0-9_-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`/]+))"#)
            .expect("valid attr regex")
    })
}

/// Parse Callosa-compatible bracket (`[deduce "..."]`) or XML (`<brain op="deduce" query="..." />`) verbs.
pub fn parse_v3_verb(text: &str) -> Option<V3VerbCall> {
    if let Some(cap) = xml_re().captures(text) {
        let blob = cap.get(1)?.as_str();
        let mut op = None;
        let mut query = None;
        let mut model = None;
        let mut view = None;
        let mut target = None;
        let mut scenario = None;
        for ac in attr_re().captures_iter(blob) {
            let k = ac.get(1)?.as_str().to_ascii_lowercase();
            let v = ac
                .get(2)
                .or_else(|| ac.get(3))
                .or_else(|| ac.get(4))
                .map(|m| m.as_str().trim().to_string())
                .unwrap_or_default();
            match k.as_str() {
                "op" => op = Some(v.to_ascii_lowercase()),
                "query" | "problem" | "text" => query = Some(v),
                "model" => model = Some(v),
                "view" => view = Some(v),
                "target" | "archetype" => target = Some(v),
                "scenario" => scenario = Some(v),
                _ => {}
            }
        }
        match op.as_deref() {
            Some("deduce") => return Some(V3VerbCall::Deduce { query: query.unwrap_or_default() }),
            Some("check_model") => {
                return Some(V3VerbCall::CheckModel {
                    model: model.or(query).unwrap_or_else(|| "transmission:first".into()),
                })
            }
            Some("picture") => {
                return Some(V3VerbCall::Picture {
                    view: view.unwrap_or_else(|| "cutaway".into()),
                    model,
                })
            }
            Some("analogy") => {
                return Some(V3VerbCall::Analogy {
                    target: target.or(query).unwrap_or_default(),
                })
            }
            Some("compile") => {
                return Some(V3VerbCall::Compile {
                    query: query.or(target).unwrap_or_default(),
                })
            }
            Some("dream") => {
                return Some(V3VerbCall::Dream {
                    problem: query.unwrap_or_else(|| "Optimize transient damping".into()),
                    scenario,
                })
            }
            _ => {}
        }
    }

    if let Some(cap) = bracket_re().captures(text) {
        let op = cap.name("op")?.as_str().to_ascii_lowercase();
        let arg = cap
            .name("dq")
            .or_else(|| cap.name("sq"))
            .or_else(|| cap.name("bare"))
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default();
        return match op.as_str() {
            "deduce" => Some(V3VerbCall::Deduce { query: arg }),
            "check_model" => Some(V3VerbCall::CheckModel {
                model: if arg.is_empty() { "transmission:first".into() } else { arg },
            }),
            "picture" => Some(V3VerbCall::Picture {
                view: if arg.is_empty() { "cutaway".into() } else { arg },
                model: None,
            }),
            "analogy" => Some(V3VerbCall::Analogy { target: arg }),
            "compile" => Some(V3VerbCall::Compile { query: arg }),
            "dream" => Some(V3VerbCall::Dream {
                problem: if arg.is_empty() { "Optimize transient damping".into() } else { arg.clone() },
                scenario: if arg.is_empty() { None } else { Some(arg) },
            }),
            _ => None,
        };
    }

    None
}

fn resolve_named_model(name: &str, active: Option<&MentalModel>) -> MentalModel {
    let low = name.trim().to_ascii_lowercase();
    match low.as_str() {
        "transmission:first" | "transmission-1st" | "first" => {
            build_automatic_transmission(AutoTransMode::FirstGear)
        }
        "transmission:direct" | "transmission-direct" | "direct" => {
            build_automatic_transmission(AutoTransMode::DirectDrive)
        }
        "transmission:reverse" | "transmission-reverse" | "reverse" => {
            build_automatic_transmission(AutoTransMode::Reverse)
        }
        "transmission:slip" | "transmission-slip" | "slip" => {
            build_automatic_transmission(AutoTransMode::ShiftSlipping)
        }
        "transmission:bindup" | "transmission-bindup" | "bindup" => {
            build_automatic_transmission(AutoTransMode::BindUpFault)
        }
        "transmission:freewheel" | "transmission-freewheel" | "freewheel" => {
            build_automatic_transmission(AutoTransMode::FreewheelFault)
        }
        "manual" | "manual-gearbox" => build_manual_parallel_gearbox(),
        "novel" | "novel-splitter" | "splitter" => build_novel_coaxial_torque_splitter(),
        "hydraulic-press" | "press" => build_hydraulic_press(),
        _ => active
            .cloned()
            .unwrap_or_else(|| build_automatic_transmission(AutoTransMode::FirstGear)),
    }
}

/// Execute any v3 mid-thought verb against the SQLite graph, Physics kernel, and 3D renderer.
pub fn execute_v3_verb(
    store: &V3Store,
    active_model: Option<&MentalModel>,
    call: &V3VerbCall,
) -> Result<V3VerbOutput> {
    match call {
        V3VerbCall::Deduce { query } => {
            let spec = parse_boundary_spec(query);
            let rep = deduce_from_boundaries(store, &spec)?;
            let summary = format!(
                "<mem op=\"deduce\">Deduced {} functional slots & {} archetypes ({} proof steps): {}</mem>",
                rep.functional_slots.len(),
                rep.deduced_archetype_ids.len(),
                rep.proof_steps.len(),
                rep.deduced_archetype_ids.join(", ")
            );
            Ok(V3VerbOutput {
                op: "deduce".into(),
                inner_voice: summary,
                data: serde_json::to_value(rep)?,
                png_byte_len: None,
                png_bytes: None,
            })
        }
        V3VerbCall::CheckModel { model } => {
            let m = resolve_named_model(model, active_model);
            let phys = check_mental_model(&m);
            let asm = expand_mental_model_to_3d(&m);
            let spat = check_spatial_assembly(&m, &asm);
            let ratio_s = phys
                .kinematics
                .overall_ratio
                .map(|r| format!("{r:+.2}:1"))
                .unwrap_or_else(|| "UNCONSTRAINED".into());
            let inner = format!(
                "<mem op=\"check_model\">{} | ratio={ratio_s} | reaction={:.1} N*m | slip_heat={:.0} W | phys_valid={} ({} issues) | spatial_valid={} ({} issues)</mem>",
                m.name,
                phys.kinematics.reaction_torque_nm,
                phys.kinematics.total_slip_heat_watts,
                phys.valid,
                phys.violations.len(),
                spat.valid,
                spat.violations.len()
            );
            Ok(V3VerbOutput {
                op: "check_model".into(),
                inner_voice: inner,
                data: json!({
                    "model_id": m.id,
                    "physics": phys,
                    "spatial": spat,
                }),
                png_byte_len: None,
                png_bytes: None,
            })
        }
        V3VerbCall::Picture { view, model } => {
            let m = model
                .as_deref()
                .map(|n| resolve_named_model(n, active_model))
                .or_else(|| active_model.cloned())
                .unwrap_or_else(|| build_automatic_transmission(AutoTransMode::FirstGear));
            let phys = check_mental_model(&m);
            let asm = expand_mental_model_to_3d(&m);
            let spat = check_spatial_assembly(&m, &asm);
            let png = if view.eq_ignore_ascii_case("isometric") || view.eq_ignore_ascii_case("iso") {
                render_isometric_png(&asm, Some(&phys), Some(&spat), 640, 360)?
            } else {
                render_cutaway_png(&asm, Some(&phys), Some(&spat), 640, 360)?
            };
            let len = png.len();
            Ok(V3VerbOutput {
                op: "picture".into(),
                inner_voice: format!(
                    "<mem op=\"picture\">Rendered {view} mental image ({len} bytes PNG) for {} ({} parts).</mem>",
                    m.name,
                    asm.parts.len()
                ),
                data: json!({
                    "model_id": m.id,
                    "view": view,
                    "parts": asm.parts.len(),
                    "png_bytes": len,
                }),
                png_byte_len: Some(len),
                png_bytes: Some(png),
            })
        }
        V3VerbCall::Analogy { target } => {
            // Ensure sleep analogies are populated lazily
            if store.list_analogies(None)?.is_empty() {
                sleep_discover_analogies(store, 0.55)?;
            }
            let filter = if target.trim().is_empty() { None } else { Some(target.trim()) };
            let hits = store.list_analogies(filter)?;
            let top: Vec<String> = hits
                .iter()
                .take(4)
                .map(|a| format!("{} <-> {} ({:.0}%)", a.archetype_a, a.archetype_b, a.score * 100.0))
                .collect();
            Ok(V3VerbOutput {
                op: "analogy".into(),
                inner_voice: format!(
                    "<mem op=\"analogy\">{} cross-domain analogies: {}</mem>",
                    hits.len(),
                    top.join("; ")
                ),
                data: serde_json::to_value(&hits)?,
                png_byte_len: None,
                png_bytes: None,
            })
        }
        V3VerbCall::Compile { query } => {
            let compiled = compile_thought_to_model(query);
            Ok(V3VerbOutput {
                op: "compile".into(),
                inner_voice: format!(
                    "<mem op=\"compile\">{}</mem>",
                    compiled.intuition_block
                ),
                data: serde_json::to_value(&compiled)?,
                png_byte_len: None,
                png_bytes: None,
            })
        }
        V3VerbCall::Dream { problem, scenario } => {
            let sc = scenario.clone().unwrap_or_else(|| "hydraulic".into());
            let rep = run_dream_discovery(
                store,
                &DreamDiscoveryRequest {
                    problem: problem.clone(),
                    base_scenario: sc,
                    num_mutations: 32,
                },
            )?;
            let top_titles: Vec<String> = rep
                .top_hypotheses
                .iter()
                .take(3)
                .map(|h| format!("{} ({:.2})", h.title, h.combined_score))
                .collect();
            Ok(V3VerbOutput {
                op: "dream".into(),
                inner_voice: format!(
                    "<mem op=\"dream\">Evaluated {} candidates ({} rejected by physics, {} top survivors): {}</mem>",
                    rep.total_evaluated,
                    rep.rejected_physics_count,
                    rep.top_hypotheses.len(),
                    top_titles.join("; ")
                ),
                data: serde_json::to_value(&rep)?,
                png_byte_len: None,
                png_bytes: None,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analogy::sleep_discover_analogies;
    use crate::thalamus::{scan_clause_for_physical_risk, ThalamusScanInput};

    fn seeded_store() -> V3Store {
        let s = V3Store::open_in_memory().unwrap();
        s.seed_core_library().unwrap();
        s
    }

    #[test]
    fn sleep_discovers_expected_cross_domain_analogies() {
        let store = seeded_store();
        let report = sleep_discover_analogies(&store, 0.55).unwrap();
        assert!(report.analogies_found >= 6, "found only {}", report.analogies_found);

        let has_pair = |x: &str, y: &str| {
            report.analogies.iter().any(|a| {
                (a.archetype_a == x && a.archetype_b == y)
                    || (a.archetype_a == y && a.archetype_b == x)
            })
        };

        assert!(has_pair("hydraulic_spool_valve", "mosfet_transistor"));
        assert!(has_pair("hydraulic_check_valve", "diode"));
        assert!(has_pair("one_way_sprag_clutch", "diode"));
        assert!(has_pair("flywheel", "inductor"));
        assert!(has_pair("hydraulic_accumulator", "capacitor"));
        assert!(has_pair("spur_gear", "electrical_transformer"));
        assert!(
            has_pair("planetary_gearset", "hydraulic_flow_divider")
                || has_pair("planetary_gearset", "opamp_summer")
        );

        // Idempotent second pass
        let report2 = sleep_discover_analogies(&store, 0.55).unwrap();
        assert_eq!(report.analogies_found, report2.analogies_found);
    }

    #[test]
    fn thalamus_triggers_on_physical_guessing_and_stays_quiet_otherwise() {
        let risky = scan_clause_for_physical_risk(&ThalamusScanInput {
            clause: "I think both clutches can lock at the same time inside the planetary gear housing and probably still spin freely".into(),
            recent_verbs: Vec::new(),
            active_model_checked: false,
        });
        assert!(risky.fire && risky.rho >= 1.0);
        assert!(risky.recommended_verb.is_some());

        let software = scan_clause_for_physical_risk(&ThalamusScanInput {
            clause: "We should refactor the JSON parser to avoid allocating an extra String vector".into(),
            recent_verbs: Vec::new(),
            active_model_checked: false,
        });
        assert!(!software.fire);

        let suppressed = scan_clause_for_physical_risk(&ThalamusScanInput {
            clause: "I think both clutches lock inside the planetary gear housing".into(),
            recent_verbs: Vec::new(),
            active_model_checked: true,
        });
        assert!(!suppressed.fire);
    }

    #[test]
    fn parses_and_executes_all_four_verbs_in_bracket_and_xml() {
        let store = seeded_store();

        let v1 = parse_v3_verb(r#"[deduce "rigid case with input and output shafts automatic"]"#).unwrap();
        let o1 = execute_v3_verb(&store, None, &v1).unwrap();
        assert_eq!(o1.op, "deduce");
        assert!(o1.inner_voice.contains("wet_clutch_pack"));

        let v2 = parse_v3_verb(r#"<brain op="check_model" model="transmission:bindup" />"#).unwrap();
        let o2 = execute_v3_verb(&store, None, &v2).unwrap();
        assert_eq!(o2.op, "check_model");
        assert!(o2.inner_voice.contains("phys_valid=false"));

        let v3 = parse_v3_verb("[picture cutaway]").unwrap();
        let o3 = execute_v3_verb(&store, None, &v3).unwrap();
        assert_eq!(o3.op, "picture");
        assert!(o3.png_byte_len.unwrap() > 1000);

        let v4 = parse_v3_verb(r#"<brain op="analogy" target="flywheel" />"#).unwrap();
        let o4 = execute_v3_verb(&store, None, &v4).unwrap();
        assert_eq!(o4.op, "analogy");
        assert!(o4.inner_voice.contains("inductor"));

        // End-to-end Thalamus -> emitted [compile "..."] verb -> execution
        let sig = scan_clause_for_physical_risk(&ThalamusScanInput {
            clause: "Drop a wet steak covered in moisture straight onto a hot 260 C skillet".into(),
            recent_verbs: Vec::new(),
            active_model_checked: false,
        });
        assert!(sig.fire);
        let rec = sig.recommended_verb.expect("recommended verb");
        let v5 = parse_v3_verb(&rec).expect("thalamus verb parses");
        let o5 = execute_v3_verb(&store, None, &v5).unwrap();
        assert_eq!(o5.op, "compile");
        assert!(o5.inner_voice.contains("PHASE_CLAMP_PINNED"));

        // XML dream verb
        let v6 = parse_v3_verb(r#"<brain op="dream" problem="Cool EV battery pack" scenario="battery" />"#).unwrap();
        let o6 = execute_v3_verb(&store, None, &v6).unwrap();
        assert_eq!(o6.op, "dream");
        assert!(o6.inner_voice.contains("rejected by physics"));
    }
}
