use tokio::io::AsyncWriteExt;

use super::{invalid, Git, Result};

impl Git {
    pub(in super::super) async fn references(
        &self,
        url: &str,
        revision: Option<&str>,
        object_prefix: bool,
        output: std::fs::File,
        max_bytes: u64,
    ) -> Result<()> {
        let mut discard = tokio::io::sink();
        self.run(
            self.scratch.path(),
            &["init", "--bare", "--quiet", "--template="],
            &mut discard,
            self.limits.control_bytes(),
        )
        .await?;
        let mut output = tokio::fs::File::from_std(output);
        if let Some(revision) = revision {
            let commit = self
                .resolve_revision(url, revision, object_prefix, max_bytes)
                .await?;
            output
                .write_all(&commit)
                .await
                .map_err(|_| invalid("cannot write resolved commit"))?;
        } else {
            self.run(
                self.scratch.path(),
                &["ls-remote", "--symref", "--", url],
                &mut output,
                max_bytes,
            )
            .await?;
        }
        output
            .flush()
            .await
            .map_err(|_| invalid("cannot flush reference response"))
    }

    async fn resolve_revision(
        &self,
        url: &str,
        revision: &str,
        object_prefix: bool,
        max_bytes: u64,
    ) -> Result<Vec<u8>> {
        let advertisement = self
            .capture(
                self.scratch.path(),
                &["ls-remote", "--symref", "--", url],
                self.limits.max_response_bytes,
            )
            .await?;
        let mut width = None;
        let mut head = None;
        for line in advertisement
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
        {
            let Some(tab) = line.iter().position(|byte| *byte == b'\t') else {
                return Err(invalid("invalid reference advertisement"));
            };
            let (oid, name) = (&line[..tab], &line[tab + 1..]);
            if oid.starts_with(b"ref: ") {
                continue;
            }
            if !matches!(oid.len(), 40 | 64)
                || !oid.iter().all(u8::is_ascii_hexdigit)
                || width.is_some_and(|width| width != oid.len())
            {
                return Err(invalid("invalid advertised object format"));
            }
            width = Some(oid.len());
            if name == b"HEAD" {
                head = Some(oid);
            }
        }
        let format = if width == Some(64) {
            "--object-format=sha256"
        } else {
            "--object-format=sha1"
        };
        self.capture(
            self.scratch.path(),
            &[
                "init",
                "--bare",
                "--quiet",
                "--template=",
                format,
                "history",
            ],
            self.limits.control_bytes(),
        )
        .await?;
        let repository = self.scratch.path().join("history");
        self.capture(
            &repository,
            &[
                "fetch",
                "--quiet",
                "--no-recurse-submodules",
                "--no-write-fetch-head",
                "--",
                url,
                "+refs/heads/*:refs/remotes/origin/*",
                "+refs/heads/*:refs/heads/*",
                "+refs/tags/*:refs/tags/*",
            ],
            self.limits.control_bytes(),
        )
        .await?;
        if let Some(head) = head {
            let head = std::str::from_utf8(head).expect("validated hexadecimal object ID");
            let refspec = format!("{head}:refs/struo/head");
            self.capture(
                &repository,
                &[
                    "fetch",
                    "--quiet",
                    "--no-recurse-submodules",
                    "--no-write-fetch-head",
                    "--",
                    url,
                    &refspec,
                ],
                self.limits.control_bytes(),
            )
            .await?;
        }
        self.capture(
            &repository,
            &["symbolic-ref", "HEAD", "refs/struo/head"],
            self.limits.control_bytes(),
        )
        .await?;
        let revision = if object_prefix {
            let (prefix, suffix) = super::super::object_prefix_parts(revision)?;
            let option = format!("--disambiguate={prefix}");
            let objects = self
                .capture(&repository, &["rev-parse", &option], 130)
                .await?;
            let objects = std::str::from_utf8(&objects)
                .map_err(|_| invalid("invalid object prefix response"))?;
            let mut ids = objects.lines();
            let id = ids
                .next()
                .ok_or_else(|| invalid("object prefix was not found"))?;
            if ids.next().is_some()
                || !matches!(id.len(), 40 | 64)
                || !id.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return Err(invalid("object prefix must identify exactly one object"));
            }
            format!("{id}{suffix}")
        } else {
            revision.to_owned()
        };
        let expression = format!("{revision}^{{commit}}");
        let commit = self
            .capture(
                &repository,
                &["rev-parse", "--verify", "--end-of-options", &expression],
                max_bytes.min(65),
            )
            .await?;
        let text = std::str::from_utf8(&commit).map_err(|_| invalid("invalid resolved commit"))?;
        let id = text
            .strip_suffix('\n')
            .ok_or_else(|| invalid("invalid resolved commit"))?;
        if !matches!(id.len(), 40 | 64) || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid("revision did not resolve to a full commit"));
        }
        Ok(commit)
    }
}
