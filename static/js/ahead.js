// Once a page has been quiet for a moment, fetches what a question needs into the browser's cache, about 240 KB the
// first time and nothing after that. The next tap then opens an exam or a practice session without waiting for maths.
const files = [
  new URL('./exam.js', import.meta.url), new URL('./exam-store.js', import.meta.url), new URL('./exam-clock.js', import.meta.url),
  new URL('./practice.js', import.meta.url), new URL('./feedback.js', import.meta.url), new URL('./post.js', import.meta.url),
  new URL('./question.js', import.meta.url), new URL('./math.js', import.meta.url), new URL('./spoken.js', import.meta.url),
  new URL('../css/question.css', import.meta.url), new URL('../css/exam.css', import.meta.url), new URL('../css/learn.css', import.meta.url), new URL('../css/map.css', import.meta.url),
  new URL('../katex/katex.min.css', import.meta.url), new URL('../katex/katex.min.js', import.meta.url), new URL('../katex/auto-render.min.js', import.meta.url),
  new URL('../katex/fonts/KaTeX_Main-Regular.woff2', import.meta.url), new URL('../katex/fonts/KaTeX_Math-Italic.woff2', import.meta.url),
  new URL('../katex/fonts/KaTeX_Size1-Regular.woff2', import.meta.url), new URL('../katex/fonts/KaTeX_Size2-Regular.woff2', import.meta.url),
  new URL('../katex/fonts/KaTeX_Size3-Regular.woff2', import.meta.url), new URL('../katex/fonts/KaTeX_Size4-Regular.woff2', import.meta.url),
  new URL('../katex/fonts/KaTeX_AMS-Regular.woff2', import.meta.url), new URL('../katex/fonts/KaTeX_Main-Bold.woff2', import.meta.url), new URL('../katex/fonts/KaTeX_Caligraphic-Regular.woff2', import.meta.url),
];

async function fetchAhead() {
  // Pages with questions have fetched all this themselves, and some students ask their phone to save data.
  if (document.querySelector('.exam, .practice') || navigator.connection?.saveData) return;
  // Offline is fine: the next page tries again.
  await Promise.all(files.map(async file => (await fetch(file, { priority: 'low' })).arrayBuffer())).catch(() => {});
}
if (document.readyState === 'complete') setTimeout(fetchAhead, 800);
else addEventListener('load', () => setTimeout(fetchAhead, 800));
