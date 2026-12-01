use anyhow::{ensure, Result};

use super::{DeferredExpansion, DeferredGraph};
use crate::GraphTarget;

impl DeferredGraph {
    pub(super) fn normalize_build_deps(&mut self, package: &str) -> Result<()> {
        let mut normalized = std::collections::BTreeMap::new();
        for (name, mut dependencies) in std::mem::take(&mut self.build_deps) {
            let name = name.strip_prefix("./").unwrap_or(&name);
            crate::target_ref::validate_target_name(name)?;
            ensure!(
                self.promises.contains_key(name),
                "build_deps target `{name}` is not a typed promise in this request"
            );
            for dependency in &mut dependencies {
                *dependency = crate::normalize_manifest_target(package, dependency)?;
                ensure!(
                    *dependency != crate::target_ref::target_id(package, name),
                    "build_deps target `{name}` cannot depend on itself"
                );
            }
            dependencies.sort();
            dependencies.dedup();
            ensure!(
                normalized.insert(name.to_string(), dependencies).is_none(),
                "duplicate normalized build_deps target `{name}`"
            );
        }
        self.build_deps = normalized;
        Ok(())
    }
}

pub(super) fn validate_retained(
    expansion: &DeferredExpansion,
    name: &str,
    target: &GraphTarget,
) -> Result<()> {
    for dependency in expansion.request.build_deps.get(name).into_iter().flatten() {
        let retained = if let Some(continuation) = target.deferred.as_deref() {
            continuation
                .request
                .build_deps
                .get(name)
                .is_some_and(|dependencies| dependencies.contains(dependency))
        } else {
            target.dependency_ids().any(|id| id == dependency)
        };
        ensure!(
            retained,
            "deferred graph `{}` dropped committed build dependency `{dependency}` from promised target `{}`",
            expansion.id(),
            target.label.id,
        );
    }
    Ok(())
}
