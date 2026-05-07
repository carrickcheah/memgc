import { useEffect, useState } from 'react';

type Memory = {
  id: string;
  scope: string;
  content: string;
  lineage_id: string;
  status: string;
  importance: number;
};

interface Props {
  selected: string | null;
  onSelect: (scope: string) => void;
  onSelectMemory: (id: string, lineage: string) => void;
}

export default function ScopeExplorer({ selected, onSelect, onSelectMemory }: Props) {
  const [scopes, setScopes] = useState<string[] | null>(null);
  const [memories, setMemories] = useState<Memory[] | null>(null);
  const [statusFilter, setStatusFilter] = useState<'active' | 'all'>('active');

  useEffect(() => {
    fetch('/api/scopes')
      .then((r) => r.json())
      .then(setScopes)
      .catch(() => setScopes([]));
  }, []);

  useEffect(() => {
    if (!selected) {
      setMemories(null);
      return;
    }
    fetch(
      `/api/scopes/${encodeURIComponent(selected)}/memories?status=${statusFilter}&limit=200`,
    )
      .then((r) => r.json())
      .then(setMemories)
      .catch(() => setMemories([]));
  }, [selected, statusFilter]);

  return (
    <div className="p-3 space-y-4">
      <div>
        <h2 className="text-xs font-semibold uppercase tracking-wide text-neutral-500 mb-2">
          Scopes
        </h2>
        {scopes === null && <p className="text-sm text-neutral-400">Loading…</p>}
        {scopes && scopes.length === 0 && (
          <p className="text-sm text-neutral-400">No scopes found.</p>
        )}
        <ul className="space-y-0.5">
          {scopes?.map((s) => (
            <li key={s}>
              <button
                onClick={() => onSelect(s)}
                className={`w-full text-left px-2 py-1 text-sm rounded transition-colors ${
                  s === selected
                    ? 'bg-blue-100 text-blue-900 font-medium'
                    : 'hover:bg-neutral-100 text-neutral-700'
                }`}
              >
                {s}
              </button>
            </li>
          ))}
        </ul>
      </div>

      {selected && (
        <div>
          <div className="flex items-center justify-between mb-2">
            <h2 className="text-xs font-semibold uppercase tracking-wide text-neutral-500">
              Memories in <span className="normal-case">{selected}</span>
            </h2>
            <select
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value as 'active' | 'all')}
              className="text-xs border border-neutral-300 rounded px-1 py-0.5 bg-white"
            >
              <option value="active">Active</option>
              <option value="all">+ Archived</option>
            </select>
          </div>
          {memories === null && <p className="text-sm text-neutral-400">Loading…</p>}
          {memories && memories.length === 0 && (
            <p className="text-sm text-neutral-400">Empty scope.</p>
          )}
          <ul className="space-y-0.5">
            {memories?.map((m) => (
              <li key={m.id}>
                <button
                  onClick={() => onSelectMemory(m.id, m.lineage_id)}
                  className="w-full text-left px-2 py-1.5 text-xs rounded hover:bg-neutral-100 transition-colors"
                >
                  <div className="font-mono text-[10px] text-neutral-400">
                    {m.id.slice(0, 8)} · imp {m.importance.toFixed(2)} · {m.status}
                  </div>
                  <div className="line-clamp-2 text-neutral-800">{m.content}</div>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
