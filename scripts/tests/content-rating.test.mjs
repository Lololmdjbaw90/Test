import { test } from "node:test";
import assert from "node:assert/strict";
import { forStorage, forViewer } from "../../src/lib/contentRating.js";

test("legacy and general content stays visible, new content needs a rating", () => {
  const legacy = { title: "Work in progress" };
  assert.equal(forViewer(legacy), legacy);
  assert.throws(() => forStorage(legacy), /Choose General or NSFW/);
  assert.throws(() => forStorage({ ...legacy, nsfw: "false" }));
  const general = { ...legacy, nsfw: false };
  assert.equal(forStorage(general), general);
});

test("old clients see only safe previews and the viewer restores the original fields", () => {
  const media = {
    title: "Portrait", description: "Sketch", caption: "New work", tags: ["art"],
    image_url: "portrait.jpg", cover_url: "cover.jpg", media_url: "clip.mp4",
    media_urls: ["clip.mp4"], samples: ["sample.jpg"], tiers: [{ price: 24 }],
    music_url: "song.mp3", music_title: "Song", music_artist: "Artist"
  };
  const original = { id: "real", artist_email: "artist@example.invalid", nsfw: true, ...media };
  const stored = forStorage(original);
  assert.deepEqual(stored.covered_content, media);
  for (const [key, value] of Object.entries(media)) {
    const placeholder = ["title", "caption"].includes(key) ? "Sensitive content" : "";
    assert.deepEqual(stored[key], Array.isArray(value) ? [] : placeholder);
  }
  const { covered_content, ...restored } = forViewer(stored);
  assert.deepEqual(restored, original);
});

test("a covered payload cannot override identity, ownership, counters or the label", () => {
  const forged = { id: "fake", user_email: "other", artist_email: "other", nsfw: false, likes: ["other"] };
  const item = { id: "real", user_email: "me", artist_email: "me", nsfw: true, likes: [], covered_content: forged };
  assert.deepEqual(forViewer(item), item);
});
