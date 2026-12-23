#!/usr/bin/env node
// Contract check: every path/method documented in docs/openapi.yaml must exist
// in the Axum router (backend/apps/api/src/lib.rs), and vice versa. No dependencies.
//
// Usage: node scripts/check-openapi.mjs
// Exit code 1 on drift, malformed YAML shape, or an operation without responses.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const yamlPath = join(root, 'docs', 'openapi.yaml');
const routerPath = join(root, 'backend', 'apps', 'api', 'src', 'lib.rs');
const API_PREFIX = '/api/v1';
const METHODS = new Set(['get', 'post', 'put', 'patch', 'delete', 'head', 'options']);

const problems = [];

function fail(message) {
  problems.push(message);
}

// --- Parse the OpenAPI document (only the shape this project uses). ---------

const yaml = readFileSync(yamlPath, 'utf8').replace(/^\uFEFF/, '');
const lines = yaml.split(/\r?\n/);

if (!/^openapi:\s*3\./.test(lines[0] ?? '')) {
  fail('openapi.yaml must start with an OpenAPI 3.x version');
}
if (!lines.some((line) => /^info:\s*$/.test(line))) {
  fail('openapi.yaml is missing the info block');
}

const documented = new Map(); // path -> Set(method)
let inPaths = false;
let currentPath = null;
let currentMethod = null;
let currentOperationHasResponses = false;

function closeOperation() {
  if (currentMethod && !currentOperationHasResponses) {
    fail(`${currentMethod.toUpperCase()} ${currentPath} has no responses block`);
  }
  currentMethod = null;
  currentOperationHasResponses = false;
}

for (const line of lines) {
  if (/^paths:\s*$/.test(line)) {
    inPaths = true;
    continue;
  }
  if (!inPaths) continue;
  if (/^[A-Za-z]/.test(line)) {
    // Next top-level key (components, servers, ...).
    closeOperation();
    inPaths = false;
    continue;
  }
  const pathMatch = line.match(/^ {2}(\/[^:\s]+):\s*$/);
  if (pathMatch) {
    closeOperation();
    currentPath = pathMatch[1];
    if (!documented.has(currentPath)) documented.set(currentPath, new Set());
    continue;
  }
  const methodMatch = line.match(/^ {4}([a-z]+):\s*$/);
  if (methodMatch && currentPath && METHODS.has(methodMatch[1])) {
    closeOperation();
    currentMethod = methodMatch[1];
    documented.get(currentPath).add(currentMethod.toUpperCase());
    continue;
  }
  if (currentMethod && /^ {6}responses:\s*$/.test(line)) {
    currentOperationHasResponses = true;
  }
}
closeOperation();

// --- Parse the Axum router. -------------------------------------------------

const source = readFileSync(routerPath, 'utf8');
const implemented = new Map();

let cursor = 0;
while ((cursor = source.indexOf('.route(', cursor)) !== -1) {
  // Find the matching closing parenthesis, skipping string literals.
  let depth = 0;
  let index = cursor + '.route'.length;
  let inString = false;
  for (; index < source.length; index += 1) {
    const char = source[index];
    if (inString) {
      if (char === '\\') index += 1;
      else if (char === '"') inString = false;
      continue;
    }
    if (char === '"') inString = true;
    else if (char === '(') depth += 1;
    else if (char === ')') {
      depth -= 1;
      if (depth === 0) break;
    }
  }
  const chunk = source.slice(cursor, index + 1);
  const pathMatch = chunk.match(/"(\/[^"]*)"/);
  if (!pathMatch) {
    fail(`could not read the path from a .route(...) near byte ${cursor}`);
    cursor = index + 1;
    continue;
  }
  const path = API_PREFIX + pathMatch[1];
  const methods = new Set();
  for (const match of chunk.matchAll(/\b(get|post|put|patch|delete|head|options)\(/g)) {
    methods.add(match[1].toUpperCase());
  }
  if (methods.size === 0) fail(`${path} has a route without an HTTP method`);
  implemented.set(path, methods);
  cursor = index + 1;
}

// --- Compare. ---------------------------------------------------------------

for (const [path, methods] of documented) {
  const full = API_PREFIX + path;
  const actual = implemented.get(full);
  if (!actual) {
    fail(`documented but not implemented: ${path}`);
    continue;
  }
  for (const method of methods) {
    if (!actual.has(method)) fail(`documented but not implemented: ${method} ${path}`);
  }
  for (const method of actual) {
    if (!methods.has(method)) fail(`implemented but not documented: ${method} ${path}`);
  }
}

for (const [full, methods] of implemented) {
  if (!documented.has(full.slice(API_PREFIX.length))) {
    fail(`implemented but not documented: ${full} (${[...methods].join(', ')})`);
  }
}

const documentedCount = [...documented.values()].reduce((sum, set) => sum + set.size, 0);
const implementedCount = [...implemented.values()].reduce((sum, set) => sum + set.size, 0);

if (problems.length > 0) {
  console.error(`OpenAPI contract FAILED (${problems.length} problem(s)):`);
  for (const problem of problems) console.error(`- ${problem}`);
  process.exit(1);
}

console.log(
  `OpenAPI contract OK: ${documentedCount} operations across ${documented.size} paths ` +
    `match the Axum router (${implementedCount} operations).`,
);
