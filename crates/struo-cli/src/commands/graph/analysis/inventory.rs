use std::io::{BufWriter, Seek, Write};

use anyhow::{ensure, Context, Result};
use serde::Serialize;
use struo_core::ResourcePermit;

use super::BuildSession;
use crate::commands::graph::capability::CapabilityRunRecord;

const IO_BYTES: usize = 64 * 1024;

#[derive(Serialize)]
struct GraphInventory<'a> {
    complete: bool,
    targets: Vec<InventoryTarget<'a>>,
}

#[derive(Serialize)]
struct InventoryTarget<'a> {
    id: &'a str,
    kind: &'a str,
    deps: Vec<&'a str>,
}

#[derive(Serialize)]
struct BuildRecord<'a> {
    #[serde(flatten)]
    record: &'a CapabilityRunRecord,
    graph_inventory: GraphInventory<'a>,
}

pub(in crate::commands::graph) struct PreparedInventory {
    file: std::fs::File,
    permit: ResourcePermit,
}

impl PreparedInventory {
    pub(in crate::commands::graph) async fn write(self) -> Result<()> {
        tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            let _permit = self.permit;
            let mut file = self.file;
            let mut stdout = std::io::stdout().lock();
            std::io::copy(&mut file, &mut stdout)?;
            stdout.flush()
        })
        .await??;
        Ok(())
    }
}

impl BuildSession {
    pub(in crate::commands::graph) fn prepare_build_inventory(
        &self,
        record: &CapabilityRunRecord,
    ) -> Result<PreparedInventory> {
        let resolved = self.resolved_targets.lock().expect("resolved graph lock");
        let contains = |id: &str| resolved.contains_key(id) || self.targets.contains_key(id);
        ensure!(contains(&record.target), "graph inventory is incomplete");
        let targets = self
            .targets
            .iter()
            .filter(|(id, _)| !resolved.contains_key(*id))
            .map(|(_, target)| target.as_ref())
            .chain(resolved.values().map(AsRef::as_ref));
        let count = targets.clone().count();
        ensure!(count != 0, "graph inventory is incomplete");
        let bytes = targets
            .clone()
            .try_fold(2 * IO_BYTES, |bytes, target| {
                bytes
                    .checked_add(size_of::<InventoryTarget<'_>>())?
                    .checked_add(
                        target
                            .dependency_ids()
                            .count()
                            .checked_mul(size_of::<&str>())?,
                    )
            })
            .context("graph inventory exceeds the memory budget")?;
        let permit = self
            .resources
            .try_reserve_memory(u64::try_from(bytes)?)
            .context("graph inventory exceeds the available memory budget")?;
        let mut inventory = Vec::with_capacity(count);
        for target in targets {
            ensure!(
                target.deferred.is_none() && target.diagnostics.is_empty(),
                "graph inventory is incomplete: `{}` has deferred definitions or diagnostics",
                target.label.id,
            );
            let mut deps = Vec::with_capacity(target.dependency_ids().count());
            for id in target.dependency_ids() {
                ensure!(
                    contains(id),
                    "graph inventory is incomplete: missing dependency `{id}`"
                );
                deps.push(id.as_str());
            }
            deps.sort_unstable();
            deps.dedup();
            inventory.push(InventoryTarget {
                id: &target.label.id,
                kind: &target.kind,
                deps,
            });
        }
        inventory.sort_unstable_by_key(|target| target.id);
        let mut file = tempfile::tempfile()?;
        let mut writer = BufWriter::with_capacity(IO_BYTES, &mut file);
        serde_json::to_writer(
            &mut writer,
            &BuildRecord {
                record,
                graph_inventory: GraphInventory {
                    complete: true,
                    targets: inventory,
                },
            },
        )?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        drop(writer);
        file.rewind()?;
        Ok(PreparedInventory { file, permit })
    }
}
