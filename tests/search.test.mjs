import { test } from "node:test";
import assert from "node:assert/strict";
import { search } from "../apps/desktop/search.ts";

test("blank query lists six samples newest first", () => {
  const results = search("  ");
  assert.equal(results.length, 6);
  assert.equal(results[0].name, "resume_draft.docx");
});
test("filename matches outrank body matches", () => {
  assert.equal(search("PROJECT")[0].name, "Project brief.pdf");
});
test("content matches and missing terms", () => {
  assert.equal(search("transport TCP")[0].name, "Networking.md");
  assert.deepEqual(search("unmatched"), []);
});
