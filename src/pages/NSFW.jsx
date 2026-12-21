import React from "react";
import { Link, useSearchParams } from "react-router-dom";
import { EyeOff } from "lucide-react";
import { Page, PageHeader, EmptyState } from "@/components/common/Page";
import { ChipRow } from "@/components/common/Controls";
import { NSFWCover, hiddenAuthor, revealState } from "@/components/common/ContentRating";
import { timeAgo } from "@/lib/format";
import { useAuth } from "@/lib/AuthContext";
import { useLiveQuery } from "@/lib/useLiveQuery";

const sections = [
  { id: "Commission", label: "Commissions", action: "View listing", to: "/Commissions?c=" },
  { id: "CommunityPost", label: "Posts", action: "Read post", to: "/Community?post=" },
  { id: "Artwork", label: "Artwork", action: "View artwork", to: "/Gallery?art=" },
  { id: "Reel", label: "Reels", action: "Play reel", to: "/Reels?r=" },
];

function Results({ section }) {
  const { user } = useAuth();
  const { data, loading, error, reload } = useLiveQuery(section.id, { nsfw: true }, { includeNSFW: true, sort: "-created_date", limit: 200 });
  const items = data.filter((item) => item.nsfw === true && !hiddenAuthor(item, user))
    .sort((a, b) => String(b.created_date).localeCompare(String(a.created_date)));
  if (loading) return <div className="skeleton h-56 rounded-3xl" />;
  if (error) return <button className="btn-outline" onClick={reload}>Couldn’t load. Try again</button>;
  if (!items.length) return <EmptyState icon={EyeOff} title="Nothing here yet" />;
  return (
    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
      {items.map((item) => (
        <article key={item.id} className="min-w-0 space-y-2">
          <div className="flex items-center justify-between gap-3 text-sm">
            <span className="font-bold truncate">{item.artist_display_name || item.user_display_name || "Creator"}</span>
            <time className="shrink-0 opacity-75" dateTime={item.created_date}>{timeAgo(item.created_date)}</time>
          </div>
          <Link className="block" to={section.to + encodeURIComponent(item.id)} state={revealState(section.id, item.id)}>
            <NSFWCover item={item} action={section.action} />
          </Link>
        </article>
      ))}
    </div>
  );
}

export default function NSFW() {
  const [params, setParams] = useSearchParams();
  const section = sections.find((s) => s.id === params.get("kind")) || sections[0];
  return (
    <Page width="max-w-6xl">
      <PageHeader title="NSFW" icon={EyeOff} subtitle="Sensitive work is blurred until you choose to view it.">
        <ChipRow options={sections} value={section.id} onChange={(kind) => setParams({ kind })} />
      </PageHeader>
      <Results key={section.id} section={section} />
    </Page>
  );
}
