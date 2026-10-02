import { test } from "node:test";
import assert from "node:assert/strict";
import { GameDataRequests } from "../src/lib/gameDataRequests.ts";

function deferred<T>() {
  let resolve!: (data: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

test("an old game cannot replace the newly selected game's data", async () => {
  const requests = new GameDataRequests(); const old = deferred<string>(); const next = deferred<string>();
  const displayed: string[] = []; const fail = (e: unknown) => { throw e; };
  requests.selectGame("A"); const a = requests.run("A", () => old.promise, (data) => displayed.push(data), fail);
  requests.selectGame("B"); const b = requests.run("B", () => next.promise, (data) => displayed.push(data), fail);
  next.resolve("B catalog"); await b; old.resolve("A catalog"); await a;
  assert.deepEqual(displayed, ["B catalog"]);
});

test("a newer refresh wins even within the same game", async () => {
  const requests = new GameDataRequests(); const old = deferred<string>(); const displayed: string[] = [];
  requests.selectGame("A"); const pending = requests.run("A", () => old.promise, (data) => displayed.push(data), assert.fail);
  await requests.run("A", async () => "new state", (data) => displayed.push(data), assert.fail);
  old.resolve("old state"); await pending; assert.deepEqual(displayed, ["new state"]);
});

test("stale failures are suppressed and current failures are reported", async () => {
  const requests = new GameDataRequests(); const old = deferred<string>(); const errors: unknown[] = [];
  requests.selectGame("A"); const pending = requests.run("A", () => old.promise, assert.fail, (e) => errors.push(e));
  requests.selectGame("B"); old.reject(new Error("old failure")); await pending;
  const current = new Error("current failure"); await requests.run("B", async () => { throw current; }, assert.fail, (e) => errors.push(e));
  assert.deepEqual(errors, [current]);
});

test("returning to a game still invalidates its earlier requests", async () => {
  const requests = new GameDataRequests(); const old = deferred<string>();
  requests.selectGame("A"); const pending = requests.run("A", () => old.promise, assert.fail, assert.fail);
  requests.selectGame("B"); requests.selectGame("A"); old.resolve("stale A"); await pending;
});
