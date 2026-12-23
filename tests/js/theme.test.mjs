import test from 'node:test'; import assert from 'node:assert/strict'; import { flipped } from '../../static/js/theme.js';
test('the switch always changes what is on screen', () => {
  assert.equal(flipped('auto', false), 'dark'); assert.equal(flipped('auto', true), 'light');
  assert.equal(flipped('light', true), 'auto'); assert.equal(flipped('dark', false), 'auto');
  assert.equal(flipped('light', false), 'dark'); assert.equal(flipped('dark', true), 'light');
});
