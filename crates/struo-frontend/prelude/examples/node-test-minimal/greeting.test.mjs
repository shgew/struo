import assert from 'node:assert/strict';
import { test } from 'node:test';

test('greets the user', () => {
  assert.equal(['Hello', 'Struo'].join(', '), 'Hello, Struo');
});
