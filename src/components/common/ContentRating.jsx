import { useMemo } from "react";
import { forViewer } from "@/lib/contentRating";
import React, { useEffect, useState } from "react";
import { useLocation } from "react-router-dom";
import { EyeOff } from "lucide-react";
import { base44 } from "@/api/base44Client";
import { useAuth } from "@/lib/AuthContext";
import Modal from "@/components/common/Modal";

export function ContentRating({ value, onChange, disabled }) {
  return (
    <fieldset disabled={disabled} className="space-y-2 min-w-0">
      <legend className="font-bold text-sm">Content rating</legend>
      <div className="flex gap-2">
        {[false, true].map((flag) => (
          <button key={String(flag)} type="button" aria-pressed={value === flag}
            className={(value === flag ? "btn" : "btn-outline") + " flex-1 min-h-11"}
            onClick={() => onChange(flag)}>
            {flag && <EyeOff size={16} />}{flag ? "NSFW" : "General"}
          </button>
        ))}
      </div>
      <p className="text-xs opacity-80">Mark sensitive work NSFW before posting. It will appear blurred in NSFW. Community rules still apply.</p>
    </fieldset>
  );
}

export function NSFWCover({ item: record, action }) {
  const item = forViewer(record);
  const url = item.samples?.[0] || item.image_url || item.cover_url || (item.kind === "photo" && item.media_url);
  return (
    <span className="relative isolate flex aspect-video w-full items-center justify-center overflow-hidden rounded-3xl bg-slate-800 text-white">
      {url && <img src={url} alt="" loading="lazy" className="absolute inset-0 -z-10 w-full h-full object-cover scale-125 blur-2xl opacity-50 pointer-events-none" />}
      <span className="flex flex-col items-center gap-2 font-bold">
        <EyeOff aria-hidden="true" /> NSFW
        <span className="text-sm font-semibold">{action}</span>
      </span>
    </span>
  );
}

export function hiddenAuthor(item, user) {
  const email = item.artist_email || item.user_email || item.created_by;
  return user?.blocked?.includes(email) || user?.ignored?.includes(email);
}

// A deliberate click in this tab covers only this item. Pasting or reloading
// the link presents the warning again. Never include a reveal in the URL.
export function revealState(kind, id) {
  return { reveal: kind + "/" + id, session: performance.timeOrigin };
}

export function useRatedLink(kind, id, known, close) {
  const { user } = useAuth();
  const location = useLocation();
  const [fetched, setFetched] = useState(null);
  const [revealed, setRevealed] = useState(null);
  const key = kind + "/" + id;
  useEffect(() => {
    if (!id || known) return undefined;
    let active = true;
    base44.entities[kind].get(id).then((row) => {
      if (active) setFetched({ key, row });
    }).catch(() => { if (active) setFetched({ key, row: null }); });
    return () => { active = false; };
  }, [kind, id, known, key]);
  const record = known || (id && fetched?.key === key ? fetched.row : null);
  const item = useMemo(() => forViewer(record), [record]);
  const consent = location.state?.session === performance.timeOrigin && location.state?.reveal === key;
  if (item?.nsfw && hiddenAuthor(item, user)) return { item: null };
  if (!item?.nsfw || consent || revealed === location.key + key) return { item };
  return {
    item: null,
    warning: (
      <Modal open onClose={close} title="Sensitive content">
        <button className="block w-full" onClick={() => setRevealed(location.key + key)}>
          <NSFWCover item={item} action="View sensitive content" />
        </button>
      </Modal>
    ),
  };
}
