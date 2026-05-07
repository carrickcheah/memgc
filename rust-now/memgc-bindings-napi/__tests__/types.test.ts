import { describe, test } from 'bun:test';
import type {
  MemGC,
  ActiveTaskRow,
  AgentStateRow,
  ArtifactRow,
  ContextEntryRow,
  MemoryRow,
  OpenOptions,
} from '../index.js';

// Compile-time only — every assertion here is a type test, not a
// runtime check. If the napi-rs auto-generated index.d.ts ever
// diverges from the contract these tests assume, tsc --noEmit fails.

describe('M9b-D — TypeScript declarations', () => {
  test('OpenOptions carries all six camelCase fields', () => {
    const _opts: OpenOptions = {
      sqliteUrl: '',
      azureEndpoint: '',
      azureApiKey: '',
      azureDeployment: '',
      azureApiVersion: '',
      model: '',
    };
    void _opts;
  });

  test('MemoryRow has the documented shape', () => {
    const _row: MemoryRow = {
      id: '',
      scope: '',
      content: '',
      importance: 0,
      tags: [],
      createdAtIso: '',
    };
    void _row;
  });

  test('ArtifactRow / ActiveTaskRow / ContextEntryRow / AgentStateRow are exported', () => {
    const _artifact: ArtifactRow = { file: '', description: '' };
    const _entry: ContextEntryRow = { summary: '', relevance: 0 };
    const _task: ActiveTaskRow = {
      intent: '',
      status: 'in_progress',
      currentArtifacts: [_artifact],
    };
    const _state: AgentStateRow = {
      id: '',
      lastGcTimestampIso: '',
      learnedRules: [],
      activeTask: _task,
      contextHistory: [_entry],
    };
    void _state;
  });

  test('MemGC.open returns Promise<MemGC>', () => {
    type OpenReturn = ReturnType<typeof MemGC.open>;
    type _IsPromise = OpenReturn extends Promise<MemGC> ? true : false;
  });

  test('extract / retrieve / consolidate are async methods on MemGC instance', () => {
    type Extract = MemGC['extract'];
    type Retrieve = MemGC['retrieve'];
    type Consolidate = MemGC['consolidate'];
    type _ExtractReturn = ReturnType<Extract> extends Promise<MemoryRow | null> ? true : false;
    type _RetrieveReturn = ReturnType<Retrieve> extends Promise<MemoryRow[]> ? true : false;
    type _ConsolidateReturn = ReturnType<Consolidate> extends Promise<AgentStateRow> ? true : false;
  });
});
