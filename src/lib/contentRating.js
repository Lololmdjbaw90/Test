// Keep in sync with RatedContent in the native client. Only these fields can
// come from the covered payload. Ownership, IDs and counters stay authoritative.
const fields = [
  "image_url", "cover_url", "media_url", "media_urls", "samples", "music_url",
  "caption", "title", "description", "tags", "tiers", "music_title", "music_artist",
];

export function forStorage(data) {
  if (typeof data.nsfw !== "boolean") throw new Error("Choose General or NSFW.");
  if (!data.nsfw) return data;
  const result = { ...data, covered_content: {} };
  for (const key of fields) {
    if (!(key in data)) continue;
    result.covered_content[key] = data[key];
    if (["media_urls", "samples", "tags", "tiers"].includes(key)) result[key] = [];
    else result[key] = ["title", "caption"].includes(key) ? "Sensitive content" : "";
  }
  return result;
}

export function forViewer(item) {
  const body = item?.covered_content;
  if (!item?.nsfw || !body || typeof body !== "object") return item;
  const result = { ...item };
  for (const key of fields) {
    if (Object.hasOwn(body, key)) result[key] = body[key];
  }
  return result;
}
