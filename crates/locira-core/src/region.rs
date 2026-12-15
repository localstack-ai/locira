use crate::types::{BrainRegion, ItemKind, LessonStage, Modality, StoreTarget};

/// Deterministic neuroanatomical region assignment following SPEC Section 4.1 priority order.
#[allow(clippy::too_many_arguments)]
pub fn assign_brain_region(
    kind: ItemKind,
    modality: Modality,
    store: StoreTarget,
    lesson_stage: Option<LessonStage>,
    quarantined: bool,
    trust_score: f64,
    ephemeral: bool,
    pinned: bool,
    region_override: Option<BrainRegion>,
) -> BrainRegion {
    if let Some(region) = region_override {
        return region;
    }

    // Priority 1: Amygdala — threat/failure alarms & untrusted quarantine
    if quarantined
        || kind == ItemKind::Warning
        || (matches!(kind, ItemKind::Lesson | ItemKind::Playbook) && trust_score < 0.50)
    {
        return BrainRegion::Amygdala;
    }

    // Priority 2: Occipital — visual cortex
    if matches!(modality, Modality::Image | Modality::Video)
        || matches!(kind, ItemKind::Image | ItemKind::Video | ItemKind::Keyframe)
    {
        return BrainRegion::Occipital;
    }

    // Priority 3: Temporal — auditory & language cortex
    if matches!(modality, Modality::Audio | Modality::Document)
        || matches!(kind, ItemKind::Audio | ItemKind::Document)
    {
        return BrainRegion::Temporal;
    }

    // Priority 4: Basal Ganglia — graduated procedural skills & playbooks (3/3+)
    if matches!(kind, ItemKind::Lesson | ItemKind::Playbook)
        && lesson_stage == Some(LessonStage::Graduated)
    {
        return BrainRegion::BasalGanglia;
    }

    // Priority 5: Prefrontal Cortex — executive control, deadlines (Comets), rules, preferences
    if ephemeral
        || matches!(kind, ItemKind::Preference | ItemKind::Rule | ItemKind::Comet)
        || (pinned && store == StoreTarget::Permanent)
    {
        return BrainRegion::Pfc;
    }

    // Priority 6: Neocortex — always-on permanent semantic knowledge & project portals
    if store == StoreTarget::Permanent
        || matches!(
            kind,
            ItemKind::Fact | ItemKind::Decision | ItemKind::ProjectRef | ItemKind::Person
        ) && store == StoreTarget::Permanent
    {
        return BrainRegion::Neocortex;
    }

    // Priority 7: Hippocampus — active project consolidation hub & candidate/probationary lessons
    BrainRegion::Hippocampus
}

/// Content-aware cognitive classifier for untyped memories (e.g., imported facts/episodes)
/// so Sleep Consolidation sorts memories cleanly into their real anatomical lobes.
#[allow(clippy::too_many_arguments)]
pub fn classify_content_kind_and_region(
    current_kind: ItemKind,
    modality: Modality,
    store: StoreTarget,
    lesson_stage: Option<LessonStage>,
    quarantined: bool,
    trust_score: f64,
    ephemeral: bool,
    pinned: bool,
    tier: &str,
    decay_score: f64,
    title: &str,
    content: &str,
) -> (ItemKind, BrainRegion) {
    let _ = (tier, decay_score);
    // Preserve strong structural signals first
    if quarantined
        || current_kind == ItemKind::Warning
        || (matches!(current_kind, ItemKind::Lesson | ItemKind::Playbook) && trust_score < 0.50)
    {
        return (current_kind, BrainRegion::Amygdala);
    }
    if matches!(modality, Modality::Image | Modality::Video)
        || matches!(current_kind, ItemKind::Image | ItemKind::Video | ItemKind::Keyframe)
    {
        return (current_kind, BrainRegion::Occipital);
    }
    if matches!(modality, Modality::Audio | Modality::Document)
        || matches!(current_kind, ItemKind::Audio | ItemKind::Document)
    {
        return (current_kind, BrainRegion::Temporal);
    }
    if matches!(current_kind, ItemKind::Lesson | ItemKind::Playbook)
        && lesson_stage == Some(LessonStage::Graduated)
    {
        return (current_kind, BrainRegion::BasalGanglia);
    }
    if ephemeral || matches!(current_kind, ItemKind::Comet | ItemKind::Rule | ItemKind::Preference) {
        return (current_kind, BrainRegion::Pfc);
    }

    // Refine generic Fact/Episode items using deterministic semantic cues
    if matches!(current_kind, ItemKind::Fact | ItemKind::Episode) {
        let text = format!("{title} {content}").to_ascii_lowercase();

        if has_any_word(
            &text,
            &[
                "error",
                "fail",
                "failed",
                "failure",
                "bug",
                "bugs",
                "crash",
                "warning",
                "regression",
                "quarantine",
                "panic",
                "broken",
                "issue",
            ],
        ) {
            return (ItemKind::Warning, BrainRegion::Amygdala);
        }

        if has_any_word(
            &text,
            &[
                "image",
                "images",
                "photo",
                "photos",
                "picture",
                "pictures",
                "screenshot",
                "screenshots",
                "diagram",
                "diagrams",
                "video",
                "videos",
                "3d",
                "webgl",
                "webgl2",
                "vr",
                "shader",
                "shaders",
                "render",
                "camera",
                "canvas",
                "visual",
            ],
        ) {
            return (current_kind, BrainRegion::Occipital);
        }

        if has_any_word(
            &text,
            &[
                "audio",
                "voice",
                "whisper",
                "transcript",
                "transcripts",
                "speech",
                "meeting",
                "meetings",
                "document",
                "documents",
                "readme",
                "spec",
                "guide",
                "markdown",
                "pdf",
                "recording",
                "recordings",
            ],
        ) {
            return (current_kind, BrainRegion::Temporal);
        }

        if has_any(&text, &["how to", "step 1", "steps:"])
            || has_any_word(
                &text,
                &[
                    "playbook",
                    "playbooks",
                    "lesson",
                    "lessons",
                    "workflow",
                    "workflows",
                    "procedure",
                    "command",
                    "commands",
                    "script",
                    "scripts",
                    "deploy",
                    "verify",
                    "cargo",
                    "docker",
                ],
            )
        {
            return (ItemKind::Playbook, BrainRegion::BasalGanglia);
        }

        if pinned
            || has_any_word(
                &text,
                &[
                    "prefer",
                    "preference",
                    "preferences",
                    "always",
                    "never",
                    "rule",
                    "rules",
                    "goal",
                    "goals",
                    "plan",
                    "milestone",
                    "deadline",
                    "schedule",
                    "policy",
                    "convention",
                ],
            )
        {
            return (ItemKind::Rule, BrainRegion::Pfc);
        }

        if current_kind == ItemKind::Episode
            || has_any_word(
                &text,
                &[
                    "session",
                    "today",
                    "yesterday",
                    "debug",
                    "wip",
                    "todo",
                    "scratch",
                    "tried",
                    "tested",
                    "experiment",
                ],
            )
        {
            return (ItemKind::Episode, BrainRegion::Hippocampus);
        }
    }

    let reg = assign_brain_region(
        current_kind,
        modality,
        store,
        lesson_stage,
        quarantined,
        trust_score,
        ephemeral,
        pinned,
        None,
    );
    (current_kind, reg)
}

