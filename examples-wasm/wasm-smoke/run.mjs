import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const [path, precision] = process.argv.slice(2);
assert(path && ['single', 'double'].includes(precision), 'Usage: node run.mjs <module.wasm> <single|double>');

const module = await WebAssembly.compile(await readFile(path));
const imports = WebAssembly.Module.imports(module);
assert.equal(imports.length, 0, `Unexpected imports: ${JSON.stringify(imports)}`);

const instance = await WebAssembly.instantiate(module, {});
assert.equal(instance.exports.wasm_smoke_test(precision === 'double' ? 1 : 0), 0);
console.log(`WASM ${precision}: imports = ${imports.length}; precision, stepping, chains, buoyancy, casts, overlap, debug draw, material mixing, explosions, graph colors, negative zero formatting, pre-solve and tree callbacks passed`);
