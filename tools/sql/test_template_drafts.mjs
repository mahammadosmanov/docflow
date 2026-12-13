// Copy to a scratch directory with @electric-sql/pglite. Run from the repo root.
// No connection string: every case creates an isolated, in-memory PostgreSQL.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { PGlite } from "@electric-sql/pglite";

const sql = (path) => readFileSync(path, "utf8");
const migration = sql("docs/supabase_templates.sql");
const legacy = execFileSync("git", ["show", "f28c63fd5fecdb76fa2689f359bde73249b7a070:docs/supabase_templates.sql"], { encoding: "utf8" });
for (const scenario of ["fresh", "upgrade", "ambiguous"]) {
  const db = new PGlite();
  try {
    await db.exec(sql("tools/sql/template_fixture.sql"));
    if (scenario !== "fresh") {
      await db.exec(legacy);
      await db.exec(`
        insert into public.doc_templates(code,title,file_kind) values ('OLD','Existing','xlsx');
        insert into public.doc_template_versions(template_id,version,file_sha256,file_size,storage_path,note)
          select id,n,repeat('a',64),42,'existing.xlsx','keep' from public.doc_templates,
            generate_series(1,${scenario === "ambiguous" ? 2 : 1}) n;
      `);
    }
    if (scenario === "ambiguous") {
      await assert.rejects(db.exec(migration), { code: "23505" });
      await db.exec("rollback");
      assert.equal((await db.query("select * from public.doc_template_versions")).rows.length, 2);
      await assert.rejects(db.query("select revision from public.doc_template_versions"), { code: "42703" });
    } else {
      await db.exec(migration);
      await db.exec(migration);
      if (scenario === "upgrade") {
        const { rows } = await db.query("select revision, note, storage_path from public.doc_template_versions");
        assert.deepEqual(rows, [{ revision: 1, note: "keep", storage_path: "existing.xlsx" }]);
      }
      await db.exec(sql("tools/sql/template_drafts.sql"));
    }
    console.log(`${scenario}: passed`);
  } finally {
    await db.close();
  }
}