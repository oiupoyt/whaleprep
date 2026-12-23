import test from 'node:test'; import assert from 'node:assert/strict'; import { readNumber, openingWords } from '../../static/js/question.js';
test('numbers are read as typed, or not at all', () => {
  for (const [typed, value] of [['12', '12'], ['-3.5', '-3.5'], ['\u22127', '-7'], ['3,5', '3.5'], ['1,23', '1.23'], ['.5', '0.5'], ['12.', '12'], ['1,2345', '1.2345']]) assert.deepEqual(readNumber(typed), { value, problem: '' }, typed);
  for (const typed of ['1,234', '1,234.5', '-1,234', '1,23,456', '12,345,678', '1,234,']) assert.deepEqual(readNumber(typed), { value: '', problem: 'Type the number without commas.' }, typed);
  for (const typed of ['-', '.', 'abc', '1.2.3']) assert.equal(readNumber(typed).value, '', typed);
  assert.deepEqual(readNumber('  '), { value: '', problem: '' });
});
test('opening words stop between words and never inside maths', () => {
  assert.equal(openingWords('A short question?', 40), 'A short question?');
  assert.equal(openingWords('  Two   spaces\n and a line ', 40), 'Two spaces and a line');
  assert.equal(openingWords('The energy of one photon of light with wavelength 500 nm', 30), 'The energy of one photon of …');
  assert.equal(openingWords(String.raw`If \(\frac{a + b}{c + d}\) is large then find x and then y`, 20), String.raw`If \(\frac{a + b}{c + d}\) is large …`);
  assert.equal(openingWords('$$x = y + z$$ holds for every x in the set', 14), '\\(x = y + z\\) holds for …');
});
