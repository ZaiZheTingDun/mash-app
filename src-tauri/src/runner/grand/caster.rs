use super::*;

pub(super) struct CasterStrategy;

impl GrandClassStrategy for CasterStrategy {
    fn class(&self) -> GrandClass {
        GrandClass::Caster
    }

    fn definition(&self) -> GrandClassDefinition {
        standard_definition(
            self.class(),
            "术阶冠位",
            "Caster",
            false,
            "术阶戴冠战需要选择主冠位，副冠位可选",
        )
    }

    fn built_in_rules(&self, _strategy: &GrandCardStrategy) -> Vec<GrandCardRule> {
        super::default_rules::default_built_in_rules()
    }

    fn incomplete_candidate_priority(&self) -> Option<RuleCandidatePriority> {
        Some(RuleCandidatePriority::MainDeputyOtherThenBusterArtsQuick)
    }
}
