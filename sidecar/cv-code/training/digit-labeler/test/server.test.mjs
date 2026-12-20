import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";

import { DatasetStore, createLabelServer, safeChildPath } from "../server.mjs";

async function fixture({ withSequence = false, withRegion = false } = {}) {
  const root = await mkdtemp(join(tmpdir(), "mash-digit-labeler-"));
  const dataRoot = join(root, "data");
  const rawPath = join(dataRoot, "raw", "battle", "cn", "frame.png");
  const cropPath = join(dataRoot, "crops", "battle", "cn", "frame", "digit.png");
  await mkdir(join(dataRoot, "raw", "battle", "cn"), { recursive: true });
  await mkdir(join(dataRoot, "crops", "battle", "cn", "frame"), { recursive: true });
  const rawBytes = Buffer.from("raw-image");
  await writeFile(rawPath, rawBytes);
  await writeFile(cropPath, Buffer.from("crop-image"));
  if (withRegion) {
    const regionDir = join(dataRoot, "regions", "battle", "cn", "frame");
    await mkdir(regionDir, { recursive: true });
    await writeFile(join(regionDir, "np_gauge-0.png"), Buffer.from("whole-region"));
  }
  const parentId = `sha256:${createHash("sha256").update(rawBytes).digest("hex")}`;
  const sample = {
    schemaVersion: 1,
    id: "sample-1",
    image: "crops/battle/cn/frame/digit.png",
    label: null,
    source: "np_gauge",
    style: "battle_hud",
    server: "cn",
    parentId,
    screenshotType: "battle",
    resolution: [1920, 1080],
    sourceBboxPx: [100, 200, 14, 20],
    split: "test",
    notes: null,
  };
  await writeFile(join(dataRoot, "manifest.jsonl"), `${JSON.stringify(sample)}\n`);
  let sequence = null;
  if (withSequence) {
    const digest = createHash("sha256")
      .update(`${parentId}:battle:np_gauge:0:sequence-v1`).digest("hex").slice(0, 16);
    sequence = {
      schemaVersion: 1, id: `battle-np_gauge-sequence-${digest}`,
      image: "regions/battle/cn/frame/np_gauge-0.png", label: null,
      source: "np_gauge", server: "cn", parentId, screenshotType: "battle",
      slot: 0, resolution: [1920, 1080], sourceBboxPx: [90, 200, 70, 20],
    };
    await writeFile(join(dataRoot, "sequence-manifest.jsonl"), `${JSON.stringify(sequence)}\n`);
  }
  const store = new DatasetStore(dataRoot);
  await store.initialize();
  return { dataRoot, root, sample, sequence, store };
}

test("catalog exposes crop and source screenshot URLs", async () => {
  const { store } = await fixture();
  const catalog = store.catalog();
  assert.deepEqual(catalog.sources, ["np_gauge"]);
  assert.deepEqual(catalog.servers, ["cn"]);
  assert.deepEqual(catalog.screenshotTypes, ["battle"]);
  assert.match(catalog.samples[0].cropUrl, /^\/asset\?path=/u);
  assert.match(catalog.samples[0].rawUrl, /^\/raw\?parentId=/u);
});

test("setLabel persists through an atomic manifest replacement", async () => {
  const { dataRoot, sample, store } = await fixture();
  const updated = await store.setLabel(sample.id, "7");
  assert.equal(updated.label, "7");
  const manifest = await readFile(join(dataRoot, "manifest.jsonl"), "utf8");
  const persisted = JSON.parse(manifest.trim());
  assert.equal(persisted.label, "7");
  assert.equal(persisted.split, "test");
});

test("whole-number labels are independent of single-digit labels", async () => {
  const { dataRoot, sample, sequence, store } = await fixture({ withSequence: true });
  const updated = await store.setSequenceLabel(sequence.id, "105");
  assert.equal(updated.label, "105");
  assert.equal(store.catalog().samples[0].label, null);
  assert.equal(JSON.parse((await readFile(join(dataRoot, "sequence-manifest.jsonl"), "utf8")).trim()).label, "105");
  assert.equal(JSON.parse((await readFile(join(dataRoot, "manifest.jsonl"), "utf8")).trim()).id, sample.id);
  await assert.rejects(store.setSequenceLabel(sequence.id, "10x"), /1-12 digits/u);
  await store.setSequenceLabel(sequence.id, "invalid");
  assert.equal(store.catalog().sequences[0].label, "invalid");
});

test("existing whole-region crops get a separate unconfirmed manifest", async () => {
  const { dataRoot, store } = await fixture({ withRegion: true });
  const catalog = store.catalog();
  assert.equal(catalog.sequences.length, 1);
  assert.equal(catalog.sequences[0].label, null);
  const saved = JSON.parse((await readFile(join(dataRoot, "sequence-manifest.jsonl"), "utf8")).trim());
  assert.equal(saved.image, "regions/battle/cn/frame/np_gauge-0.png");
});

test("individual NP labels appear only as an unconfirmed whole-number candidate", async () => {
  const { dataRoot, sample } = await fixture({ withSequence: true });
  const digits = ["invalid", "9", "0"].map((label, index) => ({
    ...sample, id: `fixed-${index}`, label,
    image: `crops/battle/cn/frame/np_gauge-0-${["hundreds", "tens", "ones"][index]}-12345678.png`,
  }));
  await writeFile(join(dataRoot, "manifest.jsonl"), `${digits.map((digit) => JSON.stringify(digit)).join("\n")}\n`);
  const store = new DatasetStore(dataRoot);
  await store.initialize();
  const candidate = store.catalog().sequences[0];
  assert.equal(candidate.suggestedLabel, "90");
  assert.equal(candidate.label, null);
});

