use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{GraphTarget, TargetLabel};

mod build_deps;
mod selectors;
pub use selectors::selector_anchor;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DeferredGraph {
    pub key: String,
    pub after: Vec<String>,
    pub implementation: String,
    pub promises: BTreeMap<String, String>,
    #[serde(default)]
    pub build_deps: BTreeMap<String, Vec<String>>,
    #[serde(default, deserialize_with = "selectors::deserialize")]
    pub selectors: BTreeMap<String, String>,
    #[serde(default)]
    pub args: serde_json::Value,
    #[serde(default)]
    pub read: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct DeferredExpansion {
    pub owner: TargetLabel,
    pub request: DeferredGraph,
}

impl DeferredExpansion {
    pub fn id(&self) -> String {
        crate::target_ref::target_id(&self.owner.package, &self.request.key)
    }
}

pub(crate) fn lower(
    owner: &crate::Target,
    mut requests: Vec<DeferredGraph>,
    schemas: &[crate::TargetKindSchema],
) -> crate::Result<(Vec<crate::Target>, BTreeMap<String, DeferredExpansion>)> {
    let mut targets = Vec::new();
    let mut expansions = BTreeMap::new();
    let mut keys = BTreeMap::new();
    for request in &mut requests {
        let invalid = |message: String| crate::Error::Eval {
            path: crate::modules::COMBINED_MODULE_PATH.to_string(),
            message: format!("deferred graph for `{}`: {message}", owner.id()),
        };
        crate::target_ref::validate_target_name(&request.key)
            .map_err(|error| invalid(error.to_string()))?;
        if request.implementation.is_empty() || request.promises.is_empty() {
            return Err(invalid(
                "implementation and promises must not be empty".into(),
            ));
        }
        request
            .normalize_selectors()
            .map_err(|error| invalid(error.to_string()))?;
        request
            .normalize_build_deps(&owner.package)
            .map_err(|error| invalid(error.to_string()))?;
        for reference in &mut request.after {
            *reference = crate::normalize_manifest_target(&owner.package, reference)
                .map_err(|error| invalid(error.to_string()))?;
        }
        request.after.sort();
        request.after.dedup();
        let mut read = BTreeMap::new();
        for (reference, patterns) in std::mem::take(&mut request.read) {
            let reference = crate::normalize_manifest_target(&owner.package, &reference)
                .map_err(|error| invalid(error.to_string()))?;
            if !request.after.contains(&reference) {
                return Err(invalid(format!(
                    "read producer `{reference}` is not in after"
                )));
            }
            read.insert(reference, patterns);
        }
        request.read = read;
        if let Some(previous) = keys.insert(request.key.clone(), request.clone()) {
            if previous != *request {
                return Err(invalid(format!(
                    "conflicting expansion key `{}`; converge requests before publishing targets",
                    request.key
                )));
            }
            continue;
        }
        let expansion = DeferredExpansion {
            owner: crate::TargetLabel {
                package: owner.package.clone(),
                name: owner.name.clone(),
                id: owner.id(),
            },
            request: request.clone(),
        };
        for (name, kind) in &request.promises {
            if !schemas.iter().any(|schema| &schema.kind == kind) {
                return Err(invalid(format!(
                    "promised target `{name}` has unknown kind `{kind}`"
                )));
            }
            let spec = crate::resolution::ResolvedTargetSpec {
                name: name.clone(),
                kind: kind.clone(),
                deps: request.after.clone(),
                dependencies: BTreeMap::new(),
                srcs: Vec::new(),
                visibility: Vec::new(),
                attrs: BTreeMap::new(),
            };
            let target = crate::resolution::resolved_target(owner, spec)?;
            if expansions.insert(target.id(), expansion.clone()).is_some() {
                return Err(invalid(format!("duplicate promise `{}`", target.id())));
            }
            targets.push(target);
        }
    }
    Ok((targets, expansions))
}

pub fn validate_promises(
    expansion: &DeferredExpansion,
    targets: &[GraphTarget],
) -> anyhow::Result<()> {
    for (name, kind) in &expansion.request.promises {
        let id = crate::target_ref::target_id(&expansion.owner.package, name);
        let fulfilled = targets.iter().find(|target| target.label.id == id);
        anyhow::ensure!(
            fulfilled.is_some_and(|target| &target.kind == kind),
            "deferred graph `{}` did not fulfill promised target `{id}` with kind `{kind}`",
            expansion.id(),
        );
        build_deps::validate_retained(expansion, name, fulfilled.unwrap())?;
    }
    Ok(())
}
