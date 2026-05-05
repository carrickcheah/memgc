import { useState, useEffect, useCallback } from 'react';
import ScopeExplorer from './ScopeExplorer';
import RowInspector from './RowInspector';
import LineageTimeline from './LineageTimeline';
import SweepPreview from './SweepPreview';
import RecentActivity from './RecentActivity';

type View = 'scopes' | 'sweep' | 'audit';

export default function App() {
  const [view, setView] = useState<View>('scopes');
  const [selectedScope, setSelectedScope] = useState<string | null>(null);
  const [selectedMemoryId, setSelectedMemoryId] = useState<string | null>(null);
  const [lineageId, setLineageId] = useState<string | null>(null);
  const [serverHealth, setServerHealth] = useState<string>('checking…');

  useEffect(() => {
    fetch('/api/health')
      .then((r) => r.json())
      .then((j: { status: string }) => setServerHealth(j.status))
      .catch(() => setServerHealth('unreachable'));
  }, []);

  const onSelectMemory = useCallback((id: string, lineage: string) => {
    setSelectedMemoryId(id);
    setLineageId(lineage);
  }, []);

  return (
    <div className="min-h-screen flex flex-col">
      <header className="border-b border-neutral-200 bg-white px-6 py-4 flex items-center justify-between">
        <h1 className="text-lg font-semibold tracking-tight">
          AgentGC <span className="text-neutral-400 font-normal">— memory inspector</span>
        </h1>
        <div className="flex items-center gap-3 text-xs text-neutral-500">
          <span className={`inline-block w-2 h-2 rounded-full ${
            serverHealth === 'ok' ? 'bg-green-500' : 'bg-red-500'
          }`} />
          server: {serverHealth}
        </div>
      </header>

      <nav className="border-b border-neutral-200 bg-white px-6">
        <div className="flex gap-1 -mb-px">
          {([
            ['scopes', 'Scopes'],
            ['sweep', 'Sweep preview'],
            ['audit', 'Recent activity'],
          ] as Array<[View, string]>).map(([key, label]) => (
            <button
              key={key}
              onClick={() => setView(key)}
              className={`px-4 py-2 text-sm font-medium border-b-2 transition-colors ${
                view === key
                  ? 'border-blue-600 text-blue-700'
                  : 'border-transparent text-neutral-600 hover:text-neutral-900'
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </nav>

      <main className="flex-1 grid grid-cols-12 gap-0 min-h-0">
        {view === 'scopes' && (
          <>
            <aside className="col-span-3 border-r border-neutral-200 overflow-y-auto bg-white">
              <ScopeExplorer
                selected={selectedScope}
                onSelect={(s) => {
                  setSelectedScope(s);
                  setSelectedMemoryId(null);
                  setLineageId(null);
                }}
                onSelectMemory={onSelectMemory}
              />
            </aside>
            <section className="col-span-5 overflow-y-auto p-6">
              {selectedMemoryId ? (
                <RowInspector id={selectedMemoryId} />
              ) : (
                <p className="text-sm text-neutral-500">
                  Select a scope on the left, then a memory to inspect.
                </p>
              )}
            </section>
            <section className="col-span-4 border-l border-neutral-200 overflow-y-auto p-6 bg-neutral-50">
              {lineageId ? (
                <LineageTimeline lineageId={lineageId} onSelect={onSelectMemory} />
              ) : (
                <p className="text-sm text-neutral-500">Lineage will appear here.</p>
              )}
            </section>
          </>
        )}
        {view === 'sweep' && (
          <section className="col-span-12 overflow-y-auto p-6">
            <SweepPreview />
          </section>
        )}
        {view === 'audit' && (
          <section className="col-span-12 overflow-y-auto p-6">
            <RecentActivity />
          </section>
        )}
      </main>
    </div>
  );
}
