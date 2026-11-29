use serde::{Deserialize, Deserializer};

use super::super::{
    SourceDirectory, SourceGuard, SourceProposal, SourceRead, SourceTransaction, SourceUpdate,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    updates: Vec<SourceUpdate>,
    #[serde(default)]
    guards: Vec<SourceGuard>,
    #[serde(default)]
    reads: Vec<SourceRead>,
    #[serde(default)]
    directories: Vec<SourceDirectory>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectoryRecord {
    path: crate::WorkspacePath,
    entries: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    mode: Option<u32>,
}

impl<'de> Deserialize<'de> for SourceDirectory {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let record: DirectoryRecord = super::deserialize(deserializer)?;
        Ok(Self {
            path: record.path,
            entries: record.entries,
            exclude: record.exclude,
            mode: record.mode,
        })
    }
}

impl<'de> Deserialize<'de> for SourceTransaction {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let record: Record = super::deserialize(deserializer)?;
        let transaction = Self {
            updates: record.updates,
            guards: record.guards,
            reads: record.reads,
            directories: record.directories,
        };
        transaction
            .validate_size()
            .map_err(serde::de::Error::custom)?;
        Ok(transaction)
    }
}

impl<'de> Deserialize<'de> for SourceProposal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let transaction = SourceTransaction::deserialize(deserializer)?;
        Ok(Self {
            updates: transaction.updates,
            guards: transaction.guards,
            reads: transaction.reads,
            directories: transaction.directories,
        })
    }
}
