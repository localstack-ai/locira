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
}
