import fs from 'node:fs';
import path from 'node:path';

const repoRoot = path.resolve(import.meta.dirname, '..', '..');
const requiredDocs = [
  'docs/LANGUAGE-GUIDE.md',
  'docs/GRAMMAR.md',
  'docs/TURKISH-MORPHOLOGY.md',
  'docs/TYPE-SYSTEM.md',
  'docs/COMPILER-ARCHITECTURE.md',
  'docs/RUNTIME.md',
  'docs/MEMORY-MODEL.md',
  'docs/PLATFORM-TARGETS.md',
  'docs/ROADMAP.md',
  'docs/DECISIONS.md',
  'CHANGELOG.md',
];

for (const rel of requiredDocs) {
  const full = path.join(repoRoot, rel);
  if (!fs.existsSync(full)) {
    throw new Error(`Missing source documentation file: ${rel}`);
  }
}

console.log(`Verified ${requiredDocs.length} canonical source documents in repository.`);
