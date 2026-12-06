use std::collections::BTreeSet;

use super::syntax::ast::{AssignTarget, AstStmt, Stmt};
use super::syntax::{AstModule, Dialect};

/// What one module source declares at its top level.
#[derive(Default)]
pub(crate) struct Definitions {
    /// Names other modules and the host may refer to.
    pub(crate) exports: BTreeSet<String>,
    /// Every function, private ones included.
    pub(crate) functions: BTreeSet<String>,
}

pub(crate) fn definitions(path: &str, source: &str) -> Result<Definitions, String> {
    fn collect(statement: &AstStmt, found: &mut Definitions) {
        let name = match &statement.node {
            Stmt::Def(definition) => {
                found.functions.insert(definition.name.node.ident.clone());
                Some(&definition.name.node.ident)
            }
            Stmt::Assign(assignment) => match &assignment.lhs.node {
                AssignTarget::Identifier(name) => Some(&name.node.ident),
                _ => None,
            },
            Stmt::Statements(statements) => {
                for statement in statements {
                    collect(statement, found);
                }
                None
            }
            _ => None,
        };
        if let Some(name) = name.filter(|name| !name.starts_with('_')) {
            found.exports.insert(name.clone());
        }
    }
    let ast = AstModule::parse(path, source.to_owned(), &Dialect::Standard)
        .map_err(|error| error.to_string())?;
    let mut found = Definitions::default();
    collect(ast.statement(), &mut found);
    Ok(found)
}
