import { useEffect, useState } from 'react';

type AuditResponse = {
  note?: string;
  entries: Array<{
    op: string;
    scope_or_id: string;
    at: string;
    duration_ms: number;
    ok: boolean;
  }>;
};

export default function RecentActivity() {
  const [data, setData] = useState<AuditResponse | null>(null);

  useEffect(() => {
    fetch('/api/audit?limit=100')
      .then((r) => r.json())
      .then(setData)
      .catch(() => setData(null));
  }, []);

  if (!data) return <p className="text-sm text-neutral-400">Loading audit log…</p>;

  return (
    <div>
      <h2 className="text-base font-semibold mb-1">Recent activity</h2>
      <p className="text-sm text-neutral-600 mb-4">
        Live feed of <code className="bg-neutral-100 px-1 rounded">extract</code>,{' '}
        <code className="bg-neutral-100 px-1 rounded">retrieve</code>,{' '}
        <code className="bg-neutral-100 px-1 rounded">consolidate</code>, and{' '}
        <code className="bg-neutral-100 px-1 rounded">sweep</code> operations recorded by
        the AgentGC handle's audit ring buffer.
      </p>

      {data.note && data.entries.length === 0 && (
        <div className="bg-amber-50 border-l-4 border-amber-400 px-3 py-2 mb-4 text-sm text-amber-900">
          {data.note}
        </div>
      )}

      <div className="border border-neutral-200 rounded overflow-hidden">
        <table className="w-full text-sm">
          <thead className="bg-neutral-50 text-xs uppercase text-neutral-500">
            <tr>
              <th className="text-left px-3 py-2 w-32">Operation</th>
              <th className="text-left px-3 py-2 w-44">When</th>
              <th className="text-left px-3 py-2">Scope / id</th>
              <th className="text-right px-3 py-2 w-20">ms</th>
              <th className="text-right px-3 py-2 w-20">Status</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-neutral-100">
            {data.entries.map((e, i) => (
              <tr key={i}>
                <td className="px-3 py-2 font-mono text-xs">{e.op}</td>
                <td className="px-3 py-2 text-xs">{e.at}</td>
                <td className="px-3 py-2 truncate">{e.scope_or_id}</td>
                <td className="px-3 py-2 text-right font-mono text-xs">
                  {e.duration_ms}
                </td>
                <td className="px-3 py-2 text-right text-xs">
                  {e.ok ? '✓' : '✗'}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {data.entries.length === 0 && (
          <p className="px-3 py-6 text-sm text-neutral-400 text-center">
            No entries — audit log is empty.
          </p>
        )}
      </div>
    </div>
  );
}
