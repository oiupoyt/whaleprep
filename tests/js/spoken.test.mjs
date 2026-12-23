import test from 'node:test'; import assert from 'node:assert/strict'; import { spoken } from '../../static/js/spoken.js';
const r = String.raw;
const say = pairs => { for (const [tex, words] of pairs) assert.equal(spoken(tex), words, tex); };
test('fractions, roots, powers and subscripts', () => say([
  [r`\frac{a}{b}`, 'a over b'], [r`\frac12`, '1 over 2'], [r`{\pi \over 6}`, 'pi over 6'], [r`\frac{a+b}{c}`, 'fraction a plus b over c end fraction'],
  [r`\sqrt{2}`, 'square root of 2'], [r`\sqrt{x+1}`, 'square root of x plus 1 end root'], [r`\sqrt[3]{x}`, 'cube root of x'], [r`\sqrt[n]{x}`, 'root n of x'],
  ['x^2', 'x squared'], ['x^{3}', 'x cubed'], ['x^n', 'x to the power n'], ['10^{-19}', '10 to the power minus 19'], ['x^{n+1}', 'x to the power n plus 1 end power'], ['x^{n}+1', 'x to the power n plus 1'],
  ['a_1', 'a sub 1'], ['a_{n+1}', 'a sub n plus 1 end sub'], ['x_1^2', 'x sub 1 squared'], ['x^2_1', 'x sub 1 squared'], ["f'(x)", 'f prime open bracket x close bracket'], [r`30^\circ`, '30 degrees'], [r`30^{\circ} \mathrm{C}`, '30 degrees C'],
]));
test('symbols, Greek and functions', () => say([
  [r`2 \times 3 = 6`, '2 times 3 equals 6'], [r`\alpha - \Delta`, 'alpha minus capital delta'], [r`\vec{A} \cdot \overrightarrow{AB}`, 'vector A dot vector A B'], [r`\hat{i} + \bar{x}`, 'i hat plus x bar'],
  [r`\sin^2 \theta`, 'sine squared theta'], [r`\tan^{-1} x`, 'inverse tangent x'], [r`x \le 5, y \ne 0`, 'x is less than or equal to 5, y is not equal to 0'], [r`\left(\frac{1}{2}\right]`, 'open bracket 1 over 2 close square bracket'], [r`\left. x \right|`, 'x vertical bar'],
  [r`\int_0^1 x\,dx`, 'integral from 0 to 1 of x d x'], [r`\sum_{i=1}^{n} i`, 'sum from i equals 1 to n of i'], [r`\lim_{x \to 0} x`, 'limit as x approaches 0 of x'], [r`\log_2 8`, 'log base 2 8'], [r`\pm\infty`, 'plus or minus infinity'],
]));
test('text, units and chemistry keep their words together', () => say([
  [r`5 \mathrm{~km} \mathrm{~h}^{-1}`, '5 km h to the power minus 1'], [r`\text { if } x`, 'if x'], [r`\mathrm{H}_2\mathrm{SO}_4`, 'H sub 2 SO sub 4'], [r`\mathrm{Ca}^{2+}`, 'Ca superscript 2 plus'], [r`{}_{92}^{235}\text{U}`, 'sub 92 superscript 235 U'],
  [r`A \xrightarrow[\Delta]{H^+} B`, 'A to, with H superscript plus above and capital delta below, B'], [r`A \buildrel x \over \longrightarrow B`, 'A to with x above B'], [r`{}^nC_r`, 'superscript n C sub r'],
]));
test('older upright type, remainders and transposes', () => say([
  [r`{\rm{Na}}^ +`, 'Na superscript plus'], [r`{\rm NaOH}`, 'NaOH'], [r`3^n \equiv 2 \pmod{7}`, '3 to the power n is equivalent to 2 mod 7'], [r`8 \bmod 3`, '8 mod 3'], [r`A^{\top}`, 'A transpose'],
]));
test('matrices and lines', () => say([
  [r`\begin{pmatrix}1 & 2 \\ 3 & 4\end{pmatrix}`, 'matrix, row 1: 1, 2; row 2: 3, 4; end matrix'], [r`\left[\begin{array}{ll}a & b\end{array}\right]`, 'open square bracket matrix, row 1: a, b; end matrix close square bracket'], [r`\begin{vmatrix}a\\b\end{vmatrix}`, 'determinant, row 1: a; row 2: b; end determinant'],
  [r`\begin{aligned}a &= b \\ c &= d\end{aligned}`, 'a equals b; c equals d'], [r`\eqalign{a & = b \cr c & = d}`, 'a equals b; c equals d'], [r`\matrix{1 & 2 \cr 3 & 4}`, 'matrix, row 1: 1, 2; row 2: 3, 4; end matrix'],
]));
test('anything it does not know is given as it was written', () => { for (const tex of [r`\nosuchthing{x} + 1`, r`\frac{a}`, r`{a`, r`a}`]) assert.equal(spoken(tex), tex); assert.equal(spoken(''), ''); });
