import assert from 'node:assert/strict';
import { test } from 'node:test';
import { eventSchemas } from '@boardgamers/protocol';
import { ViewerEmitter } from '@boardgamers/protocol/viewer';
import { installChatStateCompatibility } from './chat-state-compat.ts';

test('chat:state preserves only the validated authoritative unread total', () => {
  installChatStateCompatibility();
  const schema = eventSchemas['chat:state'];
  installChatStateCompatibility();
  assert.equal(eventSchemas['chat:state'], schema, 'compatibility setup is idempotent and keeps native support');
  const diagnostics: unknown[] = [];
  const emitter = new ViewerEmitter({ onInvalid: error => diagnostics.push(error) });
  const received: unknown[] = [];
  emitter.on('chat:state', state => received.push(state));
  for (const unread of [2, 0]) {
    assert(emitter.receive('chat:state', { canSend: true, unread, unknownField: 'ignored' }));
  }
  assert.deepEqual(received, [{ canSend: true, unread: 2 }, { canSend: true, unread: 0 }]);
  for (const unread of [-1, 0.5, '2', null, NaN, Infinity]) {
    assert.equal(emitter.receive('chat:state', { canSend: true, unread }), false);
  }
  assert.equal(diagnostics.length, 6);
  assert.equal(received.length, 2);
  emitter.destroy();
});
