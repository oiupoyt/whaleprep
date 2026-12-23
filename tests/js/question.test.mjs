import test from 'node:test'; import assert from 'node:assert/strict'; import { readNumber } from '../../static/js/question.js';
test('numbers are read as typed, or not at all', () => {
  for (const [typed, value] of [['12', '12'], ['-3.5', '-3.5'], ['\u22127', '-7'], ['3,5', '3.5'], ['1,23', '1.23'], ['.5', '0.5'], ['12.', '12'], ['1,2345', '1.2345']]) assert.deepEqual(readNumber(typed), { value, problem: '' }, typed);
  for (const typed of ['1,234', '1,234.5', '-1,234', '1,23,456', '12,345,678', '1,234,']) assert.deepEqual(readNumber(typed), { value: '', problem: 'Type the number without commas.' }, typed);
  for (const typed of ['-', '.', 'abc', '1.2.3']) assert.equal(readNumber(typed).value, '', typed);
  assert.deepEqual(readNumber('  '), { value: '', problem: '' });
});
