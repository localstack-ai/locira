use crate::config::InternWeights;
use crate::types::InternId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    HowToProcedure,
    WhyHistory,
    VisualMedia,
    CrossProject,
    ExactFact,
    BroadRecall,
}

impl Intent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HowToProcedure => "how_to_procedure",
            Self::WhyHistory => "why_history",
            Self::VisualMedia => "visual_media",
            Self::CrossProject => "cross_project",
            Self::ExactFact => "exact_fact",
            Self::BroadRecall => "broad_recall",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "how_to_procedure" => Some(Self::HowToProcedure),
            "why_history" => Some(Self::WhyHistory),
            "visual_media" => Some(Self::VisualMedia),
            "cross_project" => Some(Self::CrossProject),
            "exact_fact" => Some(Self::ExactFact),
            "broad_recall" => Some(Self::BroadRecall),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RoutingPlan {
    pub intent: Intent,
    pub weights: [f32; 7],
    pub allow_rerank_skip: bool,
    pub run_round2_cross_project: bool,
}

pub struct IntentRouter;

impl IntentRouter {
    /// Classify query intent in < 1ms using zero-allocation lexical heuristics.
    pub fn route(
        query: &str,
        has_image: bool,
        intent_override: Option<&str>,
        known_project_names: &[String],
        base: &InternWeights,
    ) -> RoutingPlan {
        let intent = intent_override
            .and_then(Intent::from_str)
            .unwrap_or_else(|| Self::classify(query, has_image, known_project_names));

        let multipliers = match intent {
            Intent::HowToProcedure => [1.35, 0.50, 0.85, 0.95, 0.90, 1.10, 1.20],
            Intent::WhyHistory => [0.95, 0.40, 0.75, 0.90, 1.15, 1.35, 0.85],
            Intent::VisualMedia => [0.60, 1.60, 0.85, 0.65, 1.05, 0.70, 0.60],
            Intent::CrossProject => [1.50, 0.65, 0.80, 0.95, 1.20, 0.80, 0.80],
            Intent::ExactFact => [1.10, 0.30, 1.45, 0.55, 0.60, 0.60, 0.90],
            Intent::BroadRecall => [1.00, 0.80, 0.90, 1.00, 0.95, 0.95, 1.00],
        };

        let base_arr = [
            base.permanent,
            base.visual,
            base.archivist,
            base.associator,
            base.connector,
            base.historian,
            base.auditor,
        ];

        let mut weights = [1.0f32; 7];
        for i in 0..7 {
            weights[i] = base_arr[i] * multipliers[i];
        }

        RoutingPlan {
            intent,
            weights,
            allow_rerank_skip: matches!(intent, Intent::ExactFact | Intent::VisualMedia),
            run_round2_cross_project: matches!(
                intent,
                Intent::CrossProject | Intent::BroadRecall | Intent::HowToProcedure
            ),
        }
    }

    pub fn weight_for(weights: &[f32; 7], intern: InternId) -> f32 {
        match intern {
            InternId::Permanent => weights[0],
            InternId::Visual => weights[1],
            InternId::Archivist => weights[2],
            InternId::Associator => weights[3],
            InternId::Connector => weights[4],
            InternId::Historian => weights[5],
            InternId::Auditor => weights[6],
        }
    }

    fn classify(query: &str, has_image: bool, known_project_names: &[String]) -> Intent {
        if has_image {
            return Intent::VisualMedia;
        }
        let q = query.to_ascii_lowercase();

        for name in known_project_names {
            if !name.is_empty() && q.contains(&name.to_ascii_lowercase()) {
                return Intent::CrossProject;
            }
        }
        if q.contains("other project") || q.contains("earlier project") || q.contains("other repo")
        {
            return Intent::CrossProject;
        }

        if q.contains("photo")
            || q.contains("picture")
            || q.contains("screenshot")
            || q.contains("diagram")
            || q.contains("image")
            || q.contains("video")
            || q.contains("audio")
            || q.contains("recording")
        {
            return Intent::VisualMedia;
        }

        if q.starts_with("how ")
            || q.contains("how to")
            || q.contains("fix ")
            || q.contains("deploy")
            || q.contains("setup")
            || q.contains("workflow")
            || q.contains("playbook")
        {
            return Intent::HowToProcedure;
        }

        if q.starts_with("why ")
            || q.contains("decision")
            || q.contains("history")
            || q.contains("when did")
            || q.contains("last week")
        {
            return Intent::WhyHistory;
        }

        if q.contains('"')
            || q.contains("what port")
            || q.contains("what key")
            || q.contains("http://")
            || q.contains("https://")
            || (q.split_whitespace().count() <= 3
                && (q.contains('_') || q.contains("::") || q.contains('/')))
        {
            return Intent::ExactFact;
        }

        Intent::BroadRecall
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_expected_intents() {
        let base = InternWeights::default();
        let projs = vec!["UniverseViewer".to_string()];
        assert_eq!(
            IntentRouter::route("how to fix CORS error", false, None, &projs, &base).intent,
            Intent::HowToProcedure
        );
        assert_eq!(
            IntentRouter::route("why did we drop Redis", false, None, &projs, &base).intent,
            Intent::WhyHistory
        );
        assert_eq!(
            IntentRouter::route("find rig photo", false, None, &projs, &base).intent,
            Intent::VisualMedia
        );
        assert_eq!(
            IntentRouter::route("how did UniverseViewer render", false, None, &projs, &base).intent,
            Intent::CrossProject
        );
        assert_eq!(
            IntentRouter::route("what port does ui use", false, None, &projs, &base).intent,
            Intent::ExactFact
        );
    }
}
