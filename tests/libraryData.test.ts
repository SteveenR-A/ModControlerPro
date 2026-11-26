import { test } from "node:test";
import assert from "node:assert/strict";
import { loadLibraryData } from "../src/lib/libraryData.ts";
import { GameDataRequests } from "../src/lib/gameDataRequests.ts";

test("a failed external scan preserves the catalog and reports a warning", async () => {
  const data = await loadLibraryData(async () => ["mod"], async () => ({ running: false }), async () => { throw new Error("scan unavailable"); });
  assert.deepEqual(data.catalog, ["mod"]);
  assert.deepEqual(data.state, { running: false });
  assert.equal(data.untracked, null);
  assert.match(data.warnings[0], /scan unavailable/);
});

test("a broken catalog is an error, never an empty-library success", async () => {
  await assert.rejects(() => loadLibraryData(async () => { throw new Error("invalid JSON"); }, async () => ({}), async () => []), /invalid JSON/);
});

test("failed process detection does not hide a successfully loaded catalog", async () => {
  const data = await loadLibraryData(async () => ["A"], async () => { throw new Error("access denied"); }, async () => ["external"]);
  assert.deepEqual(data.catalog, ["A"]);
  assert.equal(data.state, null);
  assert.deepEqual(data.untracked, ["external"]);
  assert.equal(data.warnings.length, 1);
});

test("stale loads cannot replace the latest loading/error state", async () => {
  const requests = new GameDataRequests();
  requests.selectGame("A");
  let finish!: () => void;
  const old = requests.run("A", () => new Promise<void>(resolve => { finish = resolve; }), () => assert.fail("stale success"), assert.fail);
  let status = "loading";
  await requests.run("A", async () => { throw new Error("current failure"); }, assert.fail, () => { status = "error"; });
  finish(); await old;
  assert.equal(status, "error");
});