fn has_any(text: &str, cues: &[&str]) -> bool {
    cues.iter().any(|c| text.contains(c))
}

fn has_any_word(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|tok| words.contains(&tok))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_order_maps_all_seven_regions() {
        assert_eq!(
            assign_brain_region(
                ItemKind::Playbook,
                Modality::Text,
                StoreTarget::Project,
                Some(LessonStage::Graduated),
                true,
                0.2,
                false,
                false,
                None
            ),
            BrainRegion::Amygdala
        );
        assert_eq!(
            assign_brain_region(
                ItemKind::Image,
                Modality::Image,
                StoreTarget::Project,
                None,
                false,
                1.0,
                false,
                false,
                None
            ),
            BrainRegion::Occipital
        );
        assert_eq!(
            assign_brain_region(
                ItemKind::Audio,
                Modality::Audio,
                StoreTarget::Project,
                None,
                false,
                1.0,
                false,
                false,
                None
            ),
            BrainRegion::Temporal
        );
        assert_eq!(
            assign_brain_region(
                ItemKind::Playbook,
                Modality::Text,
                StoreTarget::Permanent,
                Some(LessonStage::Graduated),
                false,
                0.95,
                false,
                true,
                None
            ),
            BrainRegion::BasalGanglia
        );
        assert_eq!(
            assign_brain_region(
                ItemKind::Comet,
                Modality::Text,
                StoreTarget::Project,
                None,
                false,
                1.0,
                true,
                false,
                None
            ),
            BrainRegion::Pfc
        );
        assert_eq!(
            assign_brain_region(
                ItemKind::ProjectRef,
                Modality::Text,
                StoreTarget::Permanent,
                None,
                false,
                1.0,
                false,
                false,
                None
            ),
            BrainRegion::Neocortex
        );
        assert_eq!(
            assign_brain_region(
                ItemKind::Lesson,
                Modality::Text,
                StoreTarget::Project,
                Some(LessonStage::Candidate),
                false,
                0.65,
                false,
                false,
                None
            ),
            BrainRegion::Hippocampus
        );
    }

    #[test]
    fn content_classifier_sorts_generic_facts_across_all_lobes() {
        let (_, r_amyg) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "hot",
            0.0,
            "CORS error on preflight",
            "Browser failed with 403 error",
        );
        assert_eq!(r_amyg, BrainRegion::Amygdala);

        let (_, r_bg) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "hot",
            0.0,
            "Deploy workflow",
            "How to run the cargo build script cleanly",
        );
        assert_eq!(r_bg, BrainRegion::BasalGanglia);

        let (_, r_pfc) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "hot",
            0.0,
            "User preference",
            "Always prefer dark mode and concise answers",
        );
        assert_eq!(r_pfc, BrainRegion::Pfc);

        let (_, r_occ) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "hot",
            0.0,
            "3D Brain Shader",
            "WebGL shader and VR camera setup",
        );
        assert_eq!(r_occ, BrainRegion::Occipital);

        let (_, r_temp) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "hot",
            0.0,
            "Whisper audio pipeline",
            "Voice memo transcript guide",
        );
        assert_eq!(r_temp, BrainRegion::Temporal);

        let (_, r_hipp) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "hot",
            0.0,
            "Session notes",
            "Debug scratchpad from today experiment",
        );
        assert_eq!(r_hipp, BrainRegion::Hippocampus);

        let (_, r_neo) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "hot",
            0.0,
            "Hardware specs",
            "Dual Xeon workstation has 128 GB ECC RAM",
        );
        assert_eq!(r_neo, BrainRegion::Neocortex);

        let (k_dec, r_dec) = classify_content_kind_and_region(
            ItemKind::Fact,
            Modality::Text,
            StoreTarget::Permanent,
            None,
            false,
            1.0,
            false,
            false,
            "decaying",
            0.55,
            "Poultry dry brine ratio",
            "Kosher salt and baking powder at 3-4:1 ratio",
        );
        assert_eq!(k_dec, ItemKind::Fact);
        assert_eq!(r_dec, BrainRegion::Neocortex);
    }
}
