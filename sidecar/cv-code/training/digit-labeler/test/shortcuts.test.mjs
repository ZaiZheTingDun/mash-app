import assert from "node:assert/strict";
import test from "node:test";
import { handleInvalidShortcut } from "../public/shortcuts.js";

test("X marks one sample invalid per press, including when typing a correction", () => {
  const saved = [];
  for (const key of ["x", "X"]) {
    for (const repeat of [false, true]) {
      const event = { key, repeat, preventDefault() { this.prevented = true; } };
      assert.equal(handleInvalidShortcut(event, (label) => saved.push(label)), true);
      assert.equal(event.prevented, true);
    }
  }
  assert.deepEqual(saved, ["invalid", "invalid"]);
});

test("cut, modified keys, IME composition and digit input do not mark samples invalid", () => {
  for (const extra of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }, { isComposing: true }, { key: "2" }]) {
    assert.equal(handleInvalidShortcut({ key: "x", ...extra, preventDefault: assert.fail }, assert.fail), false);
  }
});
