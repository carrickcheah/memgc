import { describe, expect, test } from 'bun:test';
import { AgentGC } from '../index.js';

// Smoke tests for the napi-rs bindings. Both tests run without
// network access — the second one verifies that the LLM-bound
// extract() path surfaces a typed error envelope when the Azure
// endpoint is unreachable, which is what we actually want from
// the binding boundary.

describe('M9b-B — napi-rs bindings smoke test', () => {
  test('open() with bad SQLite URL surfaces an [INIT] error', async () => {
    let caught: Error | null = null;
    try {
      await AgentGC.open({
        sqliteUrl: 'sqlite:///nonexistent-dir-fail/agentgc.db',
        azureEndpoint: 'https://example.invalid',
        azureApiKey: 'sk-fake',
        azureDeployment: 'fake',
        azureApiVersion: '2024-08-01-preview',
        model: 'gpt-4o-mini',
      });
    } catch (e) {
      caught = e as Error;
    }
    expect(caught).toBeInstanceOf(Error);
    expect(caught!.message).toContain('[INIT]');
  });

  test('open() succeeds against an in-memory SQLite, extract surfaces a typed error code on bad LLM endpoint', async () => {
    const gc = await AgentGC.open({
      sqliteUrl: 'sqlite::memory:',
      azureEndpoint: 'https://example.invalid',
      azureApiKey: 'sk-fake',
      azureDeployment: 'fake',
      azureApiVersion: '2024-08-01-preview',
      model: 'gpt-4o-mini',
    });

    let caught: Error | null = null;
    try {
      await gc.extract('test-scope', 'I prefer dark mode.');
    } catch (e) {
      caught = e as Error;
    }
    expect(caught).toBeInstanceOf(Error);
    // The exact code depends on which layer fails first — DNS/HTTP
    // fault → EXTRACT (the LLM call is the first I/O extract makes).
    // Governor cap exhaustion → GOVERNOR. Storage write fault → STORAGE.
    // All three are valid envelopes; the test asserts the binding
    // produces one of the documented codes rather than leaking a
    // raw Rust panic.
    expect(caught!.message).toMatch(/\[(EXTRACT|GOVERNOR|STORAGE|RETRIEVE|CONSOLIDATE)\]/);
  });
});
