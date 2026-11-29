use std::collections::BTreeSet;

use starlark::syntax::ast::{AssignTarget, AstStmt, Stmt};
use starlark::syntax::{AstModule, Dialect};

use crate::{Error, Result};

pub(super) fn definitions(path: &str, source: &str) -> BTreeSet<String> {
    fn collect(statement: &AstStmt, names: &mut BTreeSet<String>) {
        let name = match &statement.node {
            Stmt::Def(definition) => Some(&definition.name.node.ident),
            Stmt::Assign(assignment) => match &assignment.lhs.node {
                AssignTarget::Identifier(name) => Some(&name.node.ident),
                _ => None,
            },
            Stmt::Statements(statements) => {
                for statement in statements {
                    collect(statement, names);
                }
                None
            }
            _ => None,
        };
        if let Some(name) = name.filter(|name| !name.starts_with('_')) {
            names.insert(name.clone());
        }
    }
    let ast = AstModule::parse(path, source.to_owned(), &Dialect::Standard)
        .unwrap_or_else(|error| panic!("built-in module `{path}` failed to parse: {error}"));
    let mut names = BTreeSet::new();
    collect(ast.statement(), &mut names);
    names
}

pub(super) fn references(path: &str, source: &str) -> Result<BTreeSet<String>> {
    let ast = AstModule::parse(path, source.to_owned(), &Dialect::Standard).map_err(|error| {
        Error::Parse {
            path: path.to_owned(),
            message: error.to_string(),
        }
    })?;
    let mut names = BTreeSet::new();
    ast.statement()
        .visit_ident(|identifier| {
            names.insert(identifier.node.ident.clone());
            Ok::<_, std::convert::Infallible>(())
        })
        .expect("collecting identifiers is infallible");
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_public_top_level_exports_and_real_identifier_reads() {
        let source =
            "def helper(ctx):\n    return ctx\npublic_alias = helper\ndef _private():\n    pass\n";
        assert_eq!(
            definitions("builtin.star", source),
            BTreeSet::from(["helper".into(), "public_alias".into()])
        );
        let references = references(
            "workspace.star",
            "# ignored_export\ndef custom(ctx):\n    return helper(ctx, \"quoted_export\")\n",
        )
        .unwrap();
        assert!(references.contains("helper"));
        assert!(!references.contains("ignored_export"));
        assert!(!references.contains("quoted_export"));
    }
}
