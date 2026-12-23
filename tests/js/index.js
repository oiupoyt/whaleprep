// Node 22 loads a directory given to `node --test` as a module, so this runs every test file in it.
import { readdir } from 'node:fs/promises';
for (const f of (await readdir(import.meta.dirname)).sort()) if (f.endsWith('.test.mjs')) await import(`./${f}`);
