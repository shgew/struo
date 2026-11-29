use std::collections::BTreeMap;

use anyhow::{ensure, Context, Result};

use super::{DeferredExpansion, DeferredGraph};

mod encoding;
pub(super) use encoding::deserialize;

const MAX_SELECTORS: usize = 64;
const MAX_TEXT_BYTES: usize = 1024;
const MAX_MAPPING_BYTES: usize = 16 * 1024;
const MAX_GRAPH_SELECTORS: usize = 1024;

impl DeferredGraph {
    pub(crate) fn normalize_selectors(&mut self) -> Result<()> {
        self.selectors = normalized(self)?;
        Ok(())
    }
}

fn local_name(raw: &str) -> Result<&str> {
    ensure!(
        raw.len() <= MAX_TEXT_BYTES,
        "deferred selector text exceeds 1024 bytes"
    );
    let name = raw.strip_prefix("./").unwrap_or(raw);
    crate::target_ref::validate_target_name(name).context("invalid deferred selector name")?;
    ensure!(
        !name.chars().any(char::is_control),
        "deferred selector contains control characters"
    );
    Ok(name)
}

fn normalized(request: &DeferredGraph) -> Result<BTreeMap<String, String>> {
    ensure!(
        request.selectors.len() <= MAX_SELECTORS,
        "deferred selectors exceed 64 entries"
    );
    let mut bytes = 0usize;
    let mut selectors = BTreeMap::new();
    for (prefix, anchor) in &request.selectors {
        bytes = bytes
            .saturating_add(prefix.len())
            .saturating_add(anchor.len());
        ensure!(
            bytes <= MAX_MAPPING_BYTES,
            "deferred selectors exceed 16384 bytes"
        );
        let prefix = local_name(prefix)?;
        let anchor = local_name(anchor)?;
        ensure!(
            request.promises.contains_key(anchor),
            "deferred selector anchor `{anchor}` is not a typed promise in this request"
        );
        ensure!(
            selectors
                .insert(prefix.to_string(), anchor.to_string())
                .is_none(),
            "duplicate normalized deferred selector prefix `{prefix}`"
        );
    }
    Ok(selectors)
}

pub fn selector_anchor<'a>(
    expansions: impl IntoIterator<Item = &'a DeferredExpansion>,
    selector: &str,
) -> Result<Option<String>> {
    let mut claims = BTreeMap::<(String, String), (String, String)>::new();
    for expansion in expansions {
        for (prefix, anchor) in normalized(&expansion.request)? {
            let anchor =
                crate::normalize_manifest_target(&expansion.owner.package, &format!("./{anchor}"))?;
            let claim = (anchor, expansion.owner.id.clone());
            let key = (expansion.owner.package.clone(), prefix.clone());
            if let Some(previous) = claims.get(&key) {
                ensure!(
                    previous == &claim,
                    "ambiguous deferred selector prefixes: `{prefix}` is claimed by `{}` and `{}`",
                    previous.1,
                    claim.1
                );
            } else {
                ensure!(
                    claims.len() < MAX_GRAPH_SELECTORS,
                    "deferred selector catalog exceeds 1024 prefixes"
                );
                claims.insert(key, claim);
            }
        }
    }
    for ((package, prefix), claim) in &claims {
        for ((other_package, other), other_claim) in
            claims.range((package.clone(), prefix.clone())..)
        {
            if other_package != package || !other.starts_with(prefix.as_str()) {
                break;
            }
            ensure!(claim == other_claim, "ambiguous deferred selector prefixes: `{prefix}` owned by `{}` overlaps `{other}` owned by `{}`", claim.1, other_claim.1);
        }
    }
    let (package, name) = selector.rsplit_once('/').unwrap_or(("", selector));
    Ok(claims
        .into_iter()
        .find_map(|((claim_package, prefix), (anchor, _))| {
            (package == claim_package && name.starts_with(prefix.as_str())).then_some(anchor)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expansion(package: &str, owner: &str, selectors: &[(&str, &str)]) -> DeferredExpansion {
        let mut request: DeferredGraph = serde_json::from_value(serde_json::json!({
            "key": "discovery", "after": [], "implementation": "expand",
            "promises": {"ready": "product", "other": "product"},
            "selectors": selectors.iter().copied().collect::<BTreeMap<_, _>>(),
        }))
        .unwrap();
        request.normalize_selectors().unwrap();
        DeferredExpansion {
            owner: crate::TargetLabel {
                package: package.to_string(),
                name: owner.to_string(),
                id: crate::target_ref::target_id(package, owner),
            },
            request,
        }
    }

    #[test]
    fn normalization_and_package_boundaries_preserve_opaque_names() {
        let request = expansion("nested", "owner", &[("./source_", "./ready")]);
        assert_eq!(request.request.selectors["source_"], "ready");
        assert_eq!(
            selector_anchor([&request, &request], "nested/source_a-v1.0")
                .unwrap()
                .as_deref(),
            Some("nested/ready")
        );
        assert_eq!(
            selector_anchor([&request], "nested-other/source_a-v1.0").unwrap(),
            None
        );
        assert_eq!(selector_anchor([&request], "source_a-v1.0").unwrap(), None);
        let root = expansion("", "root", &[("source_", "ready")]);
        assert_eq!(
            selector_anchor([&root], "source_package/generated").unwrap(),
            None
        );
        let nested = expansion("source_package", "nested", &[("source_", "ready")]);
        assert_eq!(
            selector_anchor([&root, &nested], "source_package/source_v1")
                .unwrap()
                .as_deref(),
            Some("source_package/ready")
        );
    }

    #[test]
    fn collisions_are_rejected_even_when_a_narrower_prefix_has_the_same_anchor() {
        let left = expansion("", "left", &[("source_", "ready"), ("source_a", "ready")]);
        let right = expansion("", "right", &[("source_b", "other")]);
        assert!(selector_anchor([&left, &right], "source_a-v1")
            .unwrap_err()
            .to_string()
            .contains("ambiguous deferred selector prefixes"));
    }

    #[test]
    fn total_mapping_bytes_are_bounded() {
        let mut request = expansion("", "owner", &[]).request;
        for index in 0..20 {
            request
                .selectors
                .insert(format!("{index}{}", "x".repeat(1000)), "ready".to_string());
        }
        assert!(request
            .normalize_selectors()
            .unwrap_err()
            .to_string()
            .contains("16384 bytes"));
    }

    #[test]
    fn graph_catalog_size_is_bounded() {
        let requests = (0..=MAX_GRAPH_SELECTORS)
            .map(|index| {
                expansion(
                    "",
                    "owner",
                    &[(format!("source{index}_").as_str(), "ready")],
                )
            })
            .collect::<Vec<_>>();
        assert!(selector_anchor(&requests, "source0_v1")
            .unwrap_err()
            .to_string()
            .contains("1024 prefixes"));
    }
}
