# ADR 0061. Compare template draft revisions on every write

- Date: 2026-12-13
- Status: Accepted for local Phase 1 testing; no hosted rollout authorized
- Extends [ADR 0055](0055-shared-document-templates.md) and [ADR 0058](0058-template-slots-schema-2.md)

## Decision

A file hash cannot detect another editor's field or title changes. Each version
has a positive integer `revision`, initially 1. The editor must send the pair
`versionId`, `revision` it reviewed. Rust checks this pair before work and SQL
checks it again under the draft lock. A stale write returns `PT412`. Reopen and
review; never retry with a freshly fetched revision on the user's behalf.

`create_template_draft` inserts both rows or neither. `save_template_draft`
updates the shared identity and draft map together and returns both rows from
that transaction. As before, shared identity changes are visible on save;
publication controls the version, file and map. Text changes, replacement and
restore use the same compare-and-increment operation. Restore targets the
already opened draft (`draftVersionId`, `revision`), not the historical source
(`versionId`). Open first to clone a published version when no draft exists.
Publish and text editing use the revision returned by their prerequisite save,
not React state. `publish_template_version(uuid,integer)` checks that exact
revision and advances the active pointer atomically without reviving archives.

Object storage remains insert-only and outside PostgreSQL. Failed transactions
can leave unreferenced uploads. Do not delete objects automatically. A lost
response or failed download after commit requires reopening to establish state.
The manifest, published files, map formats, offline cache and journals do not
change. Old editors cannot PATCH around the RPCs or publish by UUID alone.
Missing migration support stops editing; do not fall back to split writes.

## Local migration rehearsal

[The migration](../supabase_templates.sql) runs as one transaction after the
auth schema. It backfills revisions, enforces one draft per template, restricts
write grants and requests a schema reload. Multiple existing drafts abort the
transaction. Preserve all rows for manual review. Snapshot the local database
before rehearsal; to roll back discard the test database or restore its snapshot,
not just the old SQL file. Do not run these fixtures in a hosted project.

From the repository root with full Git history, use a scratch dependency only:

```sh
scratch=$(mktemp -d "$TMPDIR/docflow-drafts.XXXXXX")
npm install --prefix "$scratch" --ignore-scripts --no-audit --no-fund @electric-sql/pglite@0.6.3
cp tools/sql/test_template_drafts.mjs "$scratch/"
node "$scratch/test_template_drafts.mjs"
```

This runs fresh install, populated legacy upgrade, repeat migration and ambiguous
legacy rollback in separate in-memory PostgreSQL instances. It checks stale
writers sequentially, transaction rollback, grants, replacement checks, archive
and publication. Auth and storage schemas are local stand-ins. This does not
certify live PostgREST, storage, or multi-session timing.