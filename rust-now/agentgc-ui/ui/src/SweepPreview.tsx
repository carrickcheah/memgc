import { useEffect, useState } from 'react';

type Breakdown = {
  frequency: number;
  relevance: number;
  diversity: number;
  recency: number;
  consolidation: number;
  conceptual: number;
};

type Row = {
  memory: { id: string; scope: string; content: string; importance: number };
  score: number;
  breakdown: Breakdown;
  action: 'keep_active' | 'collect' | 'expire';
};

type Response = {
  config: { survival_threshold: number; half_life_days: number; enforce_ttl: boolean };
  summary: { scanned: number; keep_active: number; collect: number; expire: number };
  rows: Row[];
};

const ACTION_STYLE: Record<Row['action'], string> = {
  keep_active: 'bg-green-100 text-green-800',
  collect: 'bg-amber-100 text-amber-800',
  expire: 'bg-red-100 text-red-800',
};

export default function SweepPreview() {
  const [data, setData] = useState<Response | null>(null);

  useEffect(() => {
    fetch('/api/sweep/preview')
      .then((r) => r.json())
      .then(setData)
      .catch(() => setData(null));
  }, []);

  if (!data) return <p className="text-sm text-neutral-400">Loading sweep preview…</p>;

  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-base font-semibold mb-1">Sweep preview</h2>
        <p className="text-sm text-neutral-600">
          What would happen if you ran <code className="bg-neutral-100 px-1 rounded">sweep()</code>{' '}
          with the default config:{' '}
          <span className="font-mono text-xs">
            threshold={data.config.survival_threshold}, half_life=
            {data.config.half_life_days}d, enforce_ttl={String(data.config.enforce_ttl)}
          </span>
          .
        </p>
      </div>

      <div className="flex gap-3">
        <Card label="scanned" value={data.summary.scanned} />
        <Card label="keep" value={data.summary.keep_active} accent="text-green-700" />
        <Card label="collect" value={data.summary.collect} accent="text-amber-700" />
        <Card label="expire" value={data.summary.expire} accent="text-red-700" />
      </div>

      <div className="border border-neutral-200 rounded overflow-hidden">
        <table className="w-full text-sm">
          <thead className="bg-neutral-50 text-xs uppercase text-neutral-500">
            <tr>
              <th className="text-left px-3 py-2 w-24">Action</th>
              <th className="text-left px-3 py-2 w-28">Score</th>
              <th className="text-left px-3 py-2">Content</th>
              <th className="text-left px-3 py-2 w-32">Scope</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-neutral-100">
            {data.rows.map((r) => (
              <tr key={r.memory.id} className="hover:bg-neutral-50">
                <td className="px-3 py-2">
                  <span className={`px-1.5 py-0.5 text-xs rounded font-medium ${
                    ACTION_STYLE[r.action]
                  }`}>
                    {r.action.replace('_', ' ')}
                  </span>
                </td>
                <td className="px-3 py-2 font-mono text-xs">{r.score.toFixed(3)}</td>
                <td className="px-3 py-2 truncate max-w-md">{r.memory.content}</td>
                <td className="px-3 py-2 text-xs text-neutral-600">{r.memory.scope}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {data.rows.length === 0 && (
          <p className="px-3 py-6 text-sm text-neutral-400 text-center">
            No active rows in storage.
          </p>
        )}
      </div>
    </div>
  );
}

function Card({ label, value, accent }: { label: string; value: number; accent?: string }) {
  return (
    <div className="border border-neutral-200 rounded px-4 py-2 bg-white min-w-24">
      <div className="text-xs text-neutral-500 uppercase tracking-wide">{label}</div>
      <div className={`text-2xl font-semibold ${accent ?? 'text-neutral-900'}`}>{value}</div>
    </div>
  );
}
