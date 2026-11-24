// @ts-check
// The orch documentation: Starlight (Astro), in the neuro-kitchen family (the same structure as
// dsp-kitchen's and lucem's docs). Served at https://neuro-kitchen.github.io/kitchen-orchestrate/, with
// the app in the browser at /viewer/ (docs.yml).
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

const repo = 'https://github.com/neuro-kitchen/kitchen-orchestrate';

export default defineConfig({
  site: 'https://neuro-kitchen.github.io',
  base: '/kitchen-orchestrate',
  // Fonts and images as files, not data: URIs (a Content-Security-Policy can then say 'self')
  vite: { build: { assetsInlineLimit: 0 } },
  integrations: [
    starlight({
      title: 'orch',
      description: 'The glue of the neuro-kitchen tools: projects, pipelines of tools, automatic runs with provenance',
      social: [{ icon: 'github', label: 'GitHub', href: repo }],
      editLink: { baseUrl: `${repo}/edit/main/docs/` },
      lastUpdated: true,
      sidebar: [
        { label: 'Learn', autogenerate: { directory: 'learn' } },
        { label: 'Reference', autogenerate: { directory: 'reference' } },
      ],
    }),
  ],
});
