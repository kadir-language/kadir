import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import sitemap from '@astrojs/sitemap';
import fs from 'node:fs';

const kadirGrammar = JSON.parse(
  fs.readFileSync(new URL('./src/grammars/kadir.tmLanguage.json', import.meta.url), 'utf8')
);

export default defineConfig({
  site: 'https://kadir-language.github.io',
  integrations: [
    starlight({
      title: 'KADIR',
      logo: {
        src: './src/assets/kadir-logo.svg',
        alt: 'KADIR',
        replacesTitle: true,
      },
      defaultLocale: 'root',
      locales: {
        root: { label: 'English', lang: 'en' },
        tr: { label: 'Türkçe', lang: 'tr' },
      },
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/kadir-language/kadir',
        },
      ],
      expressiveCode: {
        defaultProps: {
          showLineNumbers: true,
        },
        themes: ['github-dark-default'],
        shiki: {
          langs: [kadirGrammar],
        },
      },
      customCss: ['./src/styles/custom.css'],
      head: [
        {
          tag: 'script',
          content:
            "try{localStorage.setItem('starlight-theme','dark');document.documentElement.dataset.theme='dark';}catch(e){}",
        },
        {
          tag: 'meta',
          attrs: { property: 'og:image', content: 'https://kadir-language.github.io/og-image.svg' },
        },
        {
          tag: 'meta',
          attrs: { name: 'twitter:card', content: 'summary_large_image' },
        },
      ],
      sidebar: [
        {
          label: 'Getting Started',
          translations: { tr: 'Başlangıç' },
          items: [
            { label: 'What is KADIR?', translations: { tr: 'KADİR Nedir?' }, slug: 'docs/getting-started' },
            { label: 'Installation', translations: { tr: 'Kurulum' }, slug: 'docs/installation' },
            { label: 'First Program', translations: { tr: 'İlk Program' }, slug: 'docs/first-program' },
            { label: 'CLI & Projects', translations: { tr: 'CLI ve Projeler' }, slug: 'docs/cli' },
          ],
        },
        {
          label: 'Language Guide',
          translations: { tr: 'Dil Rehberi' },
          items: [
            { label: 'Variables & Types', translations: { tr: 'Değişkenler ve Türler' }, slug: 'docs/language-guide/variables-and-types' },
            { label: 'Control Flow', translations: { tr: 'Koşullar ve Döngüler' }, slug: 'docs/language-guide/control-flow' },
            { label: 'Functions & Recursion', translations: { tr: 'Fonksiyonlar ve Özyineleme' }, slug: 'docs/language-guide/functions' },
            { label: 'Lists & Dictionaries', translations: { tr: 'Listeler ve Sözlükler' }, slug: 'docs/language-guide/collections' },
            { label: 'Records & Modules', translations: { tr: 'Kayıtlar ve Modüller' }, slug: 'docs/language-guide/records-and-modules' },
            { label: 'Error Handling', translations: { tr: 'Hata Yakalama' }, slug: 'docs/language-guide/error-handling' },
            { label: 'Turkish Morphology', translations: { tr: 'Türkçe Ek Sistemi' }, slug: 'docs/language-guide/turkish-morphology' },
          ],
        },
        {
          label: 'Standard Library',
          translations: { tr: 'Standart Kütüphane' },
          items: [
            { label: 'Overview & Text/Math', translations: { tr: 'Genel Bakış, Metin ve Matematik' }, slug: 'docs/stdlib/overview' },
            { label: 'Files & JSON', translations: { tr: 'Dosya İşlemleri ve JSON' }, slug: 'docs/stdlib/files-and-json' },
            { label: 'HTTP & WebSocket', translations: { tr: 'HTTP ve WebSocket' }, slug: 'docs/stdlib/http-and-websocket' },
            { label: 'SQLite Database', translations: { tr: 'SQLite Veritabanı' }, slug: 'docs/stdlib/sqlite' },
            { label: 'GUI & 2D Games', translations: { tr: 'GUI ve 2D Oyunlar' }, slug: 'docs/stdlib/gui-and-games' },
          ],
        },
        {
          label: 'Package Manager',
          translations: { tr: 'Paket Yöneticisi' },
          items: [
            { label: 'Manifest, Lock & CLI', translations: { tr: 'Manifest, Kilit ve CLI' }, slug: 'docs/package-manager/overview' },
            { label: 'Security Model', translations: { tr: 'Güvenlik Modeli' }, slug: 'docs/package-manager/security' },
          ],
        },
        {
          label: 'Compiler & Runtime',
          translations: { tr: 'Derleyici ve Runtime' },
          items: [
            { label: 'Compiler Pipeline', translations: { tr: 'Derleyici Mimarisi' }, slug: 'docs/compiler/architecture' },
            { label: 'KADIR IR & Cranelift', translations: { tr: 'KADİR IR ve Cranelift' }, slug: 'docs/compiler/ir-and-cranelift' },
            { label: 'Memory Model (RC + COW)', translations: { tr: 'Bellek Modeli (RC + COW)' }, slug: 'docs/compiler/memory-model' },
          ],
        },
        {
          label: 'Advanced Topics',
          translations: { tr: 'İleri Konular' },
          items: [
            { label: 'Multi-File Projects', translations: { tr: 'Çok Dosyalı Projeler' }, slug: 'docs/advanced/multi-file-projects' },
            { label: 'Async, Concurrency & Maturity', translations: { tr: 'Asenkronluk ve Olgunluk' }, slug: 'docs/advanced/async-and-maturity' },
          ],
        },
        {
          label: 'Reference',
          translations: { tr: 'Başvuru' },
          items: [
            { label: 'CLI Reference', translations: { tr: 'CLI Başvurusu' }, slug: 'docs/reference/cli' },
            { label: 'Syntax & Reserved Words', translations: { tr: 'Sözdizimi ve Ayrılmış Sözcükler' }, slug: 'docs/reference/syntax-and-keywords' },
            { label: 'Platform Support', translations: { tr: 'Platform Desteği' }, slug: 'docs/reference/platform-support' },
            { label: 'Changelog & Releases', translations: { tr: 'Sürüm Geçmişi' }, slug: 'docs/reference/changelog' },
          ],
        },
      ],
    }),
    sitemap(),
  ],
});