test("safeChildPath rejects traversal", async () => {
  const { dataRoot } = await fixture();
  assert.throws(() => safeChildPath(dataRoot, "../../outside.png"), /escapes root/u);
});

test("HTTP server returns the page and catalog", async () => {
  const { root, store, sequence } = await fixture({ withSequence: true });
  const publicRoot = join(root, "public");
  await mkdir(publicRoot);
  await writeFile(join(publicRoot, "index.html"), "<h1>labeler</h1>");
  const server = createLabelServer(store, { publicRoot });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  try {
    const address = server.address();
    const page = await fetch(`http://127.0.0.1:${address.port}/`);
    const catalog = await fetch(`http://127.0.0.1:${address.port}/api/catalog`);
    assert.equal(await page.text(), "<h1>labeler</h1>");
    assert.equal((await catalog.json()).samples.length, 1);
    const response = await fetch(`http://127.0.0.1:${address.port}/api/sequence-label`, {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: sequence.id, label: "120" }),
    });
    assert.equal(response.status, 200);
    assert.equal((await response.json()).label, "120");
  } finally {
    await new Promise((resolve, reject) => server.close((error) => error ? reject(error) : resolve()));
  }
});

test("CTC requests share predictions without changing labels or persisting suggestions", async (t) => {
  const { store, sequence, dataRoot } = await fixture({ withSequence: true });
  const expected = { [sequence.id]: { label: "007", confidence: 0.4, confident: false } };
  let calls = 0;
  const server = createLabelServer(store, {
    predict: async (root) => {
      assert.equal(root, dataRoot);
      calls += 1;
      return expected;
    },
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  t.after(() => server.close());
  const url = `http://127.0.0.1:${server.address().port}/api/sequence-suggestions`;
  const responses = await Promise.all([fetch(url), fetch(url)]);
  for (const response of responses) assert.deepEqual(await response.json(), expected);
  assert.equal(calls, 1);
  assert.equal(store.catalog().sequences[0].label, null);
  const manifest = join(dataRoot, "sequence-manifest.jsonl");
  assert.deepEqual(JSON.parse(await readFile(manifest, "utf8")), sequence);
  await store.setSequenceLabel(sequence.id, "107");
  assert.deepEqual(JSON.parse(await readFile(manifest, "utf8")), { ...sequence, label: "107" });
});

async function suggestionFixture(t, predict) {
  const { store, sequence } = await fixture({ withSequence: true });
  const other = { ...sequence, id: "other", label: "13" };
  await writeFile(store.sequenceManifestPath, [sequence, other].map((s) => JSON.stringify(s)).join("\n"));
  await store.initialize();
  const server = createLabelServer(store, { predict });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  t.after(() => server.close());
  const url = `http://127.0.0.1:${server.address().port}/api`;
  const load = () => fetch(`${url}/sequence-suggestions`);
  async function save(label) {
    const response = await fetch(`${url}/sequence-label`, {
      method: "POST", body: JSON.stringify({ id: other.id, label }),
    });
    assert.equal(response.status, 200);
  }
  return { store, sequence, server, load, save };
}

test("clearing an existing label fills only the missing CTC suggestion and keeps it on refresh", async (t) => {
  const calls = [];
  const { store, sequence, load, save } = await suggestionFixture(t, async (_root, ids) => {
    calls.push(ids);
    return ids ? { other: { label: "13" } } : { [sequence.id]: { label: "90" } };
  });
  const original = { [sequence.id]: { label: "90" } };
  const predictions = { ...original, other: { label: "13" } };
  assert.deepEqual(await (await load()).json(), original);
  await save(null);
  for (const result of await Promise.all([load(), load()])) assert.deepEqual(await result.json(), predictions);
  await save("invalid");
  await save(null);
  assert.deepEqual(await (await load()).json(), predictions);
  assert.deepEqual(calls, [undefined, ["other"]]);
  assert.equal(store.sequences[1].label, null);
});

test("clearing during the initial batch queues a targeted prediction that can be retried", async (t) => {
  const started = Promise.withResolvers();
  const first = Promise.withResolvers();
  const calls = [];
  const { sequence, server, load, save } = await suggestionFixture(t, async (_root, ids) => {
    calls.push(ids);
    if (calls.length === 1) {
      started.resolve();
      return first.promise;
    }
    if (calls.length === 2) throw new Error("temporary failure");
    return { other: { label: "13" } };
  });
  const initial = load();
  await started.promise;
  await save(null);
  const original = { [sequence.id]: { label: "90" } };
  server.once("request", () => first.resolve(original));
  const reload = load();
  assert.deepEqual(await (await initial).json(), original);
  assert.equal((await reload).status, 503);
  assert.deepEqual(await (await load()).json(), { ...original, other: { label: "13" } });
  assert.deepEqual(calls, [undefined, ["other"], ["other"]]);
});

test("prediction failure allows manual labeling and a retry", async (t) => {
  const { store, sequence } = await fixture({ withSequence: true });
  let calls = 0;
  const server = createLabelServer(store, {
    predict: async () => {
      if (++calls === 1) throw new Error("model unavailable");
      return {};
    },
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  t.after(() => server.close());
  const url = `http://127.0.0.1:${server.address().port}/api/sequence-suggestions`;
  assert.equal((await fetch(url)).status, 503);
  assert.equal((await store.setSequenceLabel(sequence.id, "12")).label, "12");
  assert.equal((await fetch(url)).status, 200);
  assert.equal(calls, 2);
});
