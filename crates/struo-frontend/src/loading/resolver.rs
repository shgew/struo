use super::{absolute, LoadingInputs, LoadingMembership, Path, Result};

impl LoadingInputs {
    pub(crate) fn record_resolver_files(
        &mut self,
        root: &Path,
        include: &[String],
        exclude: &[String],
        paths: Vec<String>,
    ) -> Result<()> {
        self.record_membership(LoadingMembership::ResolverFiles {
            root: absolute(root)?,
            include: include.to_vec(),
            exclude: exclude.to_vec(),
            paths,
        })
    }

    pub(crate) fn record_configuration_ancestors(
        &mut self,
        root: &Path,
        package: &str,
    ) -> Result<()> {
        let owner = root.join(package);
        for directory in owner
            .ancestors()
            .take_while(|directory| directory.starts_with(root))
        {
            self.path_exists(&directory.join(crate::TOML_BUILD_FILE_NAME))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolver_binary_to_text_changes_invalidate_loading() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("modules")).unwrap();
        std::fs::write(
            root.path().join("modules/input.star"),
            "def resolve(ctx):\n    return {}\nitem = target_kind(resolver = resolve)\n",
        )
        .unwrap();
        std::fs::write(root.path().join("struo.toml"), "[modules]\npaths = [\"modules/*.star\"]\n[[target]]\nname = \"item\"\nkind = \"item\"\nsrcs = [\"metadata.lock\"]\n").unwrap();
        std::fs::write(root.path().join("metadata.lock"), [0xff, 0xfe]).unwrap();
        let mut loading = LoadingInputs::default();
        let targets = crate::load_workspace_with_configuration_recorded(
            root.path(),
            &crate::BuildConfiguration::default(),
            &mut loading,
        )
        .unwrap();
        let engine = crate::analysis::AnalysisEngine::for_workspace(root.path())
            .unwrap()
            .with_loading_inputs(Some(loading));
        let (_, record) = engine
            .load_graph_workspace_from_targets_recorded(root.path(), targets)
            .unwrap();
        let loading = record.loading.unwrap();
        loading.validate_current().unwrap();
        std::fs::write(root.path().join("metadata.lock"), "selected").unwrap();
        assert!(loading.validate_current().is_err());
    }

    #[test]
    fn workspace_packages_retain_missing_configuration_ancestors() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("team/app")).unwrap();
        std::fs::write(root.path().join("struo.toml"), "").unwrap();
        std::fs::write(root.path().join("team/app/struo.toml"), "").unwrap();
        let mut loading = LoadingInputs::default();
        crate::load_workspace_with_configuration_recorded(
            root.path(),
            &crate::BuildConfiguration::default(),
            &mut loading,
        )
        .unwrap();
        assert_eq!(
            loading
                .configuration_preimages(root.path())
                .unwrap()
                .get("team/struo.toml"),
            Some(&None)
        );
        std::fs::write(root.path().join("team/struo.toml"), "").unwrap();
        assert!(loading.validate_current().is_err());
    }
}
