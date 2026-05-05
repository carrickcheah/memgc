import { useEffect, useState } from 'react';

type Breakdown = {
  frequency: number;
  relevance: number;
  diversity: number;
  recency: number;
  consolidation: number;
  conceptual: number;
};

type MemoryDetail = {
  id: string;
  scope: string;
  content: string;
  importance: number;
  tags: string[];
  created_at_iso: string;
  last_accessed_iso: string | null;
  status: string;
  version: number;
  lineage_id: string;
  recall_count: number;
  metadata: unknown;
  query_hashes: string[];
  recall_days: string[];
  content_hash: string;
  score: number;
  score_breakdown: Breakdown;
  has_embedding: boolean;
};

const COMPONENTS: Array<[keyof Breakdown, string]> = [
  ['frequency', 'Frequency'],
  ['relevance', 'Relevance'],
  ['diversity', 'Diversity'],
  ['recency', 'Recency'],
  ['consolidation', 'Consolidation'],
  ['conceptual', 'Conceptual'],
];

interface Props {
  id: string;
}

export default function RowInspector({ id }: Props) {
  const [data, setData] = useState<MemoryDetail | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setData(null);
    setError(null);
    fetch(`/api/memories/${id}`)
      .then((r) => r.json())
      .then((j) => {
        if (j.error) {
          setError(j.error);
        } else {
          setData(j);
        }
      })
      .catch((e) => setError(String(e)));
  }, [id]);

  if (error) return <p className="text-sm text-red-600">Error: {error}</p>;
  if (!data) return <p className="text-sm text-neutral-400">Loading…</p>;

  return (
    <div className="space-y-6">
      <div>
        <div className="flex items-center gap-2 mb-2">
          <span className={`px-2 py-0.5 text-xs rounded font-medium ${
            data.status === 'active'
              ? 'bg-green-100 text-green-800'
              : 'bg-neutral-200 text-neutral-700'
          }`}>
            {data.status}
          </span>
          <span className="text-xs text-neutral-500">v{data.version}</span>
          <span className="text-xs font-mono text-neutral-400">{data.id.slice(0, 12)}</span>
        </div>
        <p className="text-base text-neutral-900 leading-relaxed">{data.content}</p>
      </div>

      <div>
        <h3 className="text-xs font-semibold uppercase tracking-wide text-neutral-500 mb-2">
          Score breakdown <span className="text-neutral-400">total {data.score.toFixed(3)}</span>
        </h3>
        <div className="space-y-1">
          {COMPONENTS.map(([key, label]) => {
            const v = data.score_breakdown[key];
            const pct = Math.max(0, Math.min(100, v * 100));
            return (
              <div key={key} className="flex items-center gap-2 text-xs">
                <span className="w-28 text-neutral-600">{label}</span>
                <div className="flex-1 h-3 bg-neutral-100 rounded-sm overflow-hidden">
                  <div
                    className="h-full bg-blue-500"
                    style={{ width: `${pct}%` }}
                  />
                </div>
                <span className="w-12 text-right font-mono text-neutral-700">
                  {v.toFixed(3)}
                </span>
              </div>
            );
          })}
        </div>
      </div>

      <div className="grid grid-cols-2 gap-4 text-xs">
        <div>
          <div className="text-neutral-500 mb-0.5">importance</div>
          <div className="font-mono text-neutral-800">{data.importance.toFixed(2)}</div>
        </div>
        <div>
          <div className="text-neutral-500 mb-0.5">recall_count</div>
          <div className="font-mono text-neutral-800">{data.recall_count}</div>
        </div>
        <div>
          <div className="text-neutral-500 mb-0.5">created_at</div>
          <div className="font-mono text-neutral-800">{data.created_at_iso}</div>
        </div>
        <div>
          <div className="text-neutral-500 mb-0.5">last_accessed</div>
          <div className="font-mono text-neutral-800">
            {data.last_accessed_iso ?? '—'}
          </div>
        </div>
        <div>
          <div className="text-neutral-500 mb-0.5">tags</div>
          <div className="font-mono text-neutral-800">
            {data.tags.length === 0 ? '—' : data.tags.join(', ')}
          </div>
        </div>
        <div>
          <div className="text-neutral-500 mb-0.5">embedding</div>
          <div className="font-mono text-neutral-800">{data.has_embedding ? 'yes' : 'no'}</div>
        </div>
        <div className="col-span-2">
          <div className="text-neutral-500 mb-0.5">content_hash</div>
          <div className="font-mono text-neutral-800 truncate">{data.content_hash || '—'}</div>
        </div>
      </div>
    </div>
  );
}
