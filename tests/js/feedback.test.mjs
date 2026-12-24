import assert from 'node:assert/strict';
import test from 'node:test';
import { verdictFor } from '../../static/js/feedback.js';

test('the verdict names every right answer', () => {
  for (const [value, answer, right, words] of [
    ['A', 'A', true, 'Correct.'],
    ['B', 'A', false, 'Not quite. The answer is A.'],
    ['7', '12', false, 'Not quite. The answer is 12.'],
    ['ABD', 'ABD', true, 'Correct.'],
    ['AD', 'ABD', false, 'Partly right. The answers are A, B and D.'],
    ['AC', 'ABD', false, 'Not quite. The answers are A, B and D.'],
    ['CD', 'C', false, 'Not quite. The answer is C.'],
    ['A', 'AC', false, 'Partly right. The answers are A and C.'],
  ]) assert.equal(verdictFor(value, answer, right), words);
});
