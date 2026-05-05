import { useEffect, useState } from 'react';

type LineageVersion = {
  id: string;
  version: number;
  status: string;
  content: string;
  created_at_iso: string;
  lineage_id: string;
};

interface Props {
  lineageId: string;
  onSelect: (id: string, lineage: string) => void;
}

export default function LineageTimeline({ lineageId, onSelect }: Props) {
  const [chain, setChain] = useState<LineageVersion[] | null>(null);

  useEffect(() => {
    fetch(`/api/lineage/${lineageId}`)
      .then((r) => r.json())
      .then(setChain)
      .catch(() => setChain([]));
  }, [lineageId]);

  if (chain === null) return <p className="text-sm text-neutral-400">Loading lineage…</p>;

  return (
    <div>
      <h3 className="text-xs font-semibold uppercase tracking-wide text-neutral-500 mb-3">
        Lineage <span className="font-mono text-neutral-400 normal-case">
          {lineageId.slice(0, 8)}
        </span>
      </h3>
      {chain.length === 0 ? (
        <p className="text-sm text-neutral-400">No versions found.</p>
      ) : (
        <ol className="space-y-3 relative">
          <span className="absolute left-1.5 top-2 bottom-2 w-px bg-neutral-300" aria-hidden="true" />
          {chain.map((v) => (
            <li key={v.id} className="relative pl-6">
              <span className={`absolute left-0 top-1.5 w-3 h-3 rounded-full ring-2 ring-neutral-50 ${
                v.status === 'active'
                  ? 'bg-blue-500'
                  : v.status === 'archived'
                    ? 'bg-neutral-400'
                    : 'bg-red-400'
              }`} />
              <button
                onClick={() => onSelect(v.id, v.lineage_id)}
                className="text-left w-full"
              >
                <div className="text-xs text-neutral-500 mb-0.5">
                  v{v.version} · {v.status} · {new Date(v.created_at_iso).toLocaleDateString()}
                </div>
                <div className="text-sm text-neutral-800 line-clamp-2">{v.content}</div>
              </button>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
