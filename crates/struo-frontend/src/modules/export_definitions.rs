use std::collections::BTreeSet;

use super::syntax::ast::{AssignTarget, AstStmt, Stmt};
use super::syntax::{AstModule, Dialect};

pub(crate) fn definitions(path: &str, source: &str) -> Result<BTreeSet<String>, String> {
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
        .map_err(|error| error.to_string())?;
    let mut names = BTreeSet::new();
    collect(ast.statement(), &mut names);
    Ok(names)
}
